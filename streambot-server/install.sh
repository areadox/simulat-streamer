#!/usr/bin/env bash
# Simulat-Streamer installieren oder den Standort ändern (Heimnetz ↔ Internet).
#
#   sudo ./install.sh
#
# Fragt ein paar Dinge ab, schreibt sie in die .env und startet den Server. Bei einer vorhandenen
# Installation bleiben alle anderen Einstellungen und Daten, wie sie sind.
#
# Install Simulat-Streamer or change its location (home network ↔ internet). Asks for the language
# (Deutsch/English) first, then a few questions, and starts the server.
set -euo pipefail
cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")"

F_OK=$'\e[32m'; F_ERR=$'\e[31m'; F_FETT=$'\e[1m'; F_GRAU=$'\e[90m'; F_AUS=$'\e[0m'
if [ ! -t 1 ] || [ -n "${NO_COLOR:-}" ]; then F_OK=""; F_ERR=""; F_FETT=""; F_GRAU=""; F_AUS=""; fi
# Texte stehen als Paar da: erst Deutsch, dann Englisch (fehlt es, gilt der erste für beide)
SPRACHE=de
t() { if [ "$SPRACHE" = en ]; then printf '%s' "${2:-$1}"; else printf '%s' "$1"; fi; }
sag() { printf '%s\n' "$(t "$@")"; }
titel() { printf '\n%s%s%s\n' "$F_FETT" "$(t "$@")" "$F_AUS"; }
fehler() { printf '%s%s%s\n' "$F_ERR" "$(t "$@")" "$F_AUS" >&2; }
ende() { fehler "$@"; exit 1; }
# frage VARIABLE "Text" [Vorgabe]
frage() {
  local antwort
  read -r -p "$2${3:+ [$3]}: " antwort || ende "Abgebrochen." "Cancelled."
  printf -v "$1" '%s' "${antwort:-${3:-}}"
}
geheim() { local antwort; read -r -s -p "$2: " antwort || ende "Abgebrochen." "Cancelled."; echo; printf -v "$1" '%s' "$antwort"; }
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

# ---------- Sprache ----------
SPRACHE="$(wert STREAMBOT_SPRACHE)"
if [ -z "$SPRACHE" ]; then case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in en*) SPRACHE=en ;; *) SPRACHE=de ;; esac; fi
while :; do
  frage WAHL "Sprache / Language: 1) Deutsch  2) English" "$([ "$SPRACHE" = en ] && echo 2 || echo 1)"
  case "$WAHL" in 1) SPRACHE=de; break ;; 2) SPRACHE=en; break ;; *) fehler "Bitte 1 oder 2 eingeben. / Please enter 1 or 2." ;; esac
done

# ---------- Voraussetzungen ----------
command -v docker >/dev/null || ende "Docker fehlt. Anleitung: https://docs.docker.com/engine/install/" "Docker is missing. Guide: https://docs.docker.com/engine/install/"
docker compose version >/dev/null 2>&1 || ende "Docker Compose fehlt. Anleitung: https://docs.docker.com/compose/install/linux/" "Docker Compose is missing. Guide: https://docs.docker.com/compose/install/linux/"
docker info >/dev/null 2>&1 || ende "Docker antwortet nicht. Läuft der Dienst, und hast du das Skript mit sudo gestartet?" "Docker does not respond. Is the service running, and did you start the script with sudo?"

titel "Simulat-Streamer einrichten" "Set up Simulat-Streamer"
NEU=1
if [ -f .env ]; then
  NEU=""
  sag "Es gibt schon eine Installation. Daten und Einstellungen bleiben erhalten." "There is already an installation. Data and settings are kept."
fi
ALT_ORT="$(wert STREAMBOT_STANDORT)"

# ---------- Standort ----------
titel "Wo steht der Server?" "Where is the server?"
sag "  1) Im Heimnetz, z. B. eine VM oder ein PC zu Hause" "  1) In the home network, e.g. a VM or a PC at home"
sag "     ${F_GRAU}Erreichbar nur in deinem Netzwerk, ohne Domain.${F_AUS}" "     ${F_GRAU}Only reachable in your network, without a domain.${F_AUS}"
sag "  2) Im Internet, z. B. bei einem Hoster" "  2) On the internet, e.g. with a hosting provider"
sag "     ${F_GRAU}Erreichbar nur über HTTPS, mit strengeren Passwortregeln. Braucht eine Domain.${F_AUS}" "     ${F_GRAU}Only reachable via HTTPS, with stricter password rules. Needs a domain.${F_AUS}"
while :; do
  frage WAHL "$(t "Auswahl" "Choice")" "$([ "$ALT_ORT" = internet ] && echo 2 || echo 1)"
  case "$WAHL" in 1) ORT=heimnetz; break ;; 2) ORT=internet; break ;; *) fehler "Bitte 1 oder 2 eingeben." "Please enter 1 or 2." ;; esac
