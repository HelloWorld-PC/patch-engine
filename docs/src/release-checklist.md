# v0.1 release checklist

Use this before tagging `v0.1`.

## Code and docs

- [ ] Phases 5, 6 and 7 merged into `main`.
- [ ] `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` and `mdbook build docs` pass.
- [ ] `CHANGELOG.md` has the V0.1 section, not just Unreleased.
- [ ] `README.md` and `docs/src/intro.md` match the shipped features.
- [ ] `catalog/catalog.json` is rebuilt, signed and verified; CI drift check passes.

## Trust root and packaging

- [ ] Release build uses the protected `PATCH_ENGINE_CATALOG_PUBKEY`, not `catalog/catalog.pub`.
- [ ] `scripts/release-build.sh` refuses the dev key.
- [ ] Engine and helper are signed with Developer ID Application.
- [ ] Pkg is signed with Developer ID Installer, notarized and stapled.
- [ ] The pkg installs on a clean Mac, both launchd jobs load, and `status --json` works.

## Validation

- [ ] #16 real `sudo` helper install passes for `pkg` and `pkg_in_dmg`.
- [ ] A wrong Team ID, a tampered catalog and a missing app all fail with a clear log.
- [ ] Deferral, deadline, Cmd+Q and countdown behave with shortened timers.
- [ ] Quiet hours and Focus/presenting suppress prompts.
- [ ] Jamf pilot on Apple silicon and Intel; 48-hour unattended run with no unexplained failures.
- [ ] Extension Attributes show correct values after inventory.

## Release

- [ ] Tag `v0.1` on the release commit.
- [ ] Publish the notarized pkg, universal binaries, checksums and release notes.
- [ ] Announce the development key and the production key rotation process.
