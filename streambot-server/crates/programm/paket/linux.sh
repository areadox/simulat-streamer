#!/usr/bin/env bash
# Packt das gebaute Programm als AppImage.
#   linux.sh <simulat-streamer> <Ordner von ffmpeg.sh> <Zieldatei>
set -euo pipefail
hier=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$hier/../../../.." && pwd)

# Startteil jeder AppImage: hängt das angehängte Dateisystem ein und startet daraus AppRun
RUNTIME=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -sSfL --retry 3 -o "$tmp/runtime" "$RUNTIME"
echo "$RUNTIME_SHA256  $tmp/runtime" | sha256sum -c --quiet

app=$tmp/app
mkdir -p "$app/programm/overlays"
install -m755 "$1" "$app/programm/simulat-streamer"
install -m755 "$2/ffmpeg" "$app/programm/ffmpeg"
cp "$2"/*.txt "$app/programm/"
cp "$repo/LICENSE" "$app/programm/LIZENZ.txt"
cp "$repo/streambot-server/crates/sb-api/web/lizenzen.txt" "$app/programm/FREMDE-LIZENZEN.txt"
cp -r "$repo"/*-overlay "$app/programm/overlays/"
cat > "$app/AppRun" <<'TXT'
#!/bin/sh
exec "$APPDIR/programm/simulat-streamer" "$@"
TXT
chmod 755 "$app/AppRun"
cp "$hier/../simulat-streamer.png" "$app/simulat-streamer.png"
ln -s simulat-streamer.png "$app/.DirIcon"
cat > "$app/simulat-streamer.desktop" <<'TXT'
[Desktop Entry]
Type=Application
Name=Simulat-Streamer
Exec=simulat-streamer
Icon=simulat-streamer
Categories=AudioVideo;
TXT

mksquashfs "$app" "$tmp/inhalt" -root-owned -noappend -comp zstd -Xcompression-level 19 -quiet -no-progress
cat "$tmp/runtime" "$tmp/inhalt" > "$3"
chmod 755 "$3"
