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
    printf '{"zustand":"%s","meldung":"%s","vorher":"%s","nachher":"%s","zeit":"%s"}' \
      "$zustand" "$(j "$meldung")" "$vorher" "$nachher" "$(jetzt)" > "$UPD/letztes.json"
  fi
  local update="null"
  [ -s "$UPD/letztes.json" ] && update="$(cat "$UPD/letztes.json")"
  local tmp="$UPD/stand.json.tmp"
  printf '{"dienst":%s,"aktuell":"%s","aktuellText":"%s","aktuellZeit":"%s","geprueft":"%s","neu":[%s],"update":%s}\n' \
    "$DIENST_VERSION" "$(git rev-parse --short HEAD)" "$(j "$(git log -1 --format=%s)")" "$(git log -1 --format=%cI)" \
    "$(jetzt)" "$neu" "$update" > "$tmp"
  mv "$tmp" "$UPD/stand.json"
}

pruefen() {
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
  echo "==> Neuen Stand holen …"
  VORHER="$(git rev-parse --short HEAD)"
  git pull --ff-only || return 1
  NACHHER="$(git rev-parse --short HEAD)"

  if [ "$VORHER" = "$NACHHER" ] && [ "${1:-}" != "--immer" ]; then
    echo "==> Schon aktuell ($NACHHER). Mit „update --immer“ trotzdem neu bauen."
    return 0
  fi

  echo "==> Neu bauen und starten (dauert ein paar Minuten) …"
  docker compose up -d --build || return 1

  echo "==> Alte Images aufräumen …"
  docker image prune -f >/dev/null || true

  echo "==> Fertig: $VORHER → $NACHHER"
  git log --oneline "$VORHER..$NACHHER" 2>/dev/null | sed 's/^/    /' | head -20
  echo "Installierte Overlays bekommen ihre neuen Dateien automatisch beim Start."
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
