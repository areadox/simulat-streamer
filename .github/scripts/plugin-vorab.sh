#!/usr/bin/env bash
# Stellt ein fertig gebautes Plugin als Vorabversion bereit. Zur stabilen Version wird es erst durch
# stabil.yaml.
#   plugin-vorab.sh <Release, z. B. obs-plugin-vorab> <Name> <Version> <Text> <Datei>…
set -euo pipefail
tag=$1 titel=$2 version=$3 text=$4
shift 4

# GitHub antwortet beim Hochladen ab und zu mit einem Fehler, deshalb bis zu drei Versuche
hoch() { for n in 1 2 3; do gh release upload "$@" --clobber && return; sleep $((n * 10)); done; return 1; }

gh release view "$tag" > /dev/null 2>&1 \
  || gh release create "$tag" --prerelease --target "$GITHUB_SHA" --title "$titel" --notes "Wird gerade hochgeladen."
# Solange die Dateien wechseln, steht hier kein Commit. So gibt stabil.yaml nie eine Mischung frei.
gh release edit "$tag" --prerelease --notes "Wird gerade aktualisiert."
hoch "$tag" "$@"
# An der Version im Titel erkennt der Server, ob es ein Update gibt, am Commit stabil.yaml den Stand.
gh release edit "$tag" --prerelease --title "$titel (Vorabversion) $version" --notes "$text

Das ist eine Vorabversion. Die stabile Version steht unter https://github.com/$GITHUB_REPOSITORY/releases/tag/${tag%-vorab}

Commit: $GITHUB_SHA"
