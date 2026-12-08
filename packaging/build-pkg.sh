#!/bin/sh
# Stub: build an installer pkg for Jamf. Not signed here, see the docs.
# Usage: packaging/build-pkg.sh <version>
set -eu

VERSION="${1:?usage: build-pkg.sh <version>}"
ROOT="$(mktemp -d)"

mkdir -p "$ROOT/usr/local/bin" "$ROOT/usr/local/libexec" "$ROOT/Library/LaunchDaemons"
cp target/release/patch-engine "$ROOT/usr/local/bin/"
cp target/release/patch-engine-helper "$ROOT/usr/local/libexec/"
cp packaging/com.helloworldpc.patch-engine.helper.plist "$ROOT/Library/LaunchDaemons/"

pkgbuild \
  --root "$ROOT" \
  --identifier com.helloworldpc.patch-engine \
  --version "$VERSION" \
  "patch-engine-$VERSION.pkg"
# TODO: sign with productsign (Developer ID Installer) and notarize.
