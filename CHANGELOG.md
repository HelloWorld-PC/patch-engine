# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [0.2.5] - 2026-12-12

### Added

- Catalog coverage: 1Password, AppCleaner, iTerm2, Nudge and Rectangle, with verified Team IDs and installer types. Sparkle feeds now pick the highest version across all items instead of the first item.
- Catalog coverage batch 2: Postman, VS Code, Docker Desktop, Grammarly Desktop, draw.io, Keka and Sublime Text.
- Catalog coverage batch 3: PyCharm, WebStorm, IntelliJ IDEA, Java 21, AnyDesk, Obsidian, Typora and Maccy.
- Catalog coverage batch 4: AltTab, Browserosaurus, Privileges, SceneBuilder, Bruno, DBeaver, Figma, UTM, Wireshark, LibreOffice, DbVisualizer, Webex, Zoom, Microsoft Teams, Windows App, OneDrive, Citrix Workspace, Adobe Acrobat Reader, GPG Suite, Tableau Desktop, CleanShot X and Audacity.
- Catalog coverage batch 5: Duo Desktop, Sourcetree, swiftDialog, Oracle VirtualBox and Xmind.
- Catalog coverage batch 6: Cyberduck, coconutBattery, Eclipse IDE for Java Developers and DisplayLink Manager.
- `vendor_json` supports `leading_version = true`, which compares the dotted version and drops build or channel suffixes such as `9.6.0,46406`.
- Catalog coverage batch 7: Java 8 (Temurin) and AWS CLI.
- Installed version probes: `java8` normalises `1.8.0_514` to `8.0.514`; `command` runs `version_command` and reads the first dotted version from its output.
- `catalog export` and `catalog diff --from/--since`, with Markdown and JSON reports, a bounded snapshot store and a Team ID change call-out. The refresh workflow attaches the diff report and puts its summary in the PR body.

### Changed

- 1Password now uses the vendor JSON update feed with a stable pkg URL, so a new release is detected without repinning the catalog.
- The daily refresh updates Homebrew-backed pinned download URLs from the cask API.

## [0.2.4] - 2026-12-11

### Added

- Managed `check_interval_hours` (1–24, default 4): the hourly LaunchAgent wake exits before any catalog or vendor request until the interval elapses, with deterministic per-Mac jitter. `run --force` checks immediately; `status --json` and `doctor` report the interval, last check and next check.
- Catalog identity and freshness: `catalog build` records `generated_at`, `catalog verify` prints the full and short SHA-256 digest, and `status --json` / `doctor` report the loaded catalog's source, digest, timestamp, schema version and age. The digest is stable across whitespace and key-order changes.

### Changed

- User-mode pkg messages now say to run without `--user-mode` to use the root helper instead of referring to a stale phase.

## [0.2.3] - 2026-12-11

### Added

- Stable `patch-engine.pkg` and checksum release assets alongside the versioned pkg, for Jamf Now and landing downloads.

## [0.2.2] - 2026-12-11

### Added

- Open `HammerMenu` macOS menu bar app: local status, pending updates, deferrals, run update, Hammer Control and logs.
- Signed and notarized `HammerMenu.pkg` release asset, plus a stable `HammerMenu.pkg` alias.
- CI builds the menu app and an ad-hoc pkg on pull requests.

## [0.2.1] - 2026-12-11

### Added

- Fleet reporting contract: `AssetIdentity`, `ReportContext`, `FleetReport`, `FleetReporter` and `NoopFleetReporter`.
- Stable UUIDv4 report ids and SHA-256 machine identifiers.
- `patch-engine-macos::machine_identity()` for serial, hostname, OS version and model.
- Reporting contract reference for `patch-pro`.

## [0.2.0] - 2026-12-11

### Added

- Bounded per-app history (`app_history`, 10 entries per app) for installed, failed, deferred and skipped outcomes, shown by `status` and `status --json`.
- Protected `workflow_dispatch` job for signing and uploading the release catalog, with a manual-approval environment and no development-key fallback.
- Per-app `app_overrides` profile policy for deferrals, deadline, countdown and quiet hours, with the effective policy in `plan --json`.
- `managed_by` catalog entries for MDM, App Store and softwareupdate apps: `check` reports the manager, `plan`/`run` skip them, `install` refuses, and `status --json` lists them under `managed_apps`.
- `blocked_apps` profile deny list: `check` reports blocked rows, `plan` shows the block, `run` skips the app, and `install` refuses it. Matching is case-insensitive by id or display name and a malformed value fails closed.
- `install_mode = "update_only"` catalog entries: update an installed app but never install it when absent. `check`/`plan` JSON report the mode, `plan` and `run` show the skip, and `install` refuses the app.

