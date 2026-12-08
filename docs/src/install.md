# Install

> patch-engine is at 0.0.1. Catalog loading, Ed25519 signing and
> `patch-engine check` work so far.

## From crates.io

```sh
cargo install patch-engine          # the CLI
cargo install patch-engine-helper   # the root helper (a stub for now)
```

## Release binaries

Each tagged release on
[GitHub](https://github.com/HelloWorld-PC/patch-engine/releases) has a
`patch-engine-<tag>-macos-universal.tar.gz` with universal (Apple Silicon and
Intel) `patch-engine` and `patch-engine-helper` binaries. They are not signed
with a Developer ID or notarized yet, see [Security model](security-model.md).

## From source

```sh
git clone https://github.com/HelloWorld-PC/patch-engine
cd patch-engine
cargo build --release -p patch-engine -p patch-engine-helper
```

The binaries end up in `target/release/`.
