#!/bin/sh
# Build, sign and package HammerMenu.
#
# Usage:
#   packaging/build-menu-pkg.sh [version]
#
# Optional:
#   CODESIGN_IDENTITY   "Developer ID Application: ..."
#   INSTALLER_IDENTITY  "Developer ID Installer: ..."
#   NOTARY_PROFILE      notarytool keychain profile name
#
# Without identities the app is ad-hoc signed and the pkg is unsigned, which is
# fine for local testing but not for distribution.
set -eu

VERSION="${1:-0.1.0}"
ROOT=$(cd "$(dirname "$0")/.." && pwd)
PACKAGE="$ROOT/apps/HammerMenu"
BUILD="$ROOT/build"
APP="$BUILD/HammerMenu.app"
PKG="$BUILD/HammerMenu-$VERSION.pkg"

cd "$PACKAGE"
swift build -c release

rm -rf "$APP" "$PKG"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$BUILD"

cp "$PACKAGE/.build/release/HammerMenu" "$APP/Contents/MacOS/HammerMenu"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleExecutable</key><string>HammerMenu</string>
    <key>CFBundleIdentifier</key><string>com.helloworldpc.hammer-menu</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleName</key><string>HammerMenu</string>
    <key>CFBundleDisplayName</key><string>Hammer</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>LSMinimumSystemVersion</key><string>13.0</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

if [ -n "${CODESIGN_IDENTITY:-}" ]; then
    codesign --force --options runtime --timestamp \
        --sign "$CODESIGN_IDENTITY" "$APP"
    codesign --verify --strict --verbose=2 "$APP"
else
    codesign --force --sign - "$APP"
fi

pkgbuild \
    --component "$APP" \
    --install-location /Applications \
    --identifier com.helloworldpc.hammer-menu \
    --version "$VERSION" \
    "$PKG"

if [ -n "${INSTALLER_IDENTITY:-}" ]; then
    SIGNED="$BUILD/HammerMenu-$VERSION-signed.pkg"
    productsign --sign "$INSTALLER_IDENTITY" "$PKG" "$SIGNED"
    mv "$SIGNED" "$PKG"
fi

if [ -n "${NOTARY_PROFILE:-}" ] && [ -n "${INSTALLER_IDENTITY:-}" ]; then
    xcrun notarytool submit "$PKG" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$PKG"
fi

echo "Built $APP"
echo "Built $PKG"
