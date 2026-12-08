#!/usr/bin/env bash
# Build a release binary with a protected catalog trust root.
set -euo pipefail

cd "$(dirname "$0")/.."
pubkeys="${PATCH_ENGINE_CATALOG_PUBKEY:-}"

if [[ -z "$pubkeys" ]]; then
  echo "PATCH_ENGINE_CATALOG_PUBKEY is not set" >&2
  echo "set it to the protected release public key(s), comma-separated during rotation" >&2
  exit 1
fi

dev_key="$(cat catalog/catalog.pub)"
if printf '%s' "$pubkeys" | tr -s ',[:space:]' '\n' | grep -Fxq "$dev_key"; then
  echo "refusing to build a release that trusts the committed dev catalog key" >&2
  exit 1
fi

PATCH_ENGINE_CATALOG_PUBKEY="$pubkeys" cargo build --release --locked -p patch-engine
echo "built target/release/patch-engine"
