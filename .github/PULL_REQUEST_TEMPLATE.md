## Before you open this

- [ ] This is one phase from `POC-SPEC.md` §8, on its own branch, or a change small enough not to need one: Fixes #
- [ ] I read [CONTRIBUTING.md](https://github.com/HelloWorld-PC/patch-engine/blob/main/CONTRIBUTING.md) and the ground rules in `POC-SPEC.md` §1.
- [ ] No secrets, private keys or AI co-author trailers are in this branch.

## What this changes

<!-- One or two sentences: what changes for someone using patch-engine, and why. -->

## Phase / type of change

- [ ] Phase 1: catalog schema, loader, Ed25519 sign/verify, `check`, universal CI
- [ ] Phase 2: download, SHA-256, Team ID verification, installers
- [ ] Phase 3: root helper and engine-to-helper client
- [ ] Phase 4: PoC catalog entries and signed manifest
- [ ] Phase 5: swiftDialog driver, deferrals, quiet hours, `run`
- [ ] Phase 6: pkg, LaunchDaemon/LaunchAgent, profile keys, EAs, signing
- [ ] Phase 7: pilot fixes, Python/Node handling, deadline tests
- [ ] Phase 8: docs, no-root polish, v0.1
- [ ] Other bug fix, documentation, packaging, build or CI

## Ground rules

- [ ] Core stays OS-agnostic; macOS-specific code lives in `adapter-macos` behind traits defined in core.
- [ ] `CatalogSource`, `PolicyRule`, `Reporter` and `LicenceCheck` stay small and stable; defaults still work on their own.
- [ ] Licence is still MIT OR Apache-2.0.
- [ ] The change is as small as the phase allows, with no speculative abstractions.

## Security checklist

<!-- Tick what applies; say why if something does not. -->

- [ ] An unsigned or tampered catalog is refused and logged.
- [ ] A wrong Team ID or a signature that cannot be verified is refused and logged.
- [ ] The engine still runs as the logged-in user; only the helper runs as root.
- [ ] The helper still accepts only the signed engine, from the fixed root-owned staging path.
- [ ] Prompts and user decisions stay behind the adapter, so swiftDialog can be replaced later.
- [ ] State and log paths are unchanged, or the change is documented in `docs/src/cli-usage.md`.

## Docs

- [ ] User-visible changes are in `CHANGELOG.md` under Unreleased.
- [ ] Docs and README are updated when behaviour or CLI output changed.
- [ ] `mdbook build docs` passes.
- [ ] Exit codes, state path and log path are documented if they changed.

## How it was tested

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo test --workspace --locked`
- [ ] `mdbook build docs`
- [ ] Universal build (arm64 + x86_64, `lipo`) if build or packaging changed
- [ ] Run against a real Mac/app (say which below)

<!-- What you ran by hand, and what it printed. -->
