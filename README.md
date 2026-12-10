# patch-engine

[![CI](https://github.com/HelloWorld-PC/patch-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/HelloWorld-PC/patch-engine/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/HelloWorld-PC/patch-engine/badge)](https://scorecard.dev/viewer/?uri=github.com/HelloWorld-PC/patch-engine)
[![Docs](https://img.shields.io/badge/docs-helloworld--pc.github.io%2Fpatch--engine-0ea5e9)](https://helloworld-pc.github.io/patch-engine/)
[![crates.io](https://img.shields.io/crates/v/patch-engine.svg)](https://crates.io/crates/patch-engine)
[![Licence: MIT OR Apache-2.0](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue.svg)](#licence)

patch-engine is an open source engine that keeps Mac apps up to date. You
describe each app in a small TOML catalog entry (bundle ID, Apple Team ID,
download URL) and deploy the engine with Jamf. It is built to check versions,
prompt users with [swiftDialog](https://github.com/swiftDialog/swiftDialog) and
install updates with as little root as possible. It is written in Rust with an OS agnostic core,
so Windows and Linux can follow the Mac version through their own adapters.

> **Status: 0.1.8.** The reference catalog is signed and checked: Slack, Chrome,
> Brave, Claude, Cursor, Grok Bot, Google Drive, Gemini, Firefox, Edge, Arc,
> Python 3.14/3.15, Node LTS and Java 25 (Temurin). `check`, `plan`, `run` with
> swiftDialog deferrals, `status --json`, user-mode and helper installs, the
> managed profile, the Jamf pkg/launchd packaging, the `doctor` command, JSON
> output, `--app` scoping, file logging and a bounded run history all work. The
> signed/notarized pkg pipeline is in place and the two-Mac pilot remains. Safari
> is intentionally excluded; it updates with macOS.

## Quick start

From crates.io (needs Rust 1.88 or newer):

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
cargo run -p patch-engine -- check --catalog catalog
# APP            INSTALLED       LATEST         STATUS
# Google Chrome  158.0.8127.108  159.0.8154.59  update
# Slack          4.53.292        4.53.304       update

cargo run -p patch-engine -- install chrome --user-mode --dry-run
```

Catalog signing:

```sh
cargo run -p patch-engine -- catalog keygen --out keys
cargo run -p patch-engine -- catalog build catalog --out catalog.json --key keys/catalog.key
cargo run -p patch-engine -- catalog verify catalog.json --key keys/catalog.pub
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

The engine reads a signed catalog manifest and decides what needs updating.
The small root helper listens on a Unix socket, accepts only the signed engine,
copies the artifact into a root-owned staging path and re-verifies it before
installing. `plan` and `run` add swiftDialog prompts, deferrals, deadlines,
quiet hours and blocking-process handling; `status --json` feeds the Jamf EAs.
See
[Security model](https://helloworld-pc.github.io/patch-engine/concepts/security-model/)
for what runs as root.

| Path | What |
| --- | --- |
| `crates/core` | `patch-engine-core`: catalog, signed manifest, version sources, check, download and SHA-256, version compare, policy/state, extension traits |
| `crates/protocol` | `patch-engine-protocol`: report and helper formats |
| `crates/adapter-macos` | `patch-engine-macos`: installed version lookup, signature checks, installers, swiftDialog, console/process helpers |
| `crates/helper` | `patch-engine-helper`: root helper with peer/signature auth, staging and root installs |
| `crates/cli` | `patch-engine`: the binary admins run, `status`, profile and run orchestration |
| `catalog/` | one TOML file per app |
| `packaging/` | pkg/launchd plists, postinstall and Jamf EA scripts |
| `docs/` | Astro Starlight documentation site |

Commercial extensions build on the core traits; the open build works on its own.

## Docs

Full docs: <https://helloworld-pc.github.io/patch-engine/>

- [Quickstart](https://helloworld-pc.github.io/patch-engine/getting-started/quickstart/)
- [Install](https://helloworld-pc.github.io/patch-engine/getting-started/install/)
- [CLI](https://helloworld-pc.github.io/patch-engine/reference/cli/)
- [Catalog format](https://helloworld-pc.github.io/patch-engine/reference/catalog-format/)
- [No-root mode](https://helloworld-pc.github.io/patch-engine/guides/no-root/)
- [Jamf deployment](https://helloworld-pc.github.io/patch-engine/guides/jamf/)
- [Troubleshooting](https://helloworld-pc.github.io/patch-engine/troubleshooting/)
- [Security model](https://helloworld-pc.github.io/patch-engine/concepts/security-model/)
- [Architecture](https://helloworld-pc.github.io/patch-engine/reference/architecture/)

Build them locally with `cd docs && npm ci && npm run build` (Node 22, output in `docs/dist`).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems privately as
described in [SECURITY.md](SECURITY.md).

## Licence

Dual licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
