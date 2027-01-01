#!/usr/bin/env bash
# Simulat-Streamer aktualisieren: neuesten Stand holen, Container neu bauen und starten.
# Einmalig einrichten (danach reicht der Befehl „update“):
#   sudo ln -sf "$(pwd)/update.sh" /usr/local/bin/update
#
# Beim ersten Aufruf richtet das Skript außerdem einen kleinen Systemdienst ein, damit der Admin
# das Update auch aus der Weboberfläche starten kann. Der Container legt dafür nur eine leere Datei
# in data/update/ ab; der Dienst liest daraus nichts und führt immer nur dieses Skript aus. Sein
# Ergebnis schreibt er nach stand/: Den Ordner kann der Container nur lesen, sonst könnte ein
# übernommener Container darüber Dateien des Hosts überschreiben lassen.
#
#   update            Update holen und neu bauen (falls es etwas Neues gibt)
#   update --immer    auch ohne Neuerungen neu bauen
#   update --pruefen  nur nachsehen, ob es Neues gibt (schreibt stand/stand.json)
#   update --neu      wie --immer, dabei eine frische Installation auf die stabile Version stellen
#   update --dienst   wird vom Systemdienst aufgerufen
#
# Welche Versionen in Frage kommen, steht in der Weboberfläche unter „Benutzer & Update“: nur stabile
# (der Commit in der Datei STABIL auf GitHub) oder auch Vorabversionen (der letzte Commit auf main, der
# die Datei VERSION geändert hat). Auch dafür zählt nur, ob die leere Datei data/update/vorabversionen
# da ist. Was danach auf main dazukommt, wird noch gesammelt und niemandem angeboten.
#
# Im Terminal erscheinen die Texte in der Sprache aus der .env (STREAMBOT_SPRACHE=de oder en). Die
# „==>“-Überschriften ohne Terminal bleiben deutsch: Daran erkennt die Weboberfläche die Schritte.
set -euo pipefail

# Ordner dieses Skripts finden, auch wenn es über einen Link aufgerufen wird
ORDNER="${STREAMBOT_ORDNER:-$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)}"

# Eine Kopie ausführen: git pull kann dieses Skript ändern, während bash es noch liest.
if [ -z "${STREAMBOT_KOPIE:-}" ]; then
  KOPIE="$(mktemp /tmp/streambot-update.XXXXXX)"
  cp "$ORDNER/update.sh" "$KOPIE"
  STREAMBOT_KOPIE="$KOPIE" STREAMBOT_ORDNER="$ORDNER" exec bash "$KOPIE" "$@"
fi
trap 'rm -f "$STREAMBOT_KOPIE"' EXIT
cd "$ORDNER"

UPD="$ORDNER/stand"
AUFTRAG="$ORDNER/data/update"
DIENST_VERSION=1

# Text für JSON maskieren
j() { printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/\t/ /g' | tr -d '\r\n'; }
jetzt() { date -Iseconds; }

# Ausgabe: im Terminal kurz mit Haken und Laufzeit, sonst (Weboberfläche) mit „==>“-Überschriften.
SCHOEN=""; [ -t 1 ] && SCHOEN=1
F_OK=""; F_ERR=""; F_AKZ=""; F_GRAU=""; F_FETT=""; F_AUS=""
if [ -n "$SCHOEN" ] && [ -z "${NO_COLOR:-}" ]; then
  F_OK=$'\e[32m'; F_ERR=$'\e[31m'; F_AKZ=$'\e[36m'; F_GRAU=$'\e[90m'; F_FETT=$'\e[1m'; F_AUS=$'\e[0m'
fi
SPRACHE="$(sed -n 's/^STREAMBOT_SPRACHE=//p' .env 2>/dev/null | tail -n 1 | tr -d "\"' \r" || true)"
t() { if [ "$SPRACHE" = en ]; then printf '%s' "$2"; else printf '%s' "$1"; fi; }
# Namen der Schritte und Meldungen für das Terminal
im_terminal() {
  case "$1" in
    "Neuen Stand holen") t "$1" "Fetching the latest version" ;;
    "Grundimages auffrischen") t "$1" "Refreshing the base images" ;;
    "Neu bauen") t "$1" "Rebuilding" ;;
    "Neu bauen (ohne neue Grundimages)") t "$1" "Rebuilding (without new base images)" ;;
    "Neu starten") t "$1" "Restarting" ;;
    "Alte Images aufräumen") t "$1" "Cleaning up old images" ;;
    *) printf '%s' "$1" ;;
  esac
}
dauer() { if [ "$1" -lt 60 ]; then echo "$1 s"; else printf '%d min %02d s' $(($1 / 60)) $(($1 % 60)); fi; }

