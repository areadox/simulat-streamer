#!/usr/bin/env bash
# Baut das FFmpeg für die Mac- und Linux-Ausgabe: nur mit dem, was der Multistream braucht
# (SRT-Eingang, RTMP/RTMPS/SRT-Ausgang, Pegel und Vorschau), ohne fremde Bibliotheken auf dem Rechner.
#   ffmpeg.sh <Zielordner>    legt dort ffmpeg, FFMPEG.txt und die Lizenztexte ab
# Auf dem Mac entsteht eine Datei für Apple- und Intel-Prozessoren.
set -euo pipefail

FFMPEG=(https://github.com/FFmpeg/FFmpeg n9.0.3 76c070aa057b590b75343e848f8b98b03c496572)
SRT=(https://github.com/Haivision/srt v1.5.7 899348d8318eb9a3c5a5b6ec43c4a1114288773a)
OPENSSL=(https://github.com/openssl/openssl openssl-3.5.9 45e844fa2a14ec92d146bd8f5778ac130b6625fb)

mkdir -p "$1"
ziel=$(cd "$1" && pwd)
bau=$(mktemp -d)
trap 'rm -rf "$bau"' EXIT
cd "$bau"
kerne=$(getconf _NPROCESSORS_ONLN)

# Quellen holen und prüfen, dass hinter dem Namen noch derselbe Stand steckt
holen() {
  git -c advice.detachedHead=false clone -q --depth 1 --branch "$3" "$2" "$1"
  [ "$(git -C "$1" rev-parse HEAD)" = "$4" ] || { echo "$2 $3 hat einen anderen Stand als erwartet" >&2; exit 1; }
}
holen ffmpeg "${FFMPEG[@]}"
holen srt "${SRT[@]}"
holen openssl "${OPENSSL[@]}"

# bauen <Prozessor> <OpenSSL-Name> <Schalter für den Compiler>
bauen() {
  local p=$bau/fertig-$1 flags=$3 mac=() ffmac=()
  if [ "$(uname)" = Darwin ]; then
    mac=(-DCMAKE_OSX_ARCHITECTURES="$1" -DCMAKE_OSX_DEPLOYMENT_TARGET=12.0)
    ffmac=(--enable-cross-compile --target-os=darwin --arch="$1" --cc="clang $flags" --extra-ldflags="$flags")
  fi
  mkdir -p "$bau/$1"/{openssl,srt,ffmpeg}

  cd "$bau/$1/openssl"
  # shellcheck disable=SC2086
  "$bau/openssl/Configure" "$2" --prefix="$p" --libdir=lib no-shared no-tests no-apps no-docs no-module $flags >/dev/null
  make -j"$kerne" >/dev/null
  make install_dev >/dev/null

  cmake -S "$bau/srt" -B "$bau/$1/srt" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$p" -DCMAKE_INSTALL_LIBDIR=lib \
    -DENABLE_SHARED=OFF -DENABLE_STATIC=ON -DENABLE_APPS=OFF -DOPENSSL_ROOT_DIR="$p" -DOPENSSL_USE_STATIC_LIBS=ON \
    -DCMAKE_POLICY_VERSION_MINIMUM=3.5 ${mac[@]+"${mac[@]}"} >/dev/null
  cmake --build "$bau/$1/srt" -j"$kerne" >/dev/null
  cmake --install "$bau/$1/srt" >/dev/null

  cd "$bau/$1/ffmpeg"
  PKG_CONFIG_LIBDIR="$p/lib/pkgconfig" "$bau/ffmpeg/configure" --pkg-config=pkg-config --pkg-config-flags=--static \
    --disable-autodetect --disable-doc --disable-debug --disable-ffplay --disable-ffprobe --disable-avdevice \
    --enable-version3 --enable-openssl --enable-libsrt ${ffmac[@]+"${ffmac[@]}"} >/dev/null \
    || { tail -30 ffbuild/config.log >&2; exit 1; }
  make -j"$kerne" ffmpeg >/dev/null
}

if [ "$(uname)" = Darwin ]; then
  bauen arm64 darwin64-arm64-cc '-arch arm64 -mmacosx-version-min=12.0'
  bauen x86_64 darwin64-x86_64-cc '-arch x86_64 -mmacosx-version-min=12.0'
  lipo -create "$bau"/{arm64,x86_64}/ffmpeg/ffmpeg -output "$ziel/ffmpeg"
  strip "$ziel/ffmpeg"
else
  bauen x86_64 linux-x86_64 ''
  strip -o "$ziel/ffmpeg" "$bau/x86_64/ffmpeg/ffmpeg"
fi

cp "$bau/ffmpeg/COPYING.LGPLv3" "$ziel/FFMPEG-LIZENZ.txt"
cp "$bau/srt/LICENSE" "$ziel/SRT-LIZENZ.txt"
cp "$bau/openssl/LICENSE.txt" "$ziel/OPENSSL-LIZENZ.txt"
cat > "$ziel/FFMPEG.txt" <<TXT
FFmpeg ${FFMPEG[1]} (LGPLv3) mit SRT ${SRT[1]} (MPL 2.0) und ${OPENSSL[1]} (Apache 2.0), unverändert gebaut aus
${FFMPEG[0]}
${SRT[0]}
${OPENSSL[0]}
Bauanleitung: https://github.com/areadox/simulat-streamer/blob/main/streambot-server/crates/programm/paket/ffmpeg.sh
TXT
