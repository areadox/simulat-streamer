#!/usr/bin/env bash
# Startet OBS und prüft im Protokoll, dass es das installierte Plugin lädt. Für den Workflow.
#   laedt-in-obs.sh <OBS> <Einstellungsordner von OBS>
set -euo pipefail
[ -n "${CI:-}" ] || { echo 'Nur im Workflow ausführen'; exit 1; }
export QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-$([ "$(uname)" = Darwin ] && echo cocoa || echo xcb)}
export LIBGL_ALWAYS_SOFTWARE=1
version=$(jq -r .version "$(dirname "$0")/../buildspec.json")

# ohne den Einrichtungsassistenten beim ersten Start
mkdir -p "$2"
for datei in global.ini user.ini; do
  printf '[General]\nFirstRun=true\nMacOSPermissionsDialogLastShown=1\nEnableAutoUpdates=false\n' > "$2/$datei"
done

"$1" --multi --disable-shutdown-check --disable-missing-files-check --verbose > obs.log 2>&1 &
obs=$!
for _ in $(seq 60); do
  sleep 1
  if grep -q 'streambot-multistream.*geladen\|streambot-multistream.*loaded' obs.log || ! kill -0 $obs 2>/dev/null; then break; fi
done
sleep 5
if [ "$(uname)" = Darwin ]; then screencapture -x obs.png || true; else import -window root obs.png || true; fi
kill $obs 2>/dev/null || true
grep -i 'streambot' obs.log || true
grep -q "streambot-multistream.*$version" obs.log || { tail -80 obs.log; echo 'FEHLER: OBS hat das Plugin nicht geladen'; exit 1; }
echo "ok  OBS lädt das Plugin $version"