# schritt "Text" befehl …: im Terminal läuft der Befehl still mit Laufzeitanzeige, seine Ausgabe
# landet in stand/terminal.log; bei einem Fehler werden die letzten Zeilen gezeigt.
schritt() {
  local text="$1"; shift
  if [ -z "$SCHOEN" ]; then
    echo "==> $text …"
    "$@"
    return
  fi
  text="$(im_terminal "$text")"
  local log="$UPD/terminal.log" start=$SECONDS pid n=0 code=0 mehr zeichen=(⠋ ⠙ ⠹ ⠸ ⠼ ⠴ ⠦ ⠧ ⠇ ⠏)
  mkdir -p "$UPD"
  "$@" > "$log" 2>&1 &
  pid=$!
  trap 'kill "$pid" 2>/dev/null || true; printf "\n"; exit 130' INT TERM
  while kill -0 "$pid" 2>/dev/null; do
    mehr="$(grep -c ' Compiling ' "$log" || true)"
    [ "$mehr" = 0 ] && mehr="" || mehr=", $mehr $(t "Pakete übersetzt" "packages compiled")"
    printf '\r\e[K  %s%s%s %s %s%s%s%s' "$F_AKZ" "${zeichen[n % 10]}" "$F_AUS" "$text" "$F_GRAU" "$(dauer $((SECONDS - start)))" "$mehr" "$F_AUS"
    n=$((n + 1)); sleep 0.2
  done
  wait "$pid" || code=$?
  trap - INT TERM
  if [ "$code" = 0 ]; then
    printf '\r\e[K  %s✓%s %s %s%s%s\n' "$F_OK" "$F_AUS" "$text" "$F_GRAU" "$(dauer $((SECONDS - start)))" "$F_AUS"
  else
    printf '\r\e[K  %s✕ %s%s\n\n' "$F_ERR" "$text" "$F_AUS"
    tail -n 20 "$log" | sed 's/^/    /'
    printf '\n  %s %s\n' "$(t "Ganzes Protokoll:" "Full log:")" "$log"
  fi
  return "$code"
}

# Commit, auf den ein Update gehen soll; leer, wenn es noch keine stabile Version gibt
ziel() {
  if [ -e "$AUFTRAG/vorabversionen" ]; then git log -1 --first-parent --format=%H '@{u}' -- VERSION; return; fi
  stabil
}
# Der Commit muss zum Verlauf von main gehören
stabil() {
  local s
  s="$(git show '@{u}:STABIL' 2>/dev/null | head -n 1 | tr -d ' \r')" || true
  if [[ "$s" =~ ^[0-9a-f]{40}$ ]] && git merge-base --is-ancestor "$s" '@{u}' 2>/dev/null; then echo "$s"; fi
}

# stand/stand.json schreiben: aktueller Stand, neue Commits, letztes Update
stand_schreiben() {
  local zustand="$1" meldung="$2" vorher="${3:-}" nachher="${4:-}"
  mkdir -p "$UPD"
  local neu="" zeile hash text ziel stabil voraus=false
  ziel="$(ziel)"; ziel="${ziel:-HEAD}"
  stabil="$(stabil)"
  # installiert ist eine Vorabversion, die neuer ist als die stabile
  if [ -n "$stabil" ] && [ "$stabil" != "$(git rev-parse HEAD)" ] && git merge-base --is-ancestor "$stabil" HEAD; then voraus=true; fi
  while IFS= read -r zeile; do
    [ -z "$zeile" ] && continue
    hash="${zeile%% *}"; text="${zeile#* }"
    neu="$neu${neu:+,}{\"hash\":\"$(j "$hash")\",\"text\":\"$(j "$text")\"}"
  done < <(git log --format='%h %s' "HEAD..$ziel" 2>/dev/null | head -50)
  # Overlays, deren Programmdateien sich dabei ändern (roter Punkt im Tab Overlays)
  local overlays
  overlays="$(git diff --name-only "HEAD...$ziel" 2>/dev/null \
    | sed -nE 's#^([a-z0-9-]+-overlay)/.*\.(html|js|css)$#"\1"#p' | sort -u | paste -sd, - || true)"
  # letztes Update aus der Weboberfläche steht in einer eigenen Datei
  if [ "$zustand" != "-" ]; then
    printf '{"zustand":"%s","meldung":"%s","vorher":"%s","nachher":"%s","zeit":"%s","dauer":%s}' \
      "$zustand" "$(j "$meldung")" "$vorher" "$nachher" "$(jetzt)" "$SECONDS" > "$UPD/letztes.json"
  fi
  local update="null"
  [ -s "$UPD/letztes.json" ] && update="$(cat "$UPD/letztes.json")"
  local tmp="$UPD/stand.json.tmp"
  printf '{"dienst":%s,"aktuell":"%s","aktuellText":"%s","aktuellZeit":"%s","geprueft":"%s","neu":[%s],"overlays":[%s],"voraus":%s,"update":%s}\n' \
    "$DIENST_VERSION" "$(git rev-parse --short HEAD)" "$(j "$(git log -1 --format=%s)")" "$(git log -1 --format=%cI)" \
    "$(jetzt)" "$neu" "$overlays" "$voraus" "$update" > "$tmp"
  mv "$tmp" "$UPD/stand.json"
}

