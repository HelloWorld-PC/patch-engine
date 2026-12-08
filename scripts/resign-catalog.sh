#!/usr/bin/env bash
# Rebuild and re-sign the committed catalog with the development key.
set -euo pipefail

cd "$(dirname "$0")/.."
key="${PATCH_ENGINE_CATALOG_KEY:-$HOME/.config/patch-engine/catalog/catalog.key}"

if [[ ! -f "$key" ]]; then
  echo "catalog key not found: $key" >&2
  echo 'set PATCH_ENGINE_CATALOG_KEY or keep the dev key at the default path' >&2
  exit 1
fi

cargo run -q -p patch-engine -- catalog build catalog --out catalog/catalog.json --key "$key"
cargo run -q -p patch-engine -- catalog verify catalog/catalog.json --key catalog/catalog.pub
echo "rebuilt and verified catalog/catalog.json"