done

DOMAIN=""
if [ "$ORT" = internet ]; then
  titel "Domain"
  sag "Die Domain muss schon auf diesen Server zeigen (DNS-Eintrag vom Typ A), sonst gibt es kein" "The domain must already point to this server (DNS record of type A), otherwise there is no"
  sag "Zertifikat. Beispiel: bot.deine-domain.de" "certificate. Example: bot.your-domain.com"
  while :; do
    frage DOMAIN "Domain" "$(wert STREAMBOT_DOMAIN)"
    DOMAIN="$(printf '%s' "$DOMAIN" | tr 'A-Z' 'a-z' | sed -e 's#^https\{0,1\}://##' -e 's#/.*$##')"
    if ! [[ "$DOMAIN" =~ ^([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z][a-z0-9-]*[a-z0-9]$ ]]; then
      fehler "Das ist keine gültige Domain." "That is not a valid domain."; continue
    fi
    ZIEL="$(getent ahosts "$DOMAIN" 2>/dev/null | awk '{print $1}' | sort -u | tr '\n' ' ' || true)"
    if [ -n "$ZIEL" ]; then sag "${F_GRAU}$DOMAIN zeigt auf: $ZIEL${F_AUS}" "${F_GRAU}$DOMAIN points to: $ZIEL${F_AUS}"; break; fi
    fehler "$DOMAIN ist noch nicht im DNS eingetragen." "$DOMAIN is not in the DNS yet."
    frage TROTZDEM "$(t "Trotzdem weitermachen? (j/n)" "Continue anyway? (y/n)")" n
    [[ "$TROTZDEM" == [jJyY]* ]] && break
  done
fi

# ---------- Anmeldung ----------
MIN=8; [ "$ORT" = internet ] && MIN=12
passwort_fragen() {
  local eins zwei
  while :; do
    geheim eins "$(t "Passwort (mindestens $MIN Zeichen, leer = eins erzeugen)" "Password (at least $MIN characters, empty = generate one)")"
    if [ -z "$eins" ]; then ADMIN_PW="$(zufall 20)"; ERZEUGT=1; return; fi
    if [ "${#eins}" -lt "$MIN" ]; then fehler "Zu kurz, mindestens $MIN Zeichen." "Too short, at least $MIN characters."; continue; fi
    case "$eins" in *"'"*|*\\*) fehler "Bitte ohne ' und \\." "Please without ' and \\."; continue ;; bitte-aendern) fehler "Bitte ein eigenes Passwort." "Please choose your own password."; continue ;; esac
    geheim zwei "$(t "Passwort wiederholen" "Repeat password")"
    [ "$eins" = "$zwei" ] && { ADMIN_PW="$eins"; return; }
    fehler "Die Passwörter sind verschieden." "The passwords differ."
  done
}
ADMIN="" ADMIN_PW="" ERZEUGT="" TWITCH=""
if [ -n "$NEU" ]; then
  titel "Dein Login für die Weboberfläche" "Your login for the web interface"
  while :; do
    frage ADMIN "$(t "Benutzername" "User name")" admin
    [[ "$ADMIN" =~ ^[a-z0-9_-]{2,32}$ ]] && break
    fehler "Erlaubt sind 2 bis 32 Zeichen: a–z, 0–9, - und _" "Allowed are 2 to 32 characters: a–z, 0–9, - and _"
  done
  passwort_fragen
  titel "Twitch"
  sag "Client-ID deiner Twitch-Anwendung (dev.twitch.tv/console/apps, siehe README)." "Client ID of your Twitch application (dev.twitch.tv/console/apps, see README)."
  sag "Leer lassen geht auch, dann später in der .env nachtragen." "You can leave it empty and add it to .env later."
  while :; do
    frage TWITCH "$(t "Client-ID" "Client ID")"
    [[ "$TWITCH" =~ ^[a-zA-Z0-9]*$ ]] && break
    fehler "Die Client-ID besteht nur aus Buchstaben und Ziffern." "The client ID consists of letters and digits only."
  done
