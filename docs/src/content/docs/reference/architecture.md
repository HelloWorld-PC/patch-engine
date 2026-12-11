---
title: Architecture
description: "The patch-engine crates, modules and boundaries."
---

## Crates

| Crate | Role |
| --- | --- |
| `patch-engine-core` | Catalog schema and loader, signed manifest, version sources, check logic, download and SHA-256, version compare, deferral/deadline/quiet-hours policy, state file, extension traits |
| `patch-engine-protocol` | The report format the agent sends |
| `patch-engine-macos` | macOS specifics: installed version lookup, signature checks, user-mode installers, swiftDialog, console user, Focus/presentation detection, blocking processes |
| `patch-engine-helper` | Root helper: Unix socket, peer/signature auth, staging and root installs |
| `patch-engine` | The command line tool |

## Catalog and check

The catalog is one TOML file per app. `catalog::load_dir` validates every entry, rejects duplicate ids, and sorts the result by id.

`manifest` compiles the entries into one JSON document and signs it with Ed25519. The signature covers the canonical JSON of `{ schema_version, apps }`. A release build embeds the public key with `PATCH_ENGINE_CATALOG_PUBKEY`; a signed manifest is verified before it is used. A directory of TOMLs is accepted for development only.

`version_source` resolves the latest version through one of four sources: `vendor_json`, `sparkle_feed`, `redirect_header` or `fixed_url`. The HTTP fetcher is separate from the parsers, so the parsers are unit-tested without a network.

`check` reads each app's installed version through a caller-supplied lookup, compares it with the latest version, and returns one row per app. An app-level error becomes an `error` row; it does not abort the whole check. The macOS adapter reads `Contents/Info.plist`, preferring `CFBundleShortVersionString` and falling back to `CFBundleVersion`.

## Download and install

`download` streams an artifact to the user cache, hashes it while writing, enforces a size cap and renames a `.part` file only after a complete download.

The macOS adapter verifies the artifact before touching an app: `codesign --verify --deep --strict`, `TeamIdentifier` from `codesign -dv`, `pkgutil --check-signature` for pkg files, and `spctl` assessment. User mode mounts dmg files read-only, extracts zip files, finds the app by bundle ID, copies with `ditto` and swaps it into `~/Applications` with a rename. In root mode the engine hands the verified artifact to the helper, which copies and re-verifies it in its root-owned staging path before installing.

## Run policy and state

`policy` owns the pure decisions: quiet hours, the five-day deadline, deferral counts, countdown eligibility and the deferral timestamps. `state` owns the JSON state file and writes it atomically; a malformed state file is an error, not a reset. `clock` provides the local time and the `PATCH_ENGINE_NOW_UNIX` test override.

`patch-engine run` checks the catalog, then decides per app. A closed app is installed silently, with a swiftDialog banner. A running app gets one prompt for all pending apps, with a second dialog for 1 hour / 4 hours / tomorrow. Cmd+Q is a one-hour deferral. After three deferrals or the deadline, a countdown dialog runs and the update proceeds. Quiet hours, Focus and presentations suppress the prompt but not silent installs.

The macOS adapter keeps all UI and process work out of core: `dialog` builds the JSON and command files and runs swiftDialog with `launchctl asuser`; `system` reads the console user and best-effort Focus/presentation state; `processes` finds and stops catalog `blocking_processes`.

## Profile and status

The CLI reads `com.helloworldpc.patch-engine` from `/Library/Managed Preferences`. Policy values override the defaults, and `allowed_apps` filters the catalog for `run` and `plan`. `catalog_url` is used when `--catalog` is left at its default.

`status --json` reads the state file only, so Jamf Extension Attributes can run without network access. The protocol crate owns the `StatusReport` shape; the state stores the app name, installed and latest version seen at the last run, deferrals and deadline.

## Helper boundary

The helper listens on `/var/run/patch-engine/helper.sock`. Before reading a request it checks the peer with `getpeereid`, `LOCAL_PEERPID`, `proc_pidpath` and `codesign`: the engine must carry the expected identifier and, in release builds, the expected Team ID. Root peers are refused.

Requests are newline-delimited JSON from the protocol crate. The helper validates the paths, copies the artifact into a root-owned staging directory with `O_NOFOLLOW`, re-verifies the copy, installs it as root, cleans up, and logs the request. The engine-side client lives in `adapter-macos`; `install` without `--user-mode` uses it.

## Least privilege

The engine runs as the user. Only the helper runs as root, and it re-verifies every signature before it installs anything. User mode installs into the home directory with no helper at all.

## Extension points

The core defines four traits with do-nothing defaults: `CatalogSource`, `PolicyRule`, `Reporter` and `LicenceCheck`. Other crates can plug in their own. `DirCatalog` and `ManifestCatalog` are the default `CatalogSource` implementations. `FleetReporter` is the optional control-plane extension that receives device identity and the full status snapshot; see [Reporting contract](/patch-engine/reference/reporting/).

## Next

- [How it works](/patch-engine/concepts/how-it-works/) for the lifecycle.
- [Security model](/patch-engine/concepts/security-model/) for the privilege boundary.
- [Catalog format](/patch-engine/reference/catalog-format/) for the entries.