### Fixed

- Root helper staging keeps `.pkg`, `.dmg` and `.zip` extensions, so `installer` accepts the staged artifact.
- DMG discovery skips hidden mount metadata such as `.TemporaryItems`.
- `pkg_in_dmg` resolves its mount cache from a root-owned cache directory when the helper has no `HOME`.

## [0.1.8] - 2026-12-10

### Added

- Catalog coverage model and a read-only app inventory script.
- Data boundary, private catalog and pilot demo guides; the Jamf Now guide is marked verified.
- A runtime `--catalog-key` for builds without an embedded key (such as `cargo install`); release binaries with an embedded key reject it.
- Gated Developer ID signing and notarized pkg release workflow.

### Fixed

- `check --user-mode` reports pkg entries outside `/Applications` (Java, Node, Python) as not installed instead of error rows.

## [0.1.7] - 2026-12-10

### Added

- `check --json` and `plan --json` machine-readable output for automation.
- `run --app` and `plan --app` (repeatable) for pilot-sized runs; an app that is not in the catalog or is filtered out by the profile is rejected.
- `patch-engine doctor` (with `--json`): environment, catalog, dialog, console-user, helper, state, profile and code-signature diagnostics.
- `scripts/release-keygen.sh`, `scripts/release-catalog-sign.sh` and the release-key ceremony guide.
- `packaging/uninstall.sh` with `--dry-run` and `--keep-state` / `--keep-logs` / `--keep-profile`, plus the documented in-place upgrade path.
- File logging to `~/Library/Logs/patch-engine/` with daily rotation and seven files kept, plus a bounded 20-run history in the state file and the last five runs in `status --json`.

### Changed

- The documentation site moved from mdBook to Astro Starlight, with a new landing page, grouped navigation, full-text search and dark mode.

## [0.1.6] - 2026-12-10

### Added

- `cargo-fuzz` targets for the catalog and manifest parsers, plus a weekly fuzz workflow.

### Security

- Replaced the unmaintained `chrono` crate with `jiff` (RUSTSEC-2026-0543).
- Upgraded `ed25519-dalek` to 3.0 and `curve25519-dalek` to 5.1, which fixes the AVX-512 scalar-multiplication bug (RUSTSEC-2026-0620).

## [0.1.5] - 2026-12-09

### Added

- Signed release assets and a CycloneDX SBOM: checksums, cosign `.sigstore`, build provenance and `.intoto.jsonl` are attached to each release.
- Repo posture: OpenSSF Scorecard, zizmor, CodeQL for Rust, SHA-pinned actions and a Dependabot cooldown.
- `oc` v0.2.0 with base sync, stale-thread resolution and `oc help`.

