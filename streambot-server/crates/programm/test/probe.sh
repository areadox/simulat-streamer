#!/usr/bin/env bash
# Probiert das Programm für Mac oder Linux vom ersten Start bis zum Update aus.
#   probe.sh <alte Ausgabe> <Ordner mit neuer Ausgabe und stand-*.json>
# Nur für den Workflow gedacht: überschreibt eine vorhandene Installation samt Daten!
set -euo pipefail
[ -n "${CI:-}" ] || { echo 'Nur im Workflow ausführen'; exit 1; }
alt=$(realpath "$1") neu=$(realpath "$2")
hier=$(cd "$(dirname "$0")" && pwd)
aus=$PWD/probe
mkdir -p "$aus"
url=http://127.0.0.1:8091
overlays=http://127.0.0.1:8080
mac=$([ "$(uname)" = Darwin ] && echo 1 || true)

if [ "$mac" ]; then
  daten="$HOME/Library/Application Support/Simulat-Streamer"
  app=/Applications/Simulat-Streamer.app
  exe=$app/Contents/MacOS/simulat-streamer
  ffmpeg=$app/Contents/MacOS/ffmpeg
  autostart="$HOME/Library/LaunchAgents/de.areadox.simulat-streamer.plist"
  stand=stand-mac.json
  start() { open "$app" --args "$@"; }
else
  daten="$HOME/.local/share/Simulat-Streamer"
  mkdir -p "$aus/mit leerzeichen"
  exe="$aus/mit leerzeichen/Simulat-Streamer.AppImage"
  autostart="$HOME/.config/autostart/simulat-streamer.desktop"
  stand=stand-linux.json
  start() { "$exe" "$@" > "$aus/ausgabe.txt" 2>&1 & disown; }
fi

