---
title: Install
description: "Install patch-engine from crates.io, from a signed release, or from source; install the helper and verify the catalog."
---

## From crates.io

```sh
cargo install patch-engine          # the CLI and agent
cargo install patch-engine-helper   # the root helper
```

Needs Rust 1.88 or newer. The helper is installed separately because it is the only component designed to run as root.

:::note[Catalogs need a key]
A plain `cargo install` has no embedded catalog key. Pass the published release key at runtime:

```sh
curl -LO https://github.com/HelloWorld-PC/patch-engine/releases/latest/download/catalog.pub
patch-engine check --catalog <catalog-url> --catalog-key catalog.pub
```

Or embed it at install time:

```sh
PATCH_ENGINE_CATALOG_PUBKEY="$(cat catalog.pub)" cargo install patch-engine --locked
```

A GitHub release binary already embeds the release key and does not need the flag.
:::

## Release binaries

Every tagged release on [GitHub](https://github.com/HelloWorld-PC/patch-engine/releases) ships a macOS universal archive with both binaries:

```sh
TAG=v0.2.2
curl -LO "https://github.com/HelloWorld-PC/patch-engine/releases/download/${TAG}/patch-engine-${TAG}-macos-universal.tar.gz"
curl -LO "https://github.com/HelloWorld-PC/patch-engine/releases/download/${TAG}/patch-engine-${TAG}-macos-universal.tar.gz.sha256"
shasum -a 256 -c "patch-engine-${TAG}-macos-universal.tar.gz.sha256"
tar xzf "patch-engine-${TAG}-macos-universal.tar.gz"
./patch-engine --help
```

The archive contains `patch-engine` and `patch-engine-helper`. Releases also carry a cosign `.sigstore` bundle, `.intoto.jsonl` provenance and `sbom.cdx.json`. [Verify a release](/patch-engine/getting-started/verify/) covers those.

:::note[Signed and notarized]
Release binaries are signed with the HelloWorld PC Developer ID (`PU4229499S`) and the pkg is notarized and stapled by the release workflow. Verify the checksum and signatures in [Verify a release](/patch-engine/getting-started/verify/). If macOS quarantines a locally built binary, remove the attribute:

```sh
xattr -d com.apple.quarantine patch-engine
```
:::

## From source

```sh
git clone https://github.com/HelloWorld-PC/patch-engine
cd patch-engine
cargo build --release -p patch-engine -p patch-engine-helper
```

The binaries end up in `target/release/`.

For a release-style build, embed the catalog public key:

```sh
PATCH_ENGINE_CATALOG_PUBKEY="$(cat catalog/catalog.pub)" \
  cargo build --release -p patch-engine -p patch-engine-helper
```

`scripts/release-build.sh` refuses to build with the committed *development* key, so use it for a real release. See [Catalog signing](/patch-engine/guides/signing/).

## Install the helper

The helper is a LaunchDaemon. The pkg installs and bootstraps it:

```sh
packaging/build-pkg.sh 0.2.2
sudo installer -pkg patch-engine-0.2.2.pkg -target /
launchctl print system/com.helloworldpc.patch-engine.helper
```

To run it by hand for development:

```sh
sudo /usr/local/libexec/patch-engine-helper
```

:::note[Helper validated]
The helper's real `sudo` end-to-end validation (`#16`) passed on 2026-12-10: `pkg` and `pkg_in_dmg` installs, non-engine and tampered-artifact refusals, and staging permissions. See [Security model](/patch-engine/concepts/security-model/#helper-validation).
:::

## Proxies and certificates

The engine uses the macOS trust store through native root certificates. If your fleet uses a TLS-inspecting proxy, install its root CA in the System keychain so `check` can reach vendor version endpoints.

## Verify the install

```sh
patch-engine --version
patch-engine catalog verify catalog/catalog.json --key catalog/catalog.pub
```

A debug build takes `--catalog-key` for the committed key. A release build embeds it and does not need the flag.

## Next

- [Quickstart](/patch-engine/getting-started/quickstart/) to plan and install your first app.
- [No-root mode](/patch-engine/guides/no-root/) if you do not want the helper.
- [Troubleshooting](/patch-engine/troubleshooting/) if the helper or signature complains.
