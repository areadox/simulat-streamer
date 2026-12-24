#!/bin/sh
# Tailscale-Container: verbindet den Server auf Wunsch mit Tailscale.
#
# Der Streambot-Server legt nur leere Dateien in den gemeinsamen Ordner, dieses Skript achtet
# allein darauf, ob sie da sind:
#   an         Tailscale soll laufen
#   funnel     den Webhook-Port (und nur den) über Tailscale Funnel ins Internet stellen
#   abmelden   Gerät aus dem Tailscale-Konto abmelden
# Zurück schreibt es status.json, funnel.json, funnel.txt und lebt.
# Ist nichts eingeschaltet, läuft hier nur diese Schleife.
A=/austausch
SOCK=/tmp/tailscaled.sock
ZIEL="${STREAMBOT_FUNNEL_ZIEL:-http://streambot:8092}"
DAEMON="" UP="" FUNNEL=""

ts() { tailscale --socket="$SOCK" "$@"; }
lebt() { [ -n "$1" ] && kill -0 "$1" 2>/dev/null; }

starten() {
  lebt "$DAEMON" && return
  # Im Internetbetrieb erreicht der Server ein OBS zu Hause über diesen Proxy. Nur an der Adresse
  # im Docker-Netz lauschen, nicht für andere Geräte im Tailnet.
  PROXY=""
  [ "$STREAMBOT_STANDORT" = internet ] && PROXY="--socks5-server=$(hostname -i | cut -d' ' -f1):1055"
  # shellcheck disable=SC2086
  tailscaled --tun=userspace-networking --statedir=/var/lib/tailscale --socket="$SOCK" $PROXY >/tmp/tailscaled.log 2>&1 &
  DAEMON=$!
  n=0
  while [ ! -S "$SOCK" ] && [ $n -lt 20 ]; do sleep 0.5; n=$((n + 1)); done
}

stoppen() {
  for p in $UP $FUNNEL $DAEMON; do kill "$p" 2>/dev/null; done
  [ -n "$DAEMON" ] && wait "$DAEMON" 2>/dev/null
  DAEMON="" UP="" FUNNEL=""
  rm -f "$SOCK" "$A/status.json" "$A/funnel.json" "$A/funnel.txt"
}

# erst in eine Nebendatei, damit der Server nie eine halbe Datei liest
schreiben() { cat > "$A/$1.tmp" && mv "$A/$1.tmp" "$A/$1"; }

trap 'stoppen; exit 0' TERM INT
rm -f "$A/status.json" "$A/funnel.json" "$A/funnel.txt"

while :; do
  touch "$A/lebt"
  if [ -e "$A/abmelden" ]; then
    starten
    # ohne Internet nicht ewig warten; das Gerät lässt sich auch im Tailscale-Konto löschen
    timeout 20 tailscale --socket="$SOCK" logout >/dev/null 2>&1
    stoppen
    rm -f "$A/abmelden"
  elif [ -e "$A/an" ]; then
    starten
    st="$(ts status --json --peers=false 2>/dev/null)"
    [ -n "$st" ] && printf '%s' "$st" | schreiben status.json
    case "$st" in
      *'"BackendState": "Running"'*)
        fs="$(ts funnel status --json 2>/dev/null)"
        printf '%s' "$fs" | schreiben funnel.json
        case "$fs" in *AllowFunnel*) offen=1 ;; *) offen="" ;; esac
        if [ -e "$A/funnel" ] && [ -z "$offen" ] && ! lebt "$FUNNEL"; then
          # Ist Funnel im Konto noch nicht erlaubt, nennt der Befehl einen Link und wartet auf die Freigabe.
          timeout 120 tailscale --socket="$SOCK" funnel --bg --yes "$ZIEL" > "$A/funnel.txt" 2>&1 &
          FUNNEL=$!
        elif [ ! -e "$A/funnel" ] && [ -n "$offen" ]; then
          ts funnel reset >/dev/null 2>&1
        fi
        ;;
      *)
        if ! lebt "$UP"; then
          # wartet, bis jemand den Anmelde-Link (AuthURL in status.json) bestätigt
          # shellcheck disable=SC2086
          ts up --hostname="${STREAMBOT_TAILSCALE_NAME:-streambot}" --accept-dns=false --timeout=10m $STREAMBOT_TAILSCALE_EXTRA >/tmp/up.log 2>&1 &
          UP=$!
        fi
        ;;
    esac
  elif [ -n "$DAEMON" ]; then
    stoppen
  fi
  # mit wait statt nur sleep reagiert das Skript sofort auf docker stop
  sleep 3 & wait $!
done
