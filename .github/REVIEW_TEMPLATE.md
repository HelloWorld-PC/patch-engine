# Review comment template

GitHub does not auto-fill review comments. Copy the summary below into the
review, or save it as a [saved reply](https://docs.github.com/en/get-started/writing-on-github/working-with-saved-replies).
For inline comments, start with one of the labels.

## Review summary

**Verdict:** approve / request changes / comment

**Phase:** ...

**Checked**

- [ ] Scope matches `POC-SPEC.md` §8 and this PR's phase.
- [ ] Core stays OS-agnostic; macOS code is in `adapter-macos` behind a core trait.
- [ ] No secrets, private keys or AI co-author trailers.
- [ ] Security boundary unchanged: engine as user, helper as root, signed catalog, Team ID.
- [ ] Failure paths tested: wrong Team ID, tampered catalog, missing app, network error.
- [ ] `cargo fmt --check`, clippy `-D warnings`, `cargo test`, `mdbook build docs`.
- [ ] `CHANGELOG.md` and docs updated.
- [ ] No speculative abstractions or crate restructuring.

**Blocking**

- ...

**Non-blocking**

- ...

**Tested**

- ...

## Inline labels

- `blocking:` must be fixed before merge.
- `security:` privilege, signature, secret or trust-boundary issue.
- `question:` I need to understand this before deciding.
- `suggestion:` I would prefer this, but it does not block.
- `nit:` style or wording only.
- `praise:` something worth keeping.

## Copy-paste forms

> blocking: ...

> security: ...

> question: ...

> suggestion: ...

> nit: ...

> praise: ...

## Phase-specific checks

**Catalog**

- [ ] Team ID comes from `codesign -dv --verbose=4`.
- [ ] Download URL is stable and per arch.
- [ ] Version source works against the live endpoint.
- [ ] `blocking_processes` and `min_os` are sane.

**Install**

- [ ] SHA-256 and Team ID are re-checked before install.
- [ ] The helper verifies the file itself, not just the engine.
- [ ] User mode installs under `~/Applications`.
- [ ] A failed install leaves the old app usable.

**UI**

- [ ] The prompt stays behind the adapter.
- [ ] Deferral, deadline and quiet hours use the clock override in tests.
- [ ] Cmd+Q counts as a deferral; timer expiry proceeds.

**Packaging**

- [ ] LaunchDaemon/Agent labels and paths match the docs.
- [ ] Profile keys match `docs/src/cli-usage.md`.
- [ ] EA scripts read `status --json`.
- [ ] Signing and notarization steps are documented and tested.
