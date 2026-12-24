#!/usr/bin/env bash
# Streambot-Server aktualisieren: neuesten Stand holen, Container neu bauen und starten.
# Einmalig einrichten (danach reicht der Befehl „update“):
#   sudo ln -sf "$(pwd)/update.sh" /usr/local/bin/update
#
# Beim ersten Aufruf richtet das Skript außerdem einen kleinen Systemdienst ein, damit der Admin
# das Update auch aus der Weboberfläche starten kann. Der Container legt dafür nur eine leere Datei
# in data/update/ ab; der Dienst liest daraus nichts und führt immer nur dieses Skript aus.
#
#   update            Update holen und neu bauen (falls es etwas Neues gibt)
#   update --immer    auch ohne Neuerungen neu bauen
#   update --pruefen  nur nachsehen, ob es Neues gibt (schreibt data/update/stand.json)
#   update --dienst   wird vom Systemdienst aufgerufen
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

UPD="$ORDNER/data/update"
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
dauer() { if [ "$1" -lt 60 ]; then echo "$1 s"; else printf '%d min %02d s' $(($1 / 60)) $(($1 % 60)); fi; }

# schritt "Text" befehl …: im Terminal läuft der Befehl still mit Laufzeitanzeige, seine Ausgabe
# landet in data/update/terminal.log; bei einem Fehler werden die letzten Zeilen gezeigt.
schritt() {
  local text="$1"; shift
  if [ -z "$SCHOEN" ]; then
    echo "==> $text …"
    "$@"
    return
  fi
  local log="$UPD/terminal.log" start=$SECONDS pid n=0 code=0 mehr zeichen=(⠋ ⠙ ⠹ ⠸ ⠼ ⠴ ⠦ ⠧ ⠇ ⠏)
  mkdir -p "$UPD"
  "$@" > "$log" 2>&1 &
  pid=$!
  trap 'kill "$pid" 2>/dev/null || true; printf "\n"; exit 130' INT TERM
  while kill -0 "$pid" 2>/dev/null; do
    mehr="$(grep -c ' Compiling ' "$log" || true)"
    [ "$mehr" = 0 ] && mehr="" || mehr=", $mehr Pakete übersetzt"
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
    printf '\n  Ganzes Protokoll: %s\n' "$log"
  fi
  return "$code"
}

# data/update/stand.json schreiben: aktueller Stand, neue Commits, letztes Update
stand_schreiben() {
  local zustand="$1" meldung="$2" vorher="${3:-}" nachher="${4:-}"
  mkdir -p "$UPD"
  local neu="" zeile hash text
  while IFS= read -r zeile; do
    [ -z "$zeile" ] && continue
    hash="${zeile%% *}"; text="${zeile#* }"
    neu="$neu${neu:+,}{\"hash\":\"$(j "$hash")\",\"text\":\"$(j "$text")\"}"
  done < <(git log --format='%h %s' 'HEAD..@{u}' 2>/dev/null | head -50)
  # letztes Update aus der Weboberfläche steht in einer eigenen Datei
  if [ "$zustand" != "-" ]; then
    printf '{"zustand":"%s","meldung":"%s","vorher":"%s","nachher":"%s","zeit":"%s","dauer":%s}' \
      "$zustand" "$(j "$meldung")" "$vorher" "$nachher" "$(jetzt)" "$SECONDS" > "$UPD/letztes.json"
  fi
  local update="null"
  [ -s "$UPD/letztes.json" ] && update="$(cat "$UPD/letztes.json")"
  local tmp="$UPD/stand.json.tmp"
  printf '{"dienst":%s,"aktuell":"%s","aktuellText":"%s","aktuellZeit":"%s","geprueft":"%s","neu":[%s],"update":%s}\n' \
    "$DIENST_VERSION" "$(git rev-parse --short HEAD)" "$(j "$(git log -1 --format=%s)")" "$(git log -1 --format=%cI)" \
    "$(jetzt)" "$neu" "$update" > "$tmp"
  mv "$tmp" "$UPD/stand.json"
}

