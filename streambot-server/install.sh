#!/usr/bin/env bash
# Streambot-Server installieren oder den Standort ändern (Heimnetz ↔ Internet).
#
#   sudo ./install.sh
#
# Fragt ein paar Dinge ab, schreibt sie in die .env und startet den Server. Bei einer vorhandenen
# Installation bleiben alle anderen Einstellungen und Daten, wie sie sind.
set -euo pipefail
cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")"

F_OK=$'\e[32m'; F_ERR=$'\e[31m'; F_FETT=$'\e[1m'; F_GRAU=$'\e[90m'; F_AUS=$'\e[0m'
if [ ! -t 1 ] || [ -n "${NO_COLOR:-}" ]; then F_OK=""; F_ERR=""; F_FETT=""; F_GRAU=""; F_AUS=""; fi
sag() { printf '%s\n' "$*"; }
titel() { printf '\n%s%s%s\n' "$F_FETT" "$*" "$F_AUS"; }
fehler() { printf '%s%s%s\n' "$F_ERR" "$*" "$F_AUS" >&2; }
ende() { fehler "$*"; exit 1; }
# frage VARIABLE "Text" [Vorgabe]
frage() {
  local antwort
  read -r -p "$2${3:+ [$3]}: " antwort || ende "Abgebrochen."
  printf -v "$1" '%s' "${antwort:-${3:-}}"
}
geheim() { local antwort; read -r -s -p "$2: " antwort || ende "Abgebrochen."; echo; printf -v "$1" '%s' "$antwort"; }
zufall() { head -c 200 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c "$1"; }

# ---------- .env lesen und schreiben ----------
wert() { # aktueller Wert aus der .env, ohne Anführungszeichen
  [ -f .env ] || return 0
  sed -n "s/^$1=//p" .env | tail -n 1 | sed -e "s/^'\(.*\)'\$/\1/" -e 's/^"\(.*\)"$/\1/'
}
setze() { # NAME WERT; die Datei wird über eine Kopie ersetzt, die nur der Besitzer lesen darf
  local neu="$1='$2'" tmp
  tmp="$(mktemp .env.XXXXXX)"
  # awk bekommt den Wert über die Umgebung, damit Sonderzeichen unverändert bleiben
  NEU="$neu" awk -v name="$1" 'index($0, name "=") == 1 { if (!da) print ENVIRON["NEU"]; da = 1; next } { print } END { if (!da) print ENVIRON["NEU"] }' .env > "$tmp"
  mv "$tmp" .env
}

# ---------- Voraussetzungen ----------
command -v docker >/dev/null || ende "Docker fehlt. Anleitung: https://docs.docker.com/engine/install/"
docker compose version >/dev/null 2>&1 || ende "Docker Compose fehlt. Anleitung: https://docs.docker.com/compose/install/linux/"
docker info >/dev/null 2>&1 || ende "Docker antwortet nicht. Läuft der Dienst, und hast du das Skript mit sudo gestartet?"

titel "Streambot-Server einrichten"
NEU=1
if [ -f .env ]; then
  NEU=""
  sag "Es gibt schon eine Installation. Daten und Einstellungen bleiben erhalten."
fi
ALT_ORT="$(wert STREAMBOT_STANDORT)"

# ---------- Standort ----------
titel "Wo steht der Server?"
sag "  1) Im Heimnetz, z. B. eine VM oder ein PC zu Hause"
sag "     ${F_GRAU}Erreichbar nur in deinem Netzwerk, ohne Domain.${F_AUS}"
sag "  2) Im Internet, z. B. bei einem Hoster"
sag "     ${F_GRAU}Erreichbar nur über HTTPS, mit strengeren Passwortregeln. Braucht eine Domain.${F_AUS}"
while :; do
  frage WAHL "Auswahl" "$([ "$ALT_ORT" = internet ] && echo 2 || echo 1)"
  case "$WAHL" in 1) ORT=heimnetz; break ;; 2) ORT=internet; break ;; *) fehler "Bitte 1 oder 2 eingeben." ;; esac
done

