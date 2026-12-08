# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Full catalog schema and loader: per-arch download URLs, installer types, expected Team ID, optional SHA-256, blocking processes, minimum macOS, and four version sources.
- Ed25519-signed catalog manifests with `catalog keygen`, `catalog build` and `catalog verify`. Release builds embed the public key and refuse unsigned or tampered manifests.
- `check` command: installed vs latest version, per-app status, and a working Slack entry.
- macOS installed version lookup from `Contents/Info.plist`.
- Universal macOS build and `mdbook build docs` in CI.
- Catalog, signing and CLI documentation.

### Changed

- Replaced the `list` command with `check` and expanded the catalog format.

## [0.0.1] - 2026-12-08

### Added

- Initial workspace scaffold: core, protocol, macOS adapter, helper and CLI stubs.
- Example catalog entry, packaging stubs and mdBook docs.

[Unreleased]: https://github.com/HelloWorld-PC/patch-engine/compare/v0.0.1...HEAD
[0.0.1]: https://github.com/HelloWorld-PC/patch-engine/releases/tag/v0.0.1
