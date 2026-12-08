# patch-engine

Keep Mac apps up to date, deployed from Jamf, with a [swiftDialog](https://github.com/swiftDialog/swiftDialog) prompt for users. Written in Rust, Mac first, with Windows and Linux to follow.

> Status: early scaffold (0.0.1). Nothing works yet.

## Layout

| Path | What |
| --- | --- |
| `crates/core` | `patch-engine-core`: catalog, version compare, deferral logic, extension traits |
| `crates/protocol` | `patch-engine-protocol`: report format |
| `crates/adapter-macos` | `patch-engine-macos`: signature checks, installs, swiftDialog |
| `crates/helper` | `patch-engine-helper`: small root helper (LaunchDaemon) |
| `crates/cli` | `patch-engine`: the binary admins run |
| `catalog/` | one TOML file per app |
| `packaging/` | pkg build script and LaunchDaemon template |
| `docs/` | mdBook, published at <https://helloworld-pc.github.io/patch-engine/> |

## Try it

```sh
cargo run -- list
```

## Docs

```sh
mdbook build docs   # output in docs/book
```

## Licence

Dual licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
