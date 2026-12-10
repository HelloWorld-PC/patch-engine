#!/bin/sh
# Generate the offline release catalog key pair.
#
# Usage: scripts/release-keygen.sh [output-directory]
#
# The default is ~/.config/patch-engine/release. The private key is written with
# mode 0600 and the directory with mode 0700. The script refuses to overwrite an
# existing pair.
set -eu

OUT=${1:-"$HOME/.config/patch-engine/release"}

if [ -e "$OUT/catalog.key" ] || [ -e "$OUT/catalog.pub" ]; then
  echo "$OUT already contains a key pair; refusing to overwrite" >&2
  exit 1
fi

mkdir -p "$OUT"
chmod 700 "$OUT"

cargo run -q -p patch-engine -- catalog keygen --out "$OUT"

echo
echo "release public key:"
cat "$OUT/catalog.pub"
echo
echo "Next:"
echo "  1. Store $OUT/catalog.key offline or in a secret manager."
echo "  2. Set the repository variable PATCH_ENGINE_CATALOG_PUBKEY to the public key above."
echo "  3. Sign the release catalog with scripts/release-catalog-sign.sh."
echo "  4. Never commit the private key or copy it into the repository."
