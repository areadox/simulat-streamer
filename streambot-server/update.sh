#!/usr/bin/env bash
# Streambot-Server aktualisieren: neuesten Stand holen, Container neu bauen und starten.
# Einmalig einrichten (danach reicht der Befehl „update“):
#   sudo ln -sf "$(pwd)/update.sh" /usr/local/bin/update
set -euo pipefail

# Ordner dieses Skripts finden, auch wenn es über einen Link aufgerufen wird
ORDNER="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd)"
cd "$ORDNER"

echo "==> Neuen Stand holen …"
VORHER="$(git rev-parse --short HEAD)"
git pull --ff-only
NACHHER="$(git rev-parse --short HEAD)"

if [ "$VORHER" = "$NACHHER" ] && [ "${1:-}" != "--immer" ]; then
  echo "==> Schon aktuell ($NACHHER). Mit „update --immer“ trotzdem neu bauen."
  exit 0
fi

echo "==> Neu bauen und starten (dauert ein paar Minuten) …"
docker compose up -d --build

echo "==> Alte Images aufräumen …"
docker image prune -f >/dev/null || true

echo "==> Fertig: $VORHER → $NACHHER"
git log --oneline "$VORHER..$NACHHER" 2>/dev/null | sed 's/^/    /' | head -20
echo "Installierte Overlays bekommen ihre neuen Dateien automatisch beim Start."
