# Install

> patch-engine is at 0.0.1, targeting v0.1. `check`, `plan`, `run`, `status`,
> signed catalogs and the Jamf pkg work. Python/Node special handling, the
> signed release and the two-Mac pilot are the remaining v0.1 work. See
> [No-root mode](no-root.md) if you do not want the helper.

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

## Proxies and certificates

The engine uses the macOS trust store through native root certificates. If your
fleet uses a TLS-inspecting proxy, install its root CA in the System keychain so
`check` can reach the vendor version endpoints.

## From source

```sh
git clone https://github.com/HelloWorld-PC/patch-engine
cd patch-engine
cargo build --release -p patch-engine -p patch-engine-helper
```

The binaries end up in `target/release/`.
