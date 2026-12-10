#!/bin/sh
# Safe read-only pilot demo. Set BIN to the release binary.
#
# Usage:
#   BIN=/tmp/pe-demo/patch-engine scripts/pilot-demo.sh
#
# Optional:
#   APP=firefox CATALOG=https://example.com/catalog.json scripts/pilot-demo.sh
set -eu

BIN=${BIN:-./patch-engine}
APP=${APP:-firefox}
CATALOG=${CATALOG:-https://github.com/HelloWorld-PC/patch-engine/releases/latest/download/catalog.json}

if [ ! -x "$BIN" ]; then
  echo "BIN=$BIN is not executable; point it at the release binary" >&2
  exit 1
fi

echo "== doctor =="
"$BIN" doctor

echo
echo "== check --json =="
"$BIN" check --catalog "$CATALOG" --json

echo
echo "== plan --json ($APP) =="
"$BIN" plan --catalog "$CATALOG" --app "$APP" --json

echo
echo "== install --dry-run ($APP) =="
"$BIN" install "$APP" --user-mode --dry-run --catalog "$CATALOG"

echo
echo "== status --json =="
"$BIN" status --json

echo
echo "Read-only demo complete. For the real user-mode install:"
echo "  $BIN install $APP --user-mode --catalog $CATALOG"
