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
- `install` without `--user-mode` downloads and verifies as the user, then asks
  the helper to install. The helper repeats the signature and Team ID checks
  in its own root-owned staging path before running the installer.
- `patch-engine-helper` listens on `/var/run/patch-engine/helper.sock`. It
  checks `getpeereid` and `LOCAL_PEERPID`, refuses root peers, resolves the
  caller with `proc_pidpath`, and requires the engine's code-signing identifier
  and (in release builds) Team ID. It copies the artifact into a root-owned
  staging directory with `O_NOFOLLOW`, re-verifies it, installs it with the
  root installers, cleans up, and logs every request to
  `/var/log/patch-engine-helper.log`.

## Catalog signing

The catalog is compiled to JSON and signed with Ed25519. The repo commits the
signed `catalog/catalog.json` and the public `catalog/catalog.pub`; the dev
private key stays outside the repo at
`~/.config/patch-engine/catalog/catalog.key`. A release build embeds the public
key with `PATCH_ENGINE_CATALOG_PUBKEY`; an unsigned or tampered manifest is
refused. A directory of TOML files is accepted only in debug builds; release
builds require a signed manifest and an embedded public key.

The committed key and manifest are the development trust root and are marked in
`.github/CODEOWNERS`. CI verifies the committed catalog for drift; it cannot
detect rotation of the committed key. Production releases must embed the
release public key from a protected secret or build-time value, never read
`catalog/catalog.pub` as the trust root.

`PATCH_ENGINE_CATALOG_PUBKEY` accepts one or more hex public keys separated by
commas or newlines. A manifest is accepted if any trusted key verifies it.
`scripts/release-build.sh` refuses to build when the value includes the
committed dev key.

### Release key storage

- Generate the release key pair once on an offline or access-controlled Mac
  with `patch-engine catalog keygen`.
- Store the private key in the organisation's secret manager, not in the repo.
  Only release managers should be able to read it.
- Put the public key in the protected release workflow secret or environment,
  not in a PR-controlled file.
- The repo commits only the development public key and catalog.

### Rotation

Rotation uses an overlap release so existing clients are not stranded:

1. Generate key B and store it.
2. Publish release N+1 with `PATCH_ENGINE_CATALOG_PUBKEY=A,B`.
3. Sign the catalog with B and publish it. Clients on N+1 accept it; clients on
   N cannot until they receive N+1.
4. Publish release N+2 with `PATCH_ENGINE_CATALOG_PUBKEY=B`.
5. Retire key A after the fleet is on N+1 or later.

The multi-key path is covered by the `release-catalog` CI job: a catalog signed
with either throwaway key passes, and a catalog signed with an untrusted or dev
key is refused.

## Not yet implemented

- **Helper packaging and launch.** The helper runs correctly when started by
  hand with `sudo`; the pkg, LaunchDaemon and LaunchAgent wiring are phase 6.
- **UI, `run`, deferrals and `status --json`.** Later phases.
- **Developer ID signing and notarization in CI.** Planned for deployment.

## No-root mode

`dmg` and `zip` apps install into `~/Applications` without the helper. `pkg`
apps and root installs into `/Applications` use the helper, which re-downloads
nothing: the engine hands it the already downloaded artifact, the helper copies
it into its root-owned staging path and re-verifies it there.

## Signing and notarization

Nothing in the repo signs or notarizes today. The release binaries and the pkg
from `packaging/build-pkg.sh` have no Developer ID signature.

**Your own Macs.** An ad hoc signature is enough. The engine must carry the
identifier the helper expects:

```sh
codesign --force --sign - --identifier com.helloworldpc.patch-engine \
  /usr/local/bin/patch-engine
codesign --force --sign - --identifier com.helloworldpc.patch-engine.helper \
  /usr/local/libexec/patch-engine-helper
```

A debug helper accepts an ad-hoc engine with that identifier. A release helper
must be built with `PATCH_ENGINE_TEAM_ID` and requires the matching Team ID.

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
