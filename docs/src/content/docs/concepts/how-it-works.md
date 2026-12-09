---
title: How it works
description: "The patch-engine lifecycle: a signed catalog, a user-space engine, a small root helper, and an atomic state file."
---

patch-engine has four moving parts:

| Part | Role |
| --- | --- |
| **Catalog** | One TOML entry per app, compiled to a signed JSON manifest |
| **Engine** | Runs as the user: reads the catalog, compares versions, prompts, downloads and verifies |
| **Helper** | Runs as root: re-verifies the artifact and installs it from a root-owned staging path |
| **State** | An atomic JSON file that drives deferrals and feeds Jamf |

```text
Jamf policy ──► pkg + managed profile
                    │
                    ▼
              patch-engine (user)
                    │
      ┌─────────────┼──────────────┐
      ▼             ▼              ▼
  catalog        swiftDialog     download
  (signed)       defer/update    + verify
      │                            │
      └──────────────┬─────────────┘
                     ▼
             patch-engine-helper (root)
                     │
                     ▼
              /Applications + state.json
```

## The lifecycle

1. **Load.** `--catalog` points at a directory (debug only), a signed manifest file, or a URL. The profile `catalog_url` is the fallback for `run` and `plan`. A release build refuses an unsigned directory and requires an embedded public key.
2. **Check.** For each app, read the installed version from `Contents/Info.plist` (or a Python/Node/Java probe) and fetch the latest version from the entry's `version_source`.
3. **Decide.** `plan` and `run` apply the policy: silent install if the app is closed; one prompt if a blocking process is running; deferrals, deadline, countdown, quiet hours and Focus suppression.
4. **Download.** Stream the artifact to `~/Library/Caches/patch-engine/downloads/`, hash it while writing, enforce a size cap, and verify any pinned SHA-256.
5. **Verify.** `codesign --verify --deep --strict`, the Team ID from `codesign -dv`, `pkgutil --check-signature` for pkg files, and `spctl` assessment.
6. **Install.** User mode swaps the app into `~/Applications`. Root mode hands the verified artifact to the helper, which copies it into `/var/run/patch-engine/staging/` with `O_NOFOLLOW`, re-verifies it, installs it, and cleans up.
7. **Record.** The state file is written atomically. `status --json` reads it without a network call.

## Crates

| Crate | Role |
| --- | --- |
| `patch-engine-core` | Catalog schema and loader, signed manifest, version sources, check logic, download and SHA-256, version compare, deferral/deadline/quiet-hours policy, state file, extension traits |
| `patch-engine-protocol` | The report format the agent sends |
| `patch-engine-macos` | Installed version lookup, signature checks, user-mode installers, swiftDialog, console user, Focus/presentation detection, blocking processes |
| `patch-engine-helper` | Root helper: Unix socket, peer/signature auth, staging and root installs |
| `patch-engine` | The command line tool |

## Version sources

`version_source` resolves the latest version through one of four sources:

- `vendor_json` — fetch JSON and read an RFC 6901 pointer.
- `sparkle_feed` — read a Sparkle appcast, optionally preferring the build version.
- `redirect_header` — follow an installer redirect and read a header.
- `fixed_url` — pin a file URL and read the version from the filename or bundle.

The HTTP fetcher is separate from the parsers, so the parsers are unit-tested without a network.

## Download and install

`download` streams to the user cache, hashes while writing, enforces a size cap and renames a `.part` file only after a complete download.

The macOS adapter verifies the artifact before touching an app. User mode mounts dmg files read-only, extracts zip files, finds the app by bundle ID, copies with `ditto` and swaps it into `~/Applications` with a rename. Root mode never installs from the user's cache: the helper copies the artifact into its own root-owned staging path and re-verifies it there.

## State

`state` writes the JSON file atomically. A malformed state file is an error, not a reset, so a failed write cannot lose a deferral.

`clock` provides local time and the `PATCH_ENGINE_NOW_UNIX` test override. `policy` owns the pure decisions: quiet hours, the deadline, deferral counts and countdown eligibility.

## Extension points

The core defines four traits with do-nothing defaults: `CatalogSource`, `PolicyRule`, `Reporter` and `LicenceCheck`. `DirCatalog` and `ManifestCatalog` are the default `CatalogSource` implementations.

## Next

- [Security model](/patch-engine/concepts/security-model/) for the privilege boundary.
- [Deferrals and policy](/patch-engine/concepts/policy/) for the prompt lifecycle.
- [Architecture reference](/patch-engine/reference/architecture/) for the module layout.
