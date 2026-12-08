#!/bin/sh
# Build an installer pkg for Jamf.
# Usage: packaging/build-pkg.sh <version>
#
# Optional:
#   PATCH_ENGINE_INSTALLER_IDENTITY  Developer ID Installer identity for productsign
#   PATCH_ENGINE_NOTARY_PROFILE     keychain profile for notarytool
set -eu

VERSION="${1:?usage: build-pkg.sh <version>}"
ROOT="$(mktemp -d)"
trap 'rm -rf "$ROOT"' EXIT

for binary in target/release/patch-engine target/release/patch-engine-helper; do
  if [ ! -x "$binary" ]; then
    echo "missing $binary; run cargo build --release -p patch-engine -p patch-engine-helper" >&2
    exit 1
  fi
done

mkdir -p \
  "$ROOT/usr/local/bin" \
  "$ROOT/usr/local/libexec" \
  "$ROOT/Library/LaunchDaemons" \
  "$ROOT/Library/LaunchAgents"
cp target/release/patch-engine "$ROOT/usr/local/bin/"
cp target/release/patch-engine-helper "$ROOT/usr/local/libexec/"
cp packaging/com.helloworldpc.patch-engine.helper.plist "$ROOT/Library/LaunchDaemons/"
cp packaging/com.helloworldpc.patch-engine.agent.plist "$ROOT/Library/LaunchAgents/"

OUT="patch-engine-$VERSION.pkg"
pkgbuild \
  --root "$ROOT" \
  --scripts packaging/scripts \
  --identifier com.helloworldpc.patch-engine \
  --version "$VERSION" \
  "$OUT"

if [ -n "${PATCH_ENGINE_INSTALLER_IDENTITY:-}" ]; then
  productsign --sign "$PATCH_ENGINE_INSTALLER_IDENTITY" "$OUT" "$OUT.signed"
  mv "$OUT.signed" "$OUT"
fi

if [ -n "${PATCH_ENGINE_NOTARY_PROFILE:-}" ]; then
  xcrun notarytool submit "$OUT" --keychain-profile "$PATCH_ENGINE_NOTARY_PROFILE" --wait
  xcrun stapler staple "$OUT"
fi

echo "built $OUT"