pruefen() {
  git fetch -q 2>/dev/null || true
  stand_schreiben - ""
}

# Systemdienst für Updates aus der Weboberfläche einrichten (nur als root mit systemd)
einrichten() {
  [ "$(id -u)" = 0 ] && [ -d /run/systemd/system ] || return 0
  mkdir -p "$UPD" "$AUFTRAG"
  local pfad="/etc/systemd/system/streambot-update.path"
  local dienst="/etc/systemd/system/streambot-update.service"
  local p_inhalt s_inhalt
  p_inhalt="[Unit]
Description=Streambot-Server: Update aus der Weboberfläche

[Path]
PathExists=$AUFTRAG/starten
PathExists=$AUFTRAG/pruefen
Unit=streambot-update.service

[Install]
WantedBy=multi-user.target
"
  s_inhalt="[Unit]
Description=Streambot-Server: Update ausführen

[Service]
Type=oneshot
ExecStart=$ORDNER/update.sh --dienst
"
  if [ "$(cat "$pfad" 2>/dev/null)" != "$p_inhalt" ] || [ "$(cat "$dienst" 2>/dev/null)" != "$s_inhalt" ]; then
    printf '%s' "$p_inhalt" > "$pfad"
    printf '%s' "$s_inhalt" > "$dienst"
    systemctl daemon-reload || true
    systemctl enable --now streambot-update.path >/dev/null 2>&1 || true
    if [ -n "$SCHOEN" ]; then printf '==> %s\n' "$(t "Dienst für Updates aus der Weboberfläche eingerichtet." "Service for updates from the web interface set up.")"
    else echo "==> Dienst für Updates aus der Weboberfläche eingerichtet."; fi
  fi
}

# Neuen Stand holen, aber nur, wenn er auf dem installierten aufbaut. Sonst hat jemand den Verlauf
# auf GitHub umgeschrieben (oder hier liegt ein eigener Commit), und das soll sich jemand ansehen.
holen() {
  git fetch -q || { t "GitHub ist nicht erreichbar, es wurde nichts geändert." "GitHub cannot be reached, nothing was changed."; echo; return 1; }
  if ! git merge-base --is-ancestor HEAD '@{u}' && ! git merge-base --is-ancestor '@{u}' HEAD; then
    t "Nicht installiert: Der Stand auf GitHub baut nicht auf dem installierten auf. Entweder wurde dort der Verlauf umgeschrieben, oder in diesem Ordner gibt es eigene Commits. Bitte erst nachsehen, wer das war." \
      "Not installed: the version on GitHub does not build on the installed one. Either its history was rewritten or this folder has commits of its own. Please find out first who did that."
    echo
    return 1
  fi
  local z; z="$(ziel)"
  if [ -z "$z" ]; then
    t "Es gibt noch keine stabile Version, es bleibt beim installierten Stand." "There is no stable version yet, the installed one stays."; echo
    return 0
  fi
  # Ist schon eine neuere Vorabversion installiert, bleibt sie, bis die stabile sie einholt.
  if git merge-base --is-ancestor "$z" HEAD; then return 0; fi
  git merge -q --ff-only "$z"
}

# Frisch geklont ist der neueste Stand von main. Zurück auf die stabile Version, solange es hier noch
# keine eigenen Commits gibt; eigene Änderungen an Dateien bleiben dabei stehen (--keep).
auf_stabil() {
  git fetch -q || return 0
  local z; z="$(ziel)"
  if [ -n "$z" ] && git merge-base --is-ancestor HEAD '@{u}' && git merge-base --is-ancestor "$z" HEAD; then
    git reset -q --keep "$z" || true
  fi
}

