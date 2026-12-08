# patch-engine

[![CI](https://github.com/HelloWorld-PC/patch-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/HelloWorld-PC/patch-engine/actions/workflows/ci.yml)
[![Docs](https://github.com/HelloWorld-PC/patch-engine/actions/workflows/docs.yml/badge.svg)](https://helloworld-pc.github.io/patch-engine/)
[![crates.io](https://img.shields.io/crates/v/patch-engine.svg)](https://crates.io/crates/patch-engine)
[![Licence: MIT OR Apache-2.0](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue.svg)](#licence)

patch-engine is an open source engine that keeps Mac apps up to date. You
describe each app in a small TOML catalog entry (bundle ID, Apple Team ID,
download URL) and deploy the engine with Jamf. It is built to check versions,
prompt users with [swiftDialog](https://github.com/swiftDialog/swiftDialog) and
install updates with as little root as possible. It is written in Rust with an OS agnostic core,
so Windows and Linux can follow the Mac version through their own adapters.

> **Status: early (0.0.1).** The workspace, catalog loading, version compare,
> deferral counting and the report format exist. The CLI can list the catalog.
> Checking, prompting and installing are **not yet implemented**.

## Quick start

From crates.io (needs Rust 1.85 or newer):

```sh
cargo install patch-engine
patch-engine --help
```

Or download the macOS universal binaries (Apple Silicon and Intel) from
[GitHub Releases](https://github.com/HelloWorld-PC/patch-engine/releases). Each
release has a `patch-engine-<tag>-macos-universal.tar.gz` holding
`patch-engine` and `patch-engine-helper`.

From source:

```sh
git clone https://github.com/HelloWorld-PC/patch-engine
cd patch-engine
cargo run -p patch-engine -- list
# Slack	com.tinyspeck.slackmacgap	BQR82RBBHL
```

## How it works

```mermaid
flowchart LR
    Jamf[Jamf policy] --> Engine["patch-engine (runs as user)"]
    Catalog[catalog/*.toml] --> Engine
    Engine -->|prompt| Dialog[swiftDialog]
    Engine -->|install request| Helper["patch-engine-helper (root LaunchDaemon)"]
    Helper -->|verify Team ID, install| App["/Applications"]
```

The engine reads the catalog and decides what needs updating. Only the small
helper runs as root, and it is meant to re-verify the app signature before
installing. Today only the catalog side works; the prompt, the helper and the
install path are stubs. See [Security model](https://helloworld-pc.github.io/patch-engine/security-model.html)
for what runs as root.

| Path | What |
| --- | --- |
| `crates/core` | `patch-engine-core`: catalog, version compare, deferral logic, extension traits |
| `crates/protocol` | `patch-engine-protocol`: report format |
| `crates/adapter-macos` | `patch-engine-macos`: signature checks, installs, swiftDialog (stubs) |
| `crates/helper` | `patch-engine-helper`: small root helper (stub) |
| `crates/cli` | `patch-engine`: the binary admins run |
| `catalog/` | one TOML file per app |
| `packaging/` | pkg build script and LaunchDaemon plist |
| `docs/` | mdBook sources |

Commercial extensions build on the core traits; the open build works on its own.

## Docs

Full docs: <https://helloworld-pc.github.io/patch-engine/>

- [Install](https://helloworld-pc.github.io/patch-engine/install.html)
- [CLI usage](https://helloworld-pc.github.io/patch-engine/cli-usage.html)
- [Catalog format](https://helloworld-pc.github.io/patch-engine/catalog-format.html)
- [Deploying with Jamf](https://helloworld-pc.github.io/patch-engine/deploying-with-jamf.html)
- [Security model](https://helloworld-pc.github.io/patch-engine/security-model.html)
- [Architecture](https://helloworld-pc.github.io/patch-engine/architecture.html)

Build them locally with `mdbook build docs` (output in `docs/book`).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems privately as
described in [SECURITY.md](SECURITY.md).

## Licence

Dual licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