elif [ "$ORT" = internet ] && [ "$ALT_ORT" != internet ]; then
  ALT_PW="$(wert STREAMBOT_ADMIN_PASSWORD)"
  if [ "${#ALT_PW}" -lt "$MIN" ] || [ "$ALT_PW" = bitte-aendern ]; then
    titel "Neues Passwort" "New password"
    sag "Im Internet ist das Beispiel-Passwort gesperrt. Hast du es nie geändert, gilt ab jetzt das" "On the internet the example password is blocked. If you never changed it, the password"
    sag "Passwort von hier. Ein selbst gesetztes Passwort bleibt, wie es ist." "from here applies from now on. A password you set yourself stays as it is."
    passwort_fragen
  fi
fi

# ---------- Speichern ----------
umask 077
[ -f .env ] || cp .env.example .env
chmod 600 .env
[ -z "$NEU" ] || { setze STREAMBOT_ADMIN_USER "$ADMIN"; setze TWITCH_CLIENT_ID "$TWITCH"; }
[ -z "$ADMIN_PW" ] || setze STREAMBOT_ADMIN_PASSWORD "$ADMIN_PW"
setze STREAMBOT_SPRACHE "$SPRACHE"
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
sag "${F_OK}✓${F_AUS} Einstellungen gespeichert (.env)" "${F_OK}✓${F_AUS} Settings saved (.env)"

# ---------- Starten ----------
RAM="$(awk '/^MemTotal|^SwapTotal/ { s += $2 } END { print int(s / 1024) }' /proc/meminfo 2>/dev/null || echo 9999)"
[ "$RAM" -ge 3000 ] || fehler "Hinweis: Der Server hat wenig Arbeitsspeicher ($RAM MB mit Swap). Bricht das Bauen ab, hilft eine Swap-Datei." "Note: The server has little memory ($RAM MB including swap). If the build aborts, a swap file helps."
if [ "$(id -u)" = 0 ] && [ ! -e /usr/local/bin/update ]; then ln -s "$PWD/update.sh" /usr/local/bin/update; fi
sag "Der erste Start dauert einige Minuten." "The first start takes a few minutes."
./update.sh "$([ -n "$NEU" ] && echo --neu || echo --immer)" || ende "Das hat nicht geklappt. Meldung oben beheben und ./install.sh noch einmal starten." "That did not work. Fix the problem above and start ./install.sh again."

titel "Fertig" "Done"
if [ "$ORT" = internet ]; then
  sag "Weboberfläche:  https://$DOMAIN/" "Web interface:  https://$DOMAIN/"
  sag "Offen sein müssen die Ports 80 und 443 (TCP), für Multistream auch 9000 bis 9009 (UDP)." "Ports 80 and 443 (TCP) must be open, for multistream also 9000 to 9009 (UDP)."
  [ -n "$NEU" ] || sag "Die Overlay-Adressen haben sich geändert, bitte in OBS neu eintragen." "The overlay addresses have changed, please enter them in OBS again."
else
  sag "$(t "Weboberfläche:" "Web interface:")  http://$(hostname -I 2>/dev/null | awk '{print $1}'):$(P="$(wert STREAMBOT_HTTP_PORT)"; echo "${P:-8091}")/"
  [ "$ALT_ORT" != internet ] || sag "Die Overlay-Adressen haben sich geändert, bitte in OBS neu eintragen." "The overlay addresses have changed, please enter them in OBS again."
fi
[ -z "$NEU" ] || sag "Beim ersten Öffnen führt dich ein Assistent durch Twitch, OBS und Overlays." "When you open it for the first time, a wizard guides you through Twitch, OBS and overlays."
[ -z "$ADMIN" ] || sag "Benutzer:       $ADMIN" "User:           $ADMIN"
if [ -n "$ERZEUGT" ]; then
  if [ -n "$NEU" ]; then sag "Passwort:       $ADMIN_PW   ${F_GRAU}(bitte aufschreiben)${F_AUS}" "Password:       $ADMIN_PW   ${F_GRAU}(please write it down)${F_AUS}"
  else sag "Passwort:       dein bisheriges; war es noch „bitte-aendern“, dann jetzt $ADMIN_PW" "Password:       your previous one; if it was still “bitte-aendern”, it is now $ADMIN_PW"; fi
fi