# eigentliches Update; $1 = --immer oder --neu
aktualisieren() {
  [ -z "$SCHOEN" ] || printf '\n%s%s%s\n\n' "$F_FETT" "$(t "Simulat-Streamer aktualisieren" "Update Simulat-Streamer")" "$F_AUS"
  if [ "${1:-}" = "--neu" ]; then auf_stabil; fi
  VORHER="$(git rev-parse --short HEAD)"
  schritt "Neuen Stand holen" holen || return 1
  NACHHER="$(git rev-parse --short HEAD)"

  if [ "$VORHER" = "$NACHHER" ] && [ "${1:-}" != "--immer" ] && [ "${1:-}" != "--neu" ]; then
    if [ -n "$SCHOEN" ]; then
      printf '\n%s✓ %s%s %s(%s)%s\n  %s update --immer\n\n' "$F_OK" "$(t "Schon aktuell" "Already up to date")" "$F_AUS" "$F_GRAU" "$NACHHER" "$F_AUS" "$(t "Trotzdem neu bauen:" "Rebuild anyway:")"
    else
      echo "==> Schon aktuell ($NACHHER). Mit „update --immer“ trotzdem neu bauen."
    fi
    return 0
  fi

  # Grundimages auffrischen, damit Sicherheitsupdates von Debian, Tailscale und Caddy ankommen.
  # Klappt das gerade nicht, geht es mit den vorhandenen weiter.
  schritt "Grundimages auffrischen" docker compose pull -q --ignore-buildable || true
  schritt "Neu bauen" docker compose build --pull || schritt "Neu bauen (ohne neue Grundimages)" docker compose build || return 1
  schritt "Neu starten" docker compose up -d || return 1
  schritt "Alte Images aufräumen" docker image prune -f || true

  if [ -n "$SCHOEN" ]; then
    printf '\n%s✓ %s%s %s%s → %s, %s%s\n' "$F_OK" "$(t "Update fertig" "Update finished")" "$F_AUS" "$F_GRAU" "$VORHER" "$NACHHER" "$(dauer "$SECONDS")" "$F_AUS"
    if [ "$VORHER" != "$NACHHER" ]; then
      printf '\n%s%s%s\n' "$F_FETT" "$(t "Neu dabei:" "New:")" "$F_AUS"
      git --no-pager log --no-merges --format='  • %s' -20 "$VORHER..$NACHHER" 2>/dev/null || true
    fi
    printf '\n%s%s%s\n\n' "$F_GRAU" "$(t "Installierte Overlays bekommen ihre neuen Dateien automatisch beim Start." "Installed overlays receive their new files automatically at startup.")" "$F_AUS"
  else
    echo "==> Fertig: $VORHER → $NACHHER"
    git --no-pager log --format='    %h %s' -20 "$VORHER..$NACHHER" 2>/dev/null || true
    echo "Installierte Overlays bekommen ihre neuen Dateien automatisch beim Start."
  fi
}

case "${1:-}" in
  --pruefen)
    pruefen
    cat "$UPD/stand.json"
    ;;
  --dienst)
    # vom Systemdienst: nur auf das Vorhandensein der Dateien achten, ihr Inhalt zählt nicht
    if [ -e "$AUFTRAG/starten" ]; then
      rm -f "$AUFTRAG/starten" "$AUFTRAG/pruefen"
      V="$(git rev-parse --short HEAD)"
      stand_schreiben laeuft "Update läuft …" "$V" ""
      if aktualisieren > "$UPD/log.txt" 2>&1; then
        N="$(git rev-parse --short HEAD)"
        if [ "$V" = "$N" ]; then stand_schreiben aktuell "Schon aktuell" "$V" "$N"
        else stand_schreiben fertig "Update fertig" "$V" "$N"; fi
      else
        stand_schreiben fehler "$(tail -n 3 "$UPD/log.txt" | tr '\n' ' ')" "$V" "$(git rev-parse --short HEAD)"
      fi
      einrichten >> "$UPD/log.txt" 2>&1 || true
    elif [ -e "$AUFTRAG/pruefen" ]; then
      rm -f "$AUFTRAG/pruefen"
      pruefen
    fi
    ;;
  *)
    aktualisieren "${1:-}"
    einrichten
    stand_schreiben - ""
    ;;
esac
