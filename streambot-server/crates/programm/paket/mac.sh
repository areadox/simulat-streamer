#!/usr/bin/env bash
# Packt das gebaute Programm als Simulat-Streamer.app in ein DMG.
#   mac.sh <simulat-streamer> <Ordner von ffmpeg.sh> <Version> <Zieldatei>
#
# Ohne Apple-Entwicklerkonto gibt es nur eine Ad-hoc-Signatur: Apple-Prozessoren verlangen sie, macOS
# warnt beim ersten Öffnen aber trotzdem.
set -euo pipefail
hier=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$hier/../../../.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

app=$tmp/dmg/Simulat-Streamer.app
inhalt=$app/Contents
mkdir -p "$inhalt/MacOS" "$inhalt/Resources/overlays" "$inhalt/Resources/Lizenzen"
install -m755 "$1" "$inhalt/MacOS/simulat-streamer"
install -m755 "$2/ffmpeg" "$inhalt/MacOS/ffmpeg"
cp "$2"/*.txt "$inhalt/Resources/Lizenzen/"
cp "$repo/LICENSE" "$inhalt/Resources/Lizenzen/LIZENZ.txt"
cp "$repo/streambot-server/crates/sb-api/web/lizenzen.txt" "$inhalt/Resources/Lizenzen/FREMDE-LIZENZEN.txt"
cp -R "$repo"/*-overlay "$inhalt/Resources/overlays/"

bilder=$tmp/symbol.iconset
mkdir "$bilder"
for g in 16 32 128 256; do
  sips -z $g $g "$hier/../simulat-streamer.png" --out "$bilder/icon_${g}x$g.png" >/dev/null
done
for g in 16 32 128; do
  sips -z $((g * 2)) $((g * 2)) "$hier/../simulat-streamer.png" --out "$bilder/icon_${g}x$g@2x.png" >/dev/null
done
iconutil -c icns -o "$inhalt/Resources/simulat-streamer.icns" "$bilder"

cat > "$inhalt/Info.plist" <<TXT
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key>
	<string>de.areadox.simulat-streamer</string>
	<key>CFBundleName</key>
	<string>Simulat-Streamer</string>
	<key>CFBundleDisplayName</key>
	<string>Simulat-Streamer</string>
	<key>CFBundleExecutable</key>
	<string>simulat-streamer</string>
	<key>CFBundleIconFile</key>
	<string>simulat-streamer</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$3</string>
	<key>CFBundleVersion</key>
	<string>$3</string>
	<key>CFBundleDevelopmentRegion</key>
	<string>de</string>
	<key>CFBundleLocalizations</key>
	<array>
		<string>de</string>
		<string>en</string>
	</array>
	<key>LSMinimumSystemVersion</key>
	<string>12.0</string>
	<key>LSUIElement</key>
	<true/>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSLocalNetworkUsageDescription</key>
	<string>Verbindet sich mit OBS und anderen Geräten in deinem Heimnetz. / Connects to OBS and other devices in your home network.</string>
</dict>
</plist>
TXT
plutil -lint -s "$inhalt/Info.plist"

codesign --force --sign - "$inhalt/MacOS/ffmpeg"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"

ln -s /Applications "$tmp/dmg/Programme"
cat > "$tmp/dmg/Zuerst lesen - Read me.txt" <<'TXT'
1. Simulat-Streamer in den Ordner "Programme" ziehen und dort öffnen.
2. macOS blockiert das Programm beim ersten Mal, weil es nicht bei Apple angemeldet ist. Auf "Fertig" klicken.
3. Systemeinstellungen > Datenschutz & Sicherheit, ganz unten bei "Simulat-Streamer wurde blockiert" auf "Dennoch öffnen" klicken und mit dem Mac-Passwort bestätigen.
Danach startet es normal, auch nach Updates. Oben in der Menüleiste erscheint sein Symbol.

1. Drag Simulat-Streamer into the "Programme" (Applications) folder and open it there.
2. macOS blocks the program the first time because it is not registered with Apple. Click "Done".
3. System Settings > Privacy & Security, scroll down to "Simulat-Streamer was blocked", click "Open Anyway" and confirm with your Mac password.
After that it starts normally, also after updates. Its icon appears in the menu bar at the top.
TXT

rm -f "$4"
# hdiutil meldet auf Build-Rechnern manchmal „Resource busy“, dann noch einmal
for versuch in 1 2 3 4 5; do
  hdiutil create -quiet -volname Simulat-Streamer -srcfolder "$tmp/dmg" -fs HFS+ -format ULFO "$4" && break
  [ "$versuch" = 5 ] && exit 1
  rm -f "$4"
  sleep 5
done
