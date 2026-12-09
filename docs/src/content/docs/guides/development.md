---
title: Local development
description: "Build, test, lint, fuzz and preview the docs for patch-engine."
---

## Layout

| Path | What |
| --- | --- |
| `crates/core` | Catalog, manifest, versions, policy, state, traits |
| `crates/protocol` | Report and status types |
| `crates/adapter-macos` | macOS install, signature, dialog and process helpers |
| `crates/helper` | Root helper |
| `crates/cli` | `patch-engine` binary |
| `catalog/` | TOML entries and the signed manifest |
| `packaging/` | pkg build, launchd plists, Extension Attribute scripts |
| `scripts/` | Release build, catalog refresh and re-sign |
| `fuzz/` | cargo-fuzz targets |
| `docs/` | This site (Astro Starlight) |

## Build and test

```sh
cargo build --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The CI matrix runs the same on Ubuntu and macOS, plus a universal macOS build and a docs build.

## Run against the development catalog

```sh
cargo run -p patch-engine -- check \
  --catalog catalog/catalog.json \
  --catalog-key catalog/catalog.pub
```

Or, for a debug build only, point at the TOML directory:

```sh
cargo run -p patch-engine -- check --catalog catalog
```

## Test overrides

Debug builds honour:

| Variable | Effect |
| --- | --- |
| `PATCH_ENGINE_NOW_UNIX` | Set the local clock to this Unix timestamp |
| `PATCH_ENGINE_COUNTDOWN_SECONDS` | Shorten the countdown |
| `PATCH_ENGINE_DIALOG` | Use a test swiftDialog binary |

They are compiled out of release builds. See [Environment variables](/patch-engine/reference/environment/).

## Fuzzing

The repo has cargo-fuzz targets for the manifest and catalog parsers:

```sh
cargo install cargo-fuzz
cargo +nightly fuzz run manifest -- -max_total_time=120
cargo +nightly fuzz run catalog -- -max_total_time=120
```

A scheduled workflow runs both for two minutes each week and uploads any crashing input.

## Docs

The site is an Astro Starlight project in `docs/`:

```sh
cd docs
npm install
npm run dev      # local preview
npm run build    # static site in docs/dist
```

Node 22 or newer is required. Content lives in `docs/src/content/docs/`; the sidebar is in `docs/astro.config.mjs`.

## Releasing

The release path is:

1. Bump the workspace version and update `CHANGELOG.md`.
2. Rebuild and re-sign the catalog.
3. Merge the release PR.
4. Tag `vX.Y.Z` and push the tag.
5. The release workflow publishes the crates, builds the universal archive, signs it with cosign, attaches provenance and the SBOM, and creates the GitHub release.
6. Move the floating `vX.Y` tag if the release is on that line.

[Verify a release](/patch-engine/getting-started/verify/) has the consumer-side commands.

## Next

- [Architecture](/patch-engine/reference/architecture/) for the module details.
- [Catalog format](/patch-engine/reference/catalog-format/) to add an app.
- [Contributing](https://github.com/HelloWorld-PC/patch-engine/blob/main/CONTRIBUTING.md) for the process.