- Python and Node installed-version probes: `installed_version_key = "python"` runs the python.org framework binary, and `"node"` runs `/usr/local/bin/node --version`.
- Java 25 LTS (Temurin) catalog entry with a live Adoptium installer redirect and a `release`-file version probe; pkg installs now allow the managed `/Library` and `/usr/local` paths.
- Daily catalog refresh workflow: updates Python, Node and Cursor, signs with `CATALOG_SIGNING_KEY`, opens/updates a review PR and runs a live catalog check.
- New docs landing page and custom mdBook theme with a quickstart, grouped guides/reference navigation, install tabs and a hero terminal.
- No-root mode guide, troubleshooting page and the v0.1 release checklist.
- `status --json` and the protocol `StatusReport`: engine version, last run, pending updates, deferrals left and last error, read from the state file without network access.
- Managed profile support for `com.helloworldpc.patch-engine`: deferrals, deadline, countdown, quiet hours, allowed apps and catalog URL.
- Jamf packaging: engine/helper/LaunchDaemon/LaunchAgent pkg, postinstall daemon bootstrap, optional Developer ID signing and notarization, and Extension Attribute scripts.
- `plan` and `run` commands: one prompt for pending apps, 1 hour / 4 hours / tomorrow deferrals, a five-day deadline, a five-minute countdown, and Cmd+Q as a one-hour deferral.
- Silent installs for closed apps and for runs with no console user, with a swiftDialog banner after a silent install.
- Quiet hours, best-effort Focus/presentation suppression, and blocking-process quit/force-quit before install.
- Atomic state in `~/Library/Application Support/patch-engine/state.json` for deferrals, deadlines, last run and last error, plus `PATCH_ENGINE_NOW_UNIX` and shortened-countdown test overrides.
- swiftDialog JSON/command-file driver, console-user detection, and process helpers in the macOS adapter.
- Brave compares `CFBundleVersion` and the Sparkle build number, avoiding the mismatched short-version schemes.
- `installed_version_key` and `sparkle_feed.prefer_build_version` catalog options, plus `scripts/resign-catalog.sh` for the pinned-feed re-sign step.
- Multi-key release trust roots: `PATCH_ENGINE_CATALOG_PUBKEY` accepts comma-separated keys for rotation, and a catalog is accepted if any key verifies it.
- `scripts/release-build.sh` refuses to build a release that trusts the committed dev catalog key.
- CI release gate checks that a dev-signed, untrusted-key, unsigned-directory or tampered catalog is refused.
- Full catalog schema and loader: per-arch download URLs, installer types, expected Team ID, optional SHA-256, blocking processes, minimum macOS, and four version sources.
- Ed25519-signed catalog manifests with `catalog keygen`, `catalog build` and `catalog verify`. Release builds embed the public key and refuse unsigned or tampered manifests.
- `check` command: installed vs latest version, per-app status, and a working Slack entry.
- macOS installed version lookup from `Contents/Info.plist`.
- Universal macOS build and `mdbook build docs` in CI.
- Catalog, signing and CLI documentation.
- Downloads stream to `~/Library/Caches/patch-engine/downloads` with SHA-256 and a size cap.
- User-mode `dmg` and `zip` installers with atomic replacement in `~/Applications`.
- `codesign`, `pkgutil` and `spctl` verification with Team ID and optional SHA-256 enforcement.
- `pkg` and `pkg in dmg` verification, reported as needing the root helper instead of installing.
- `install <app>` with `--user-mode` and `--dry-run`, plus a Chrome dmg reference entry.
- Downloads use a dedicated client with no total timeout; connections and reads are bounded instead.
- User mode fails closed when `HOME` is unset, and catalog paths containing `..` are rejected.
- Copied app bundles are re-verified before replacement; failed copies are cleaned up.
- Added installer rejection, copy-cleanup and SHA-256 mismatch tests.
- Added the root helper: Unix socket, `getpeereid`/`LOCAL_PEERPID` peer checks, engine code-signature checks, root-owned staging with `O_NOFOLLOW`, request logging and root installers.
- Added the engine-to-helper client; `install` without `--user-mode` now installs through the helper.
- Added the helper request/response protocol, root `pkg`, `pkg in dmg`, `dmg` and `zip` installers, and helper peer/staging tests.
- Added the full PoC catalog: Brave, Claude, Cursor, Grok Bot, Google Drive, Gemini, Firefox, Edge, Arc, Python 3.14/3.15 and Node LTS.
- Added a signed catalog manifest and public key, a per-entry catalog/signature test, and CI verification that the committed manifest matches the TOMLs.
- Added optional POST support to `vendor_json`, including Google's `)]}'` response prefix, for the Drive and Gemini update APIs.

### Security

- The security policy links to GitHub private vulnerability reporting.

### Changed

- Replaced the `list` command with `check` and expanded the catalog format.
- `install` and `run` now share one download/verify/install path.
- `Result` is now `Box<dyn Error + Send + Sync>`, so implementors of the core traits must return a `Send + Sync` error.
- Release builds refuse unsigned catalog directories and require an embedded public key.
- Catalog schema versions are checked on load, and signed manifests run the same validation as directory entries.
- `check` uses native root certificates, a 60 second deadline and a 10 MiB response cap.

## [0.0.1] - 2026-12-08

### Added

- Initial workspace scaffold: core, protocol, macOS adapter, helper and CLI stubs.
- Example catalog entry, packaging stubs and mdBook docs.

[Unreleased]: https://github.com/HelloWorld-PC/patch-engine/compare/v0.0.1...HEAD
[0.0.1]: https://github.com/HelloWorld-PC/patch-engine/releases/tag/v0.0.1
