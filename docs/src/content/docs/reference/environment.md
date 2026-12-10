---
title: Environment variables
description: "Every build-time, runtime, helper and packaging environment variable patch-engine reads."
---

## Build time

| Variable | Used by | Effect |
| --- | --- | --- |
| `PATCH_ENGINE_CATALOG_PUBKEY` | `patch-engine` build | Public key(s) embedded in the binary. Accepts one or more hex keys separated by commas or newlines |
| `PATCH_ENGINE_TEAM_ID` | `patch-engine-helper` build | The Team ID the release helper requires from its peer |

A release build fails if `PATCH_ENGINE_CATALOG_PUBKEY` is unset. `scripts/release-build.sh` refuses to build when the value includes the committed development key.

## Runtime

| Variable | Used by | Effect |
| --- | --- | --- |
| `HOME` | `--user-mode` | Required for user-mode installs; the command fails closed without it |
| `PATCH_ENGINE_LOG_DIR` | file logging | Override the log directory (macOS default `~/Library/Logs/patch-engine/`) |
| `PATCH_ENGINE_CATALOG_KEY` | `scripts/resign-catalog.sh` | Overrides the development private-key path |
| `CATALOG_SIGNING_KEY` | catalog refresh workflow | The private key used to sign the refreshed catalog (a repository secret) |
| `CATALOG_REFRESH_TOKEN` | catalog refresh workflow | Optional token for pushing the refresh branch; falls back to `GITHUB_TOKEN` |

## Helper

| Variable | Default | Effect |
| --- | --- | --- |
| `PATCH_ENGINE_HELPER_SOCKET` | `/var/run/patch-engine/helper.sock` | Unix socket path |
| `PATCH_ENGINE_HELPER_STAGING` | `/var/run/patch-engine/staging/` | Root-owned staging directory |
| `PATCH_ENGINE_HELPER_LOG` | `/var/log/patch-engine-helper.log` | Helper request log |

The helper reads these at startup. Changing them requires restarting the daemon.

## Debug and test overrides

These are compiled out of release builds.

| Variable | Effect |
| --- | --- |
| `PATCH_ENGINE_NOW_UNIX` | Treat this Unix timestamp as the local clock |
| `PATCH_ENGINE_COUNTDOWN_SECONDS` | Shorten the countdown dialog timer |
| `PATCH_ENGINE_DIALOG` | Use a specific swiftDialog binary instead of `/usr/local/bin/dialog` |

## Packaging

| Variable | Effect |
| --- | --- |
| `PATCH_ENGINE_INSTALLER_IDENTITY` | Developer ID Installer identity for `productsign` |
| `PATCH_ENGINE_NOTARY_PROFILE` | `notarytool` keychain profile |

See [Jamf deployment](/patch-engine/guides/jamf/#signing-and-notarization) for the packaging flow.

## Next

- [CLI](/patch-engine/reference/cli/) for the flags.
- [Catalog signing](/patch-engine/guides/signing/) for the key variables.
- [Deferrals and policy](/patch-engine/concepts/policy/) for the test overrides.