# Der Server ist von „streamer-hilfen“ ins eigene Repo „simulat-streamer“ umgezogen. Eine vorhandene
# Installation holt ihre Updates ab jetzt von dort. Es ändert sich nur die Adresse: Ordner, .env,
# data/, schluessel/ und die Overlay-Dateien bleiben unberührt.
umziehen() {
  local alt neu zweig
  alt="$(git remote get-url origin 2>/dev/null)" || return 0
  case "${alt%.git}" in */areadox/streamer-hilfen|*:areadox/streamer-hilfen) ;; *) return 0 ;; esac
  neu="${alt/areadox\/streamer-hilfen/areadox/simulat-streamer}"
  zweig="$(git rev-parse --abbrev-ref '@{u}' 2>/dev/null)" || return 0
  # erst prüfen, ob dort wirklich der Server liegt; sonst bleibt alles beim Alten
  git fetch -q "$neu" "refs/heads/${zweig#origin/}" 2>/dev/null || return 0
  git cat-file -e FETCH_HEAD:streambot-server/update.sh 2>/dev/null || return 0
  # Kam im alten Repo noch etwas dazu, das es im neuen nicht gibt, geht kein einfaches Vorspulen.
  # Der jetzige Stand wird dafür gemerkt, siehe stand_holen.
  git merge-base --is-ancestor HEAD FETCH_HEAD || git update-ref refs/umzug/alt HEAD
  git remote set-url origin "$neu"
  git fetch -q
  echo "==> Updates kommen ab jetzt von $neu"
}

stand_holen() {
  if [ "$(git rev-parse -q --verify refs/umzug/alt)" = "$(git rev-parse HEAD)" ]; then
    git fetch -q && git reset -q --keep '@{u}'   # bricht ab, statt eigene Änderungen zu überschreiben
  else
    git pull -q --ff-only
  fi
}

pruefen() {
  umziehen > /dev/null || true
  git fetch -q 2>/dev/null || true
  stand_schreiben - ""
}

# Systemdienst für Updates aus der Weboberfläche einrichten (nur als root mit systemd)
einrichten() {
  [ "$(id -u)" = 0 ] && [ -d /run/systemd/system ] || return 0
  mkdir -p "$UPD"
  local pfad="/etc/systemd/system/streambot-update.path"
  local dienst="/etc/systemd/system/streambot-update.service"
  local p_inhalt s_inhalt
  p_inhalt="[Unit]
Description=Streambot-Server: Update aus der Weboberfläche

[Path]
PathExists=$UPD/starten
PathExists=$UPD/pruefen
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
    echo "==> Dienst für Updates aus der Weboberfläche eingerichtet."
  fi
}

# eigentliches Update; $1 = --immer
aktualisieren() {
  [ -z "$SCHOEN" ] || printf '\n%sStreambot-Server aktualisieren%s\n\n' "$F_FETT" "$F_AUS"
  VORHER="$(git rev-parse --short HEAD)"
  umziehen || true
  schritt "Neuen Stand holen" stand_holen || return 1
  NACHHER="$(git rev-parse --short HEAD)"

  if [ "$VORHER" = "$NACHHER" ] && [ "${1:-}" != "--immer" ]; then
    if [ -n "$SCHOEN" ]; then
      printf '\n%s✓ Schon aktuell%s %s(%s)%s\n  Trotzdem neu bauen: update --immer\n\n' "$F_OK" "$F_AUS" "$F_GRAU" "$NACHHER" "$F_AUS"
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
    printf '\n%s✓ Update fertig%s %s%s → %s, %s%s\n' "$F_OK" "$F_AUS" "$F_GRAU" "$VORHER" "$NACHHER" "$(dauer "$SECONDS")" "$F_AUS"
    if [ "$VORHER" != "$NACHHER" ]; then
      printf '\n%sNeu dabei:%s\n' "$F_FETT" "$F_AUS"
      git --no-pager log --no-merges --format='  • %s' -20 "$VORHER..$NACHHER" 2>/dev/null || true
    fi
    printf '\n%sInstallierte Overlays bekommen ihre neuen Dateien automatisch beim Start.%s\n\n' "$F_GRAU" "$F_AUS"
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
    if [ -e "$UPD/starten" ]; then
      rm -f "$UPD/starten" "$UPD/pruefen"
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
    elif [ -e "$UPD/pruefen" ]; then
      rm -f "$UPD/pruefen"
      pruefen
    fi
    ;;
  *)
    aktualisieren "${1:-}"
    einrichten
    stand_schreiben - ""
    ;;
esac
