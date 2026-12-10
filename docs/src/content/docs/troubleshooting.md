---
title: Troubleshooting
description: "Fix the signature, swiftDialog, console-user, helper and state problems that cause most first-day failures."
---

Start with `patch-engine doctor`, then `patch-engine plan --verbose` and `patch-engine status --json`. Most first-day failures are a missing catalog key, a missing swiftDialog or the helper not running.

## Catalog signature

```text
catalog signature does not match any trusted key
```

- Debug builds need `--catalog-key <public-key>` or an embedded key.
- Release builds embed `PATCH_ENGINE_CATALOG_PUBKEY` at build time.
- Check the file with `patch-engine catalog verify catalog/catalog.json --key catalog/catalog.pub`. The `catalog verify` command takes `--key`; `check`, `install`, `plan` and `run` take `--catalog-key`.
- A TOML directory is accepted only in debug builds.
- After editing a TOML entry, re-sign with `scripts/resign-catalog.sh`; a stale `catalog.json` fails the drift check.

## swiftDialog

```text
swiftDialog not found
```

Install swiftDialog at `/usr/local/bin/dialog` (or the `/Library/Application Support/Dialog/Dialog.app` bundle). Debug builds can set `PATCH_ENGINE_DIALOG` to a test binary. `plan` does not need swiftDialog; `run` does when a prompt is due.

## No console user

If `stat -f%Su /dev/console` says `root` or `loginwindow`, `run` installs silently. That is expected at the login window. A LaunchAgent needs a logged-in Aqua session.

## Helper

```text
helper refused: ...
connection refused
```

- The helper socket is `/var/run/patch-engine/helper.sock`.
- The daemon label is `com.helloworldpc.patch-engine.helper`.
- Check it with `launchctl print system/com.helloworldpc.patch-engine.helper`.
- The engine must carry `com.helloworldpc.patch-engine` and the expected Team ID; a debug helper accepts an ad-hoc engine with that identifier.
- Root installs require the helper; `--user-mode` does not.
- If the helper log is empty, the daemon never started. Check the pkg postinstall and the LaunchDaemon plist.

## Quiet hours, Focus and presentations

`run` skips prompts during 19:00–08:00, in Focus, or while a known presentation app holds a display assertion. Closed apps still install silently. Use `plan` to see the reason, or shorten quiet hours in the profile.

## State

A malformed `state.json` is an error rather than a reset, so deferrals are not silently lost. Inspect or move the file:

```sh
plutil -p "$HOME/Library/Application Support/patch-engine/state.json"
```

## Jamf Extension Attributes are empty

`status --json` reads the state file written by `run`. Before the first run, the report is empty and the EA scripts return `unknown`, `never`, `0` and `none`. Run the agent once and refresh inventory.

## The update is stuck

Check the state and the policy:

```sh
patch-engine status --json
patch-engine plan --verbose
```

If the deadline passed, `run` should be in `countdown`. If a blocking process keeps running, quit it or let the engine force-quit it after the wait.

## Debug logging

`--verbose` logs to stderr. The engine also appends to `~/Library/Logs/patch-engine/patch-engine.log.<date>`, with daily rotation and seven files kept; `PATCH_ENGINE_LOG_DIR` overrides the directory. launchd also keeps the agent's stderr in the unified log.

## Docs or release verification

- [Verify a release](/patch-engine/getting-started/verify/) for checksum, cosign, provenance and SBOM commands.
- [Catalog trust](/patch-engine/concepts/catalog-trust/) for key and rotation problems.
- [FAQ](/patch-engine/faq/) for scope questions.
