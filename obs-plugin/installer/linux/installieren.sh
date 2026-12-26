#!/bin/sh
# Kopiert das Plugin in den Plugin-Ordner von OBS, für das eigene Benutzerkonto und ohne Adminrechte.
#   ./installieren.sh              installieren oder auf diesen Stand bringen
#   ./installieren.sh --entfernen  wieder löschen
set -eu
name=streambot-multistream
hier=$(cd "$(dirname "$0")" && pwd)

case "${LANG:-}" in
  de*) sagen() { echo "$1"; } ;;
  *) sagen() { echo "$2"; } ;;
esac

if pgrep -x obs >/dev/null 2>&1; then
  sagen 'Bitte erst OBS schließen und dann noch einmal starten.' 'Please close OBS first, then run this again.'
  exit 1
fi

# OBS aus den Paketen der Distribution und OBS als Flatpak (Flathub) haben eigene Ordner.
normal=${XDG_CONFIG_HOME:-$HOME/.config}/obs-studio
flatpak=$HOME/.var/app/com.obsproject.Studio
fertig=
for ordner in "$normal" "$flatpak/config/obs-studio"; do
  case "$ordner" in
    "$normal") [ -d "$normal" ] || command -v obs >/dev/null 2>&1 || continue ;;
    *) [ -d "$flatpak" ] || continue ;;
  esac
  ziel=$ordner/plugins/$name/bin/64bit
  if [ "${1:-}" = --entfernen ]; then
    rm -f "$ziel/$name.so"
    rmdir "$ziel" "$ordner/plugins/$name/bin" "$ordner/plugins/$name" 2>/dev/null || true
  else
    mkdir -p "$ziel"
    cp "$hier/$name.so" "$ziel/"
  fi
  fertig=1
  echo "$ziel"
done

if [ -z "$fertig" ]; then
  sagen 'OBS nicht gefunden. Bitte OBS installieren, einmal starten und dann noch einmal versuchen.' \
    'OBS not found. Please install OBS, start it once and then try again.'
  exit 1
fi
if [ "${1:-}" = --entfernen ]; then
  sagen 'Entfernt.' 'Removed.'
else
  sagen 'Fertig. In OBS steht das Plugin jetzt unter Docks → Simulat-Streamer Multistream.' \
    'Done. In OBS the plugin is now under Docks → Simulat-Streamer Multistream.'
fi
