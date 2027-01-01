#!/usr/bin/env bash
# Baut das Programm für das System, auf dem es läuft, und packt es.
#   bauen.sh <Ordner von ffmpeg.sh> <Zielordner> [<Nummer> <Commit>]
# Ohne Nummer und Commit gilt der Stand aus Git. Im Zielordner liegen danach die Ausgabe und die
# Angaben für das Update (stand-*.json), dazu sb-echtheit für programm-freigeben.yaml.
set -euo pipefail
paket=$(cd "$(dirname "$0")" && pwd)
ffmpeg=$(cd "$1" && pwd)
mkdir -p "$2"
ziel=$(cd "$2" && pwd)
cd "$paket/../../.."

export SIMULAT_NUMMER=${3:-$(git rev-list --count HEAD)}
export SIMULAT_COMMIT=${4:-$(git rev-parse --short=7 HEAD)}
SIMULAT_TEXT=$(git log -1 --format=%s)
SIMULAT_ZEIT=$(git log -1 --format=%cI)
export SIMULAT_TEXT SIMULAT_ZEIT

if [ "$(uname)" = Darwin ]; then
  export MACOSX_DEPLOYMENT_TARGET=12.0
  datei=simulat-streamer-mac.dmg stand=stand-mac.json
  cargo build --release --locked -p simulat-streamer --target aarch64-apple-darwin --target x86_64-apple-darwin
  cargo build --release --locked -p sb-echtheit --target aarch64-apple-darwin
  cp target/aarch64-apple-darwin/release/sb-echtheit "$ziel/"
  lipo -create target/{aarch64,x86_64}-apple-darwin/release/simulat-streamer -output target/simulat-streamer-universal
  "$paket/mac.sh" target/simulat-streamer-universal "$ffmpeg" "$(cut -d- -f1 VERSION)" "$ziel/$datei"
else
  datei=simulat-streamer-linux.AppImage stand=stand-linux.json
  cargo build --release --locked -p simulat-streamer -p sb-echtheit
  cp target/release/sb-echtheit "$ziel/"
  "$paket/linux.sh" target/release/simulat-streamer "$ffmpeg" "$ziel/$datei"
fi

jq -n --arg commit "$SIMULAT_COMMIT" --arg text "$SIMULAT_TEXT" --arg zeit "$SIMULAT_ZEIT" \
  --arg sha256 "$(openssl dgst -sha256 -r "$ziel/$datei" | cut -d' ' -f1)" --argjson nummer "$SIMULAT_NUMMER" \
  '{nummer: $nummer, commit: $commit, text: $text, zeit: $zeit, sha256: $sha256}' > "$ziel/$stand"
cat "$ziel/$stand"
