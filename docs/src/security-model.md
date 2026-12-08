# Security model

> patch-engine is at 0.0.1. This page separates what the code does today from
> the design it is heading to.

## Privilege boundary

The design splits the work in two:

- **`patch-engine`** runs unprivileged. It reads the catalog, compares
  versions, decides what to update and talks to the user.
- **`patch-engine-helper`** is a small root LaunchDaemon
  (`com.helloworldpc.patch-engine.helper`). Its only job is to verify an app's
  signature against the Team ID in the catalog and install it.

Keeping the root side tiny keeps the code that can harm the machine small and
easy to review.

## What runs as root today

- `patch-engine` never needs root. `check` reads the catalog, local app
  `Info.plist` files and the version-source URLs in the catalog. It writes
  nothing. A signed manifest is verified before any entry is used.
- `install --user-mode` downloads to `~/Library/Caches/patch-engine/downloads`,
  verifies the SHA-256 when the catalog pins one, checks the app or installer
  signature and Team ID with `codesign`, `pkgutil` and `spctl`, and writes only
  to `~/Applications`. `pkg` apps are verified and reported, not installed.
  User mode fails closed when `HOME` is unset; it never falls back to
  `/Applications` or `/tmp`.
- `patch-engine-helper` runs as root only if you install the pkg, which
  registers it as a LaunchDaemon. Right now it prints
  `patch-engine-helper: not implemented` and exits with code 1. It accepts no
  requests and installs nothing.

## Catalog signing

The catalog is compiled to JSON and signed with Ed25519. A release build embeds
the public key with `PATCH_ENGINE_CATALOG_PUBKEY`; an unsigned or tampered
manifest is refused. The private key never goes in the repo. A directory of
TOML files is accepted only in debug builds; release builds require a signed
manifest and an embedded public key.

## Not yet implemented

- **Engine to helper requests.** The channel between them and the request
  format are not defined.
- **Helper-side app signature checks.** The user-mode installer checks the
  signature and Team ID before copying an app, and verifies the installer
  signature for `pkg` files. The helper will re-check the Team ID itself before
  every root install rather than trust the engine. Catalog signatures are
  already checked.
- **No-root mode.** `dmg` and `zip` apps install into `~/Applications` without
  the helper. `pkg` apps are reported and wait for the helper; phase 3
  re-downloads them into the helper's root-owned staging path and re-verifies
  them there. Root installs into `/Applications` are phase 3.

## Signing and notarization

Nothing in the repo signs or notarizes today. The release binaries and the pkg
from `packaging/build-pkg.sh` have no Developer ID signature.

**Your own Macs.** An ad hoc signature is enough:

```sh
codesign --force --sign - /usr/local/bin/patch-engine /usr/local/libexec/patch-engine-helper
```

If macOS blocks a binary you downloaded in a browser, remove the quarantine
flag with `xattr -d com.apple.quarantine <file>`.

**Managed fleets.** Use Developer ID and notarize, so Gatekeeper and MDM trust
the package:

```sh
codesign --force --options runtime --timestamp \
  --sign "Developer ID Application: <Your Org> (<TEAMID>)" \
  patch-engine patch-engine-helper
# build the pkg with the signed binaries, then:
productsign --sign "Developer ID Installer: <Your Org> (<TEAMID>)" \
  patch-engine-0.0.1.pkg patch-engine-0.0.1-signed.pkg
xcrun notarytool submit patch-engine-0.0.1-signed.pkg \
  --keychain-profile <profile> --wait
xcrun stapler staple patch-engine-0.0.1-signed.pkg
```

Planned: sign and notarize in the release workflow.

## Reporting a vulnerability

Do not open a public issue. Follow the
[security policy](https://github.com/HelloWorld-PC/patch-engine/blob/main/SECURITY.md).