ok() { echo "ok  $1"; }
fehler() { echo "FEHLER: $1"; exit 1; }
pruefe() { local was=$1; shift; "$@" || fehler "$was"; ok "$was"; }
warte() { # <was> <Sekunden> <Befehl …>
  local was=$1 bis=$((SECONDS + $2)); shift 2
  until "$@" 2>/dev/null; do
    [ $SECONDS -lt $bis ] || fehler "$was"
    sleep 0.5
  done
  ok "$was"
}
api() { # <Pfad> [JSON]
  if [ $# -gt 1 ]; then
    curl -sSf -m 15 -H 'Content-Type: application/json' -d "$2" "$url/api/$1"
  else
    curl -sSf -m 15 "$url/api/$1"
  fi
}
hat() { api "$1" | jq -e "$2" >/dev/null; }       # <Pfad> <Bedingung für jq>
code() { [ "$(curl -s -o /dev/null -w '%{http_code}' "${@:2}")" = "$1" ]; }
prozesse() { pgrep -f "$1" || true; }
pid() { cat "$daten/laeuft.lock"; }
tot() { [[ "$(ps -o stat= -p "$1")" =~ ^(Z.*)?$ ]]; }
weg() { [ -z "$(prozesse "$1")" ]; }
FF='/ffmpeg -hide_banner'

ende() {
  local r=$?
  cp "$daten"/protokoll/*.log "$aus/" 2>/dev/null || true
  tail -60 "$daten/protokoll/simulat-streamer.log" 2>/dev/null || true
  [ -z "${web:-}" ] || kill "$web" || true
  "$exe" --beenden || true
  if [ "$mac" ]; then screencapture -x "$aus/ende.png" || true; fi
  exit $r
}
trap ende EXIT

# ---------- Installieren ----------
if [ "$mac" ]; then
  dmg=/Volumes/Simulat-Streamer
  hdiutil attach -nobrowse -readonly "$alt"
  # vom Laufwerk aus soll es nur einen Hinweis geben
  open "$dmg/Simulat-Streamer.app" --args --leise
  ditto "$dmg/Simulat-Streamer.app" "$app"
  sleep 3
  screencapture -x "$aus/hinweis-programme.png" || true
  if curl -s -m 2 "$url" >/dev/null; then fehler 'startet nicht aus dem DMG'; fi
  pkill -x simulat-streamer || true
  hdiutil detach -force "$dmg"
  lipo "$exe" -verify_arch arm64 x86_64
  lipo "$ffmpeg" -verify_arch arm64 x86_64
  spctl --assess -vv "$app" || echo '(erwartet: nicht bei Apple angemeldet)'
else
  cp "$alt" "$exe"
  chmod +x "$exe"
fi

start --leise
warte 'Weboberfläche antwortet ohne Anmeldung' 60 hat me .openMode
pruefe 'WebSocket-Passwort ist gesetzt' hat me '.wsPassword | length == 32'
passwort=$(api me | jq -r .wsPassword)
if [ "$mac" ]; then
  lauscht() { lsof -nP -a -p "$(pid)" -iTCP -sTCP:LISTEN | tail -n +2; }
else
  lauscht() { ss -ltnpH | grep "pid=$(pid),"; }
fi
lauscht
pruefe 'vier Ports, nur auf diesem Computer' [ "$(lauscht | grep -c '127\.0\.0\.1:')" = 4 -a "$(lauscht | wc -l)" -eq 4 ]
pruefe 'fremder Name wird abgelehnt' code 403 -H 'Host: boese.example' "$url/"
pruefe 'Programm und System stehen in der API' hat internet ".programm and .system == \"$([ "$mac" ] && echo macos || echo linux)\""
pruefe 'Twitch-Client-ID ist eingebaut' hat status .modules.twitch.configured
nummer=$(pid)
"$exe" --leise
pruefe 'läuft nur einmal' [ "$(pid)" = "$nummer" ]
"$exe" --autostart-an
pruefe 'Autostart eingetragen' grep -qF "$(basename "$exe")" "$autostart"
if [ "$mac" ]; then
  plutil -lint "$autostart"
else
  eintrag="$HOME/.local/share/applications/simulat-streamer.desktop"
  warte 'Eintrag im Anwendungsmenü' 10 test -s "$eintrag"
  desktop-file-validate "$eintrag" "$autostart"
  ffmpeg=$(tr '\0' '\n' < "/proc/$(pid)/environ" | sed -n 's/^APPDIR=//p')/programm/ffmpeg
fi

# ---------- Symbol und Menü ----------
if [ "$mac" ]; then
  # der Klick wartet, bis das Menü wieder zu ist, deshalb liest ein zweiter Aufruf die Einträge
  leiste='set l to last menu bar of (first process whose name is "simulat-streamer")'
  osascript -e "tell application \"System Events\"" -e "$leiste" -e 'click menu bar item 1 of l' -e 'end tell' &
  klick=$!
  sleep 3
  menue=$(osascript -e "tell application \"System Events\"" -e "$leiste" -e 'get name of every menu item of menu 1 of menu bar item 1 of l' -e 'end tell' 2>&1 || true)
  screencapture -x "$aus/menue.png" || true
  osascript -e 'tell application "System Events" to key code 53' || true
  kill $klick 2>/dev/null || true
  echo "$menue"
  # erlaubt der Rechner die Fernbedienung nicht, lässt sich das nicht prüfen
  if ! grep -q 'not allowed\|-1743\|-25211' <<< "$menue"; then
    pruefe 'Menü am Symbol' grep -q 'Weboberfläche öffnen\|Open web interface' <<< "$menue"
  fi
else
  bus() { gdbus call --session --dest "org.kde.StatusNotifierItem-$(pid)-1" --object-path /MenuBar --method "com.canonical.dbusmenu.$1" "${@:2}"; }
  menue=$(bus GetLayout -- 0 -1 '[]')
  echo "$menue"
  pruefe 'Menü am Symbol' grep -q 'Weboberfläche öffnen\|Open web interface' <<< "$menue"
  id=$(grep -oE "\(([0-9]+), \{[^}]*(Bei der Anmeldung starten|Start at login)" <<< "$menue" | grep -oE '[0-9]+' | head -1)
  bus Event "$id" clicked '<0>' 0
  warte 'Klick im Menü schaltet den Autostart aus' 5 test ! -e "$autostart"
  "$exe" --autostart-an
fi

# ---------- Overlays ----------
api overlays/alert-overlay/install '{}' >/dev/null
overlay=$(api me | jq -r .overlayPath)
pruefe 'Overlay wird ausgeliefert' grep -q STREAMBOT_SERVER <(curl -sL "$overlays${overlay}alert-overlay/follow-alert.html")
pruefe 'alte Overlay-Adresse führt zur neuen' grep -q "':8080'" <(curl -s "$url${overlay}alert-overlay/follow-alert.html")

# ---------- Multistream mit dem mitgelieferten FFmpeg ----------
pruefe 'FFmpeg gefunden' [ "$(api ops/multistream.status '{}' | jq .ffmpeg)" = true ]
if [ "$mac" ]; then fremd=$(otool -L "$ffmpeg" | grep -vE '^/|/usr/lib/|/System/' || true); else fremd=$(ldd "$ffmpeg" | grep -vE 'vdso|ld-linux|lib(c|m|pthread|stdc\+\+|gcc_s|dl|rt)\.so' || true); fi
pruefe 'FFmpeg braucht nichts vom Rechner' [ -z "$fremd" ]
zertifikate=$([ "$mac" ] && echo /etc/ssl/cert.pem || echo /etc/ssl/certs/ca-certificates.crt)
tls() { grep -q 'certificate verify failed' <<< "$(SSL_CERT_FILE=$1 "$ffmpeg" -hide_banner -i https://github.com/robots.txt 2>&1 || true)"; }
pruefe 'FFmpeg prüft die Zertifikate' tls /dev/null
if tls "$zertifikate"; then fehler 'FFmpeg kennt die Zertifikate des Systems'; fi

"$ffmpeg" -loglevel error -y -listen 1 -i rtmp://127.0.0.1:1936/live/test -t 5 -c copy "$aus/empfangen.flv" &
empfang=$!
api ops/multistream.setConfig "$(api ops/multistream.config '{}' | jq '.an = true | .obsHost = "127.0.0.1" | .ziele = [{id: "a", name: "Test", plattform: "eigen", url: "rtmp://127.0.0.1:1936/live", key: "test", tonspur: 1, an: true}]')" >/dev/null
port=$(api ops/multistream.config '{}' | jq .port)
warte 'FFmpeg wartet auf OBS' 10 test -n "$(sleep 3; prozesse "srt://127.0.0.1:$port")"
"$ffmpeg" -loglevel error -re -stream_loop -1 -i "$hier/probe.ts" -t 40 -c copy -f mpegts "srt://127.0.0.1:$port?mode=caller" &
sender=$!
fertig() { ! kill -0 $empfang; }
warte 'Multistream kommt am Ziel an' 45 fertig
pruefe 'mit Bild und Ton' [ "$(stat -c %s "$aus/empfangen.flv" 2>/dev/null || stat -f %z "$aus/empfangen.flv")" -gt 30000 ]
kill $sender || true
# Pegel und Vorschau des Testmodus
"$ffmpeg" -hide_banner -nostats -loglevel verbose -i "$aus/empfangen.flv" -filter_complex '[0:a:0]ebur128=framelog=verbose[p]' -map '[p]' -f null - \
  -map 0:v:0 -vf fps=1,scale=640:-2 -q:v 5 -update 1 -y "$aus/vorschau.jpg" 2> "$aus/pegel.txt"
pruefe 'Pegel und Vorschau' [ -s "$aus/vorschau.jpg" -a "$(grep -c ' M:' "$aus/pegel.txt")" -gt 5 ]

# ---------- Client-ID eintragen, startet neu ----------
nummer=$(pid)
api programm '{"twitchClientId":"abcdefghij0123456789abcdefghij"}'
neu_gestartet() { [ "$(pid)" != "$nummer" ] && hat status .modules.twitch.configured; }
warte 'Neustart nach dem Eintragen der Client-ID' 40 neu_gestartet
eins() { [ "$(prozesse "$FF" | wc -l)" -eq 1 ]; }
warte 'altes FFmpeg ist weg, neues wartet auf OBS' 15 eins

# ---------- abgestürzt und beendet ----------
kill -9 "$(pid)"
warte 'FFmpeg endet mit dem Programm, auch nach einem Absturz' 10 weg "$FF"
start --leise
warte 'startet wieder' 40 hat me .openMode
nummer=$(pid)
"$exe" --beenden
warte 'beendet sich auf Wunsch' 5 tot "$nummer"
warte 'FFmpeg auch' 5 weg "$FF"

# ---------- Port belegt ----------
# am Mac bleibt der Port manchmal noch kurz besetzt, obwohl das Programm schon beendet ist
frei() { python3 -c 'import socket; socket.create_server(("127.0.0.1",8080))'; }
warte 'Port 8080 ist frei' 30 frei
python3 -c 'import socket,time; s=socket.create_server(("127.0.0.1",8080)); time.sleep(25)' &
sleep 1
start --leise
belegt() { grep -q 'Port 8080 ist schon' "$daten/protokoll/simulat-streamer.log"; }
warte 'belegter Port wird gemeldet' 30 belegt
sleep 2
if [ "$mac" ]; then screencapture -x "$aus/port-belegt.png" || true; fi
if [ "$mac" ]; then pkill -x simulat-streamer || true; fi # wartet dort auf eine Antwort
wait %% 2>/dev/null || true
sleep 1

# ---------- Update ----------
printf 'STREAMBOT_UPDATE_URL=http://127.0.0.1:8099\nSTREAMBOT_GITHUB_API=http://127.0.0.1:8099\n' >> "$daten/einstellungen.env"
python3 -m http.server 8099 --bind 127.0.0.1 --directory "$neu" 2>/dev/null &
web=$!
warte 'Update liegt bereit' 60 curl -sf -m 2 -o /dev/null "http://127.0.0.1:8099/$stand"
warte 'Port 8080 wieder frei' 30 frei
start --leise
warte 'Update wird angeboten' 60 hat update '.stand.neu | length == 1'
api update '{"aktion":"starten"}' >/dev/null
warte 'ohne Echtheitsnachweis wird nichts installiert' 60 hat update '.stand.update | .zustand == "fehler" and (.meldung | test("Echtheitsnachweis|proof of authenticity"))'
pruefe 'und auch nichts geladen' [ -z "$(find "$daten/data/update" -name 'simulat-streamer-*')" ]
nummer=$(pid)
"$exe" --beenden
warte 'beendet für den zweiten Versuch' 10 tot "$nummer"
echo 'STREAMBOT_UPDATE_UNGEPRUEFT=1' >> "$daten/einstellungen.env"
start --leise
warte 'Update wird wieder angeboten' 60 hat update '.stand.neu | length == 1'
api update '{"aktion":"starten"}' >/dev/null
warte 'Update installiert sich und startet neu' 180 hat update ".stand.update.zustand == \"fertig\" and .stand.aktuell == $(jq .commit "$neu/$stand")"
pruefe 'Daten sind noch da' hat me ".wsPassword == \"$passwort\""
pruefe 'nichts Halbes übrig' [ -z "$(find "$(dirname "$exe")" "$([ "$mac" ] && echo /Applications || dirname "$exe")" -maxdepth 1 -iname '.simulat-streamer*')" ]
if [ "$mac" ]; then codesign --verify --deep --strict "$app"; fi
nummer=$(pid)
"$exe" --beenden
warte 'beendet' 5 tot "$nummer"