DOMAIN=""
if [ "$ORT" = internet ]; then
  titel "Domain"
  sag "Die Domain muss schon auf diesen Server zeigen (DNS-Eintrag vom Typ A), sonst gibt es kein"
  sag "Zertifikat. Beispiel: bot.deine-domain.de"
  while :; do
    frage DOMAIN "Domain" "$(wert STREAMBOT_DOMAIN)"
    DOMAIN="$(printf '%s' "$DOMAIN" | tr 'A-Z' 'a-z' | sed -e 's#^https\{0,1\}://##' -e 's#/.*$##')"
    if ! [[ "$DOMAIN" =~ ^([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z][a-z0-9-]*[a-z0-9]$ ]]; then
      fehler "Das ist keine gültige Domain."; continue
    fi
    ZIEL="$(getent ahosts "$DOMAIN" 2>/dev/null | awk '{print $1}' | sort -u | tr '\n' ' ' || true)"
    if [ -n "$ZIEL" ]; then sag "${F_GRAU}$DOMAIN zeigt auf: $ZIEL${F_AUS}"; break; fi
    fehler "$DOMAIN ist noch nicht im DNS eingetragen."
    frage TROTZDEM "Trotzdem weitermachen? (j/n)" n
    [[ "$TROTZDEM" == [jJ]* ]] && break
  done
fi

# ---------- Anmeldung ----------
MIN=8; [ "$ORT" = internet ] && MIN=12
passwort_fragen() {
  local eins zwei
  while :; do
    geheim eins "Passwort (mindestens $MIN Zeichen, leer = eins erzeugen)"
    if [ -z "$eins" ]; then ADMIN_PW="$(zufall 20)"; ERZEUGT=1; return; fi
    if [ "${#eins}" -lt "$MIN" ]; then fehler "Zu kurz, mindestens $MIN Zeichen."; continue; fi
    case "$eins" in *"'"*|*\\*) fehler "Bitte ohne ' und \\."; continue ;; bitte-aendern) fehler "Bitte ein eigenes Passwort."; continue ;; esac
    geheim zwei "Passwort wiederholen"
    [ "$eins" = "$zwei" ] && { ADMIN_PW="$eins"; return; }
    fehler "Die Passwörter sind verschieden."
  done
}
ADMIN="" ADMIN_PW="" ERZEUGT="" TWITCH=""
if [ -n "$NEU" ]; then
  titel "Dein Login für die Weboberfläche"
  while :; do
    frage ADMIN "Benutzername" admin
    [[ "$ADMIN" =~ ^[a-z0-9_-]{2,32}$ ]] && break
    fehler "Erlaubt sind 2 bis 32 Zeichen: a–z, 0–9, - und _"
  done
  passwort_fragen
  titel "Twitch"
  sag "Client-ID deiner Twitch-Anwendung (dev.twitch.tv/console/apps, siehe README)."
  sag "Leer lassen geht auch, dann später in der .env nachtragen."
  while :; do
    frage TWITCH "Client-ID"
    [[ "$TWITCH" =~ ^[a-zA-Z0-9]*$ ]] && break
    fehler "Die Client-ID besteht nur aus Buchstaben und Ziffern."
  done
elif [ "$ORT" = internet ] && [ "$ALT_ORT" != internet ]; then
  ALT_PW="$(wert STREAMBOT_ADMIN_PASSWORD)"
  if [ "${#ALT_PW}" -lt "$MIN" ] || [ "$ALT_PW" = bitte-aendern ]; then
    titel "Neues Passwort"
    sag "Im Internet ist das Beispiel-Passwort gesperrt. Hast du es nie geändert, gilt ab jetzt das"
    sag "Passwort von hier. Ein selbst gesetztes Passwort bleibt, wie es ist."
    passwort_fragen
  fi
fi

# ---------- Speichern ----------
umask 077
[ -f .env ] || cp .env.example .env
chmod 600 .env
[ -z "$NEU" ] || { setze STREAMBOT_ADMIN_USER "$ADMIN"; setze TWITCH_CLIENT_ID "$TWITCH"; }
[ -z "$ADMIN_PW" ] || setze STREAMBOT_ADMIN_PASSWORD "$ADMIN_PW"
setze STREAMBOT_STANDORT "$ORT"
setze STREAMBOT_DOMAIN "$DOMAIN"
if [ "$ORT" = internet ]; then
  setze STREAMBOT_BIND "127.0.0.1:"
  setze STREAMBOT_TAILSCALE_PROXY "tailscale:1055"
  setze COMPOSE_PROFILES internet
else
  [ "$ALT_ORT" != internet ] || docker compose --profile internet rm -sf caddy >/dev/null 2>&1 || true
  setze STREAMBOT_BIND ""
  setze STREAMBOT_TAILSCALE_PROXY ""
  setze COMPOSE_PROFILES ""
fi
umask 022
sag "${F_OK}✓${F_AUS} Einstellungen gespeichert (.env)"

# ---------- Starten ----------
RAM="$(awk '/^MemTotal|^SwapTotal/ { s += $2 } END { print int(s / 1024) }' /proc/meminfo 2>/dev/null || echo 9999)"
[ "$RAM" -ge 3000 ] || fehler "Hinweis: Der Server hat wenig Arbeitsspeicher ($RAM MB mit Swap). Bricht das Bauen ab, hilft eine Swap-Datei."
if [ "$(id -u)" = 0 ] && [ ! -e /usr/local/bin/update ]; then ln -s "$PWD/update.sh" /usr/local/bin/update; fi
sag "Der erste Start dauert einige Minuten."
./update.sh --immer || ende "Das hat nicht geklappt. Meldung oben beheben und ./install.sh noch einmal starten."

titel "Fertig"
if [ "$ORT" = internet ]; then
  sag "Weboberfläche:  https://$DOMAIN/"
  sag "Offen sein müssen die Ports 80 und 443 (TCP), für Multistream auch 9000 bis 9009 (UDP)."
  [ -n "$NEU" ] || sag "Die Overlay-Adressen haben sich geändert, bitte in OBS neu eintragen."
else
  sag "Weboberfläche:  http://$(hostname -I 2>/dev/null | awk '{print $1}'):$(P="$(wert STREAMBOT_HTTP_PORT)"; echo "${P:-8091}")/"
  [ "$ALT_ORT" != internet ] || sag "Die Overlay-Adressen haben sich geändert, bitte in OBS neu eintragen."
fi
[ -z "$ADMIN" ] || sag "Benutzer:       $ADMIN"
if [ -n "$ERZEUGT" ]; then
  if [ -n "$NEU" ]; then sag "Passwort:       $ADMIN_PW   ${F_GRAU}(bitte aufschreiben)${F_AUS}"
  else sag "Passwort:       dein bisheriges; war es noch „bitte-aendern“, dann jetzt $ADMIN_PW"; fi
fi
