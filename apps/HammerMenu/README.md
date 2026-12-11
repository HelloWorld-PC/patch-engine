# HammerMenu

A small macOS menu bar app for the end user. It reads `patch-engine status
--json` and offers the actions a person needs without opening a terminal.

## Requirements

- macOS 13 or newer
- Swift 5.9+
- `patch-engine` installed (default `/usr/local/bin/patch-engine`)

## Build

```sh
cd apps/HammerMenu
swift build -c release
.build/release/HammerMenu
```

To build the signed `.app` and pkg:

```sh
CODESIGN_IDENTITY='Developer ID Application: HelloWorld P.C. (PU4229499S)' \
INSTALLER_IDENTITY='Developer ID Installer: HelloWorld P.C. (PU4229499S)' \
NOTARY_PROFILE=patch-engine-notary \
../../packaging/build-menu-pkg.sh 0.2.2
```

The script writes `build/HammerMenu-<version>.pkg`. The release workflow builds
and notarizes it when `PATCH_ENGINE_PKG_SIGNING=true`.

The app registers itself as a login item when it runs from an `.app` bundle.

## Configuration

The app reads `~/Library/Application Support/hammer-control/report.env`:

```sh
PATCH_ENGINE_BIN=/usr/local/bin/patch-engine
HAMMER_URL=https://hammer.example.com
```

`HAMMER_URL` is only used for the **Hammer Control** button. The app makes no
network requests of its own.

## Actions

- **Refresh** re-reads the local status.
- **Run update** runs `patch-engine run` and refreshes afterwards.
- **Hammer Control** opens the configured control plane.
- **Logs** opens `~/Library/Logs/hammer-control`.

Pending updates show the installed and latest version plus remaining
deferrals. The footer shows the engine version.
