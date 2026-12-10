#!/bin/sh
# Read-only inventory of installed app bundles.
#
# Usage: scripts/inventory-apps.sh [directory ...]
# Defaults to /Applications and ~/Applications.
#
# Output is a TSV with bundle id, version, Team ID and path. It is safe to run:
# it only reads Info.plist and code signatures.
set -eu

if [ "$#" -eq 0 ]; then
  set -- /Applications "$HOME/Applications"
fi

printf 'bundle_id\tversion\tteam_id\tpath\n'

for dir in "$@"; do
  [ -d "$dir" ] || continue
  for app in "$dir"/*.app; do
    [ -d "$app" ] || continue
    info="$app/Contents/Info.plist"
    [ -f "$info" ] || continue

    bundle=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$info" 2>/dev/null || true)
    version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$info" 2>/dev/null || true)
    if [ -z "$version" ]; then
      version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$info" 2>/dev/null || true)
    fi
    team=$(codesign -dv --verbose=4 "$app" 2>&1 | awk -F= '/^TeamIdentifier=/{print $2; exit}')

    [ -n "$bundle" ] || bundle="-"
    [ -n "$version" ] || version="-"
    [ -n "$team" ] || team="-"
    printf '%s\t%s\t%s\t%s\n' "$bundle" "$version" "$team" "$app"
  done
done
