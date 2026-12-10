#!/bin/sh
# Sign the release catalog with an offline release key and verify it.
#
# Usage: scripts/release-catalog-sign.sh <private-key> <public-key> [output]
#
# The committed catalog/catalog.json is the development catalog. This writes a
# release-signed copy elsewhere (dist/catalog.json by default) so the repo's
# development trust root is not replaced.
set -eu

KEY=${1:?usage: release-catalog-sign.sh <private-key> <public-key> [output]}
PUB=${2:?usage: release-catalog-sign.sh <private-key> <public-key> [output]}
OUT=${3:-dist/catalog.json}

if [ ! -f "$KEY" ]; then
  echo "missing private key: $KEY" >&2
  exit 1
fi
if [ ! -f "$PUB" ]; then
  echo "missing public key: $PUB" >&2
  exit 1
fi

mkdir -p "$(dirname "$OUT")"
cargo run -q -p patch-engine -- catalog build catalog --out "$OUT" --key "$KEY"
cargo run -q -p patch-engine -- catalog verify "$OUT" --key "$PUB"

echo
echo "signed release catalog: $OUT"
shasum -a 256 "$OUT"
echo
echo "Publish it at the profile catalog_url, then verify a release binary with:"
echo "  patch-engine catalog verify <downloaded-catalog.json> --key $PUB"
