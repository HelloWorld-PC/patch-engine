---
title: CLI
description: "Every patch-engine command, flag, exit code and path."
---

The binary is `patch-engine`.

```text
Usage: patch-engine [OPTIONS] <COMMAND>

Commands:
  check    Check installed apps against the latest catalog versions
  plan     Show what run would do without prompting or installing
  run      Prompt for and install all pending updates
  status   Report the last run as JSON for Jamf Extension Attributes
  doctor   Diagnose the engine, helper, catalog, dialog and profile
  install  Install one app from the catalog
  catalog  Catalog maintenance: keys, build, verify
  help     Print this message or the help of the given subcommand(s)

Options:
      --catalog <PATH|URL>  Catalog directory, signed manifest file, or URL
      --user-mode           Look for apps under ~/Applications instead of /Applications
      --dry-run             Show what would happen without changing anything
      --verbose             Verbose logging
      --catalog-key <PATH>  Public key for signed catalogs (debug builds only)
  -h, --help                Print help
  -V, --version             Print version
```

## Global flags

| Flag | Default | Meaning |
| --- | --- | --- |
| `--catalog <PATH\|URL>` | unset | Directory of TOMLs (debug builds), signed manifest file, or signed manifest URL; `run`/`plan` fall back to the profile `catalog_url`, then to `catalog` |
| `--user-mode` | off | Use `~/Applications` for installs and installed-version lookups |
| `--dry-run` | off | Print the `install` or `run` plan without changing anything |
| `--verbose` | off | Debug logging to stderr |
| `--catalog-key <PATH>` | embedded key | Public key for a build without an embedded key; rejected when the binary embeds one |

A release binary that embeds a public key (the GitHub release) is locked to it and rejects `--catalog-key`. A release binary with no embedded key (for example `cargo install`) accepts `--catalog-key` at runtime. Debug builds can always override. Release builds refuse an unsigned TOML directory.

## `check`

Loads the catalog, reads each installed app's version, fetches the latest version from its `version_source`, and prints one row per app. Managed-elsewhere entries are reported without a vendor request.

```console
$ patch-engine check --catalog catalog
APP    INSTALLED  LATEST    STATUS
Slack  4.53.292   4.53.304  update

1 update, 0 not installed, 0 up to date, 0 error(s)
```

| Status | Meaning |
| --- | --- |
| `up-to-date` | Installed version is the same as, or newer than, the latest |
| `update` | Installed version is older than the latest |
| `not installed` | The app was not found at `install_path`; update-only entries say `not installed (update only)` |
| `blocked` | The managed profile's `blocked_apps` denies this app |
| `managed elsewhere` | An MDM, the App Store or softwareupdate owns it; the manager is shown |
| `error` | The installed version or the latest version could not be read |

`check --json` includes `install_mode` and `managed_by` on each app, plus summary counts for `blocked`, `managed_elsewhere` and `update_only_not_installed`.

A single app's error becomes an `error` row and is printed to stderr; the rest of the check continues. The whole run has a 60 second deadline, so one slow vendor cannot stall it; apps not reached are reported as errors. `check` writes nothing.

`--user-mode` looks at `~/Applications/Slack.app` instead of `/Applications/Slack.app`.

## `plan`

Shows what `run` would do for every pending app without prompting, downloading or writing state. It uses the same catalog check, deferral state and policy as `run`. Apps whose `min_os` is newer than the current macOS are shown as `unsupported OS`.

```console
$ patch-engine plan --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
state: /Users/you/Library/Application Support/patch-engine/state.json
policy: 3 deferrals, 5 day deadline, 300s countdown, quiet 19:00-8:00
console: you

Slack   4.53.292 -> 4.53.304  install silently (not running)
Claude  18.35363.2 -> 18.57950.0  prompt (3 deferrals left, deadline 2026-12-14 12:00)
```

| Action | Meaning |
| --- | --- |
| `install silently (no console user)` | Nobody is logged in; install without UI |
| `install silently (not running)` | No blocking process is running; install without a prompt |
| `skip: quiet hours` | A UI prompt would be shown, but quiet hours are active |
| `skip: Focus or presentation` | A UI prompt would be shown, but Focus or a presentation is active |
| `deferred until ...` | The user deferred this update until the shown time |
| `countdown` | All deferrals are used or the deadline passed |
| `prompt (...)` | The normal Update now / Defer dialog |

Use `--app <ID>` (repeatable) to scope the plan to one app id or display name:

```sh
patch-engine plan --app slack --app chrome \
  --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
```

`--json` prints a structured plan instead of the table:

```json
{
  "state": "/Users/you/Library/Application Support/patch-engine/state.json",
  "user_mode": false,
  "policy": {
    "deferrals": 3,
    "deadline_days": 5,
    "countdown_seconds": 300,
    "quiet_start_hour": 19,
    "quiet_end_hour": 8
  },
  "console": "you",
  "prompt_suppression": null,
  "quiet_hours": true,
  "apps": [
    {
      "app_id": "slack",
      "app_name": "Slack",
      "installed": "4.53.292",
      "latest": "4.53.304",
      "install_mode": "install",
      "policy": {
        "deferrals": 1,
        "deadline_days": 2,
        "countdown_seconds": 120,
        "quiet_start_hour": 22,
        "quiet_end_hour": 6
      },
      "action": "skip_quiet_hours",
      "detail": "quiet hours",
      "defer_until": null
    }
  ]
}
```

Each app entry carries its effective `policy` after `app_overrides` and its catalog `install_mode`. The `action` is one of `install_silently`, `skip_quiet_hours`, `skip_focus`, `skip_update_only`, `blocked`, `managed_elsewhere`, `deferred`, `countdown` or `prompt`.

`plan` is read-only; it is the same as `run --dry-run`.

## `run`

Runs one full update cycle. That is what the LaunchAgent calls.

1. Check every catalog app against its latest version.
2. If nobody is logged in, install the pending updates silently.
3. If a pending app has no blocking process running, install it silently and show a short swiftDialog banner.
4. If an app is running, show one dialog for all pending apps: **Update now** or **Defer**. Defer opens a second dialog with **1 hour**, **4 hours** and **Tomorrow** (08:00 local). Cmd+Q counts as a one-hour deferral.
5. After three deferrals or five days after the first prompt, the update becomes mandatory: a five-minute countdown runs and then the apps are updated.
6. Quiet hours (19:00–08:00) and Focus/presenting suppress prompts, not silent installs.

`--app <ID>` (repeatable) limits the cycle to the requested apps. A requested app that is not in the catalog, or is excluded by the profile `allowed_apps`, is an error.

The LaunchAgent ticks every hour. `run` exits before any catalog or vendor request when the managed `check_interval_hours` has not elapsed. `--force` checks immediately; `plan` and an `--app`-scoped run also bypass the interval.

Blocking processes are asked to quit first (`osascript` and `killall -TERM`), then forced after a short wait. A blocked or failed install is retried on the next run with the reason in the state file.

State is stored atomically in `~/Library/Application Support/patch-engine/state.json`. A malformed state file is an error rather than being overwritten, so a failed write cannot lose deferrals.

### Policy defaults

| Setting | Default |
| --- | --- |
| Deferrals per update | 3 |
| Deadline after first prompt | 5 days |
| Countdown | 5 minutes |
| Quiet hours | 19:00–08:00 local |
| Check interval | 4 hours (managed profile: 1–24) |
| Defer choices | 1 hour, 4 hours, tomorrow 08:00 |

The managed profile overrides these values. See [Deferrals and policy](/patch-engine/concepts/policy/).

### Testing overrides

Development helpers for debug builds, not deployment settings:

| Variable | Effect |
| --- | --- |
| `PATCH_ENGINE_NOW_UNIX` | Treat this Unix timestamp as the local clock; use it to test the five-day deadline in minutes |
| `PATCH_ENGINE_COUNTDOWN_SECONDS` | Shorten the countdown dialog timer |
| `PATCH_ENGINE_DIALOG` | Use a specific swiftDialog binary instead of `/usr/local/bin/dialog` |

## `status`

Prints the last run from `~/Library/Application Support/patch-engine/state.json`. `--json` is the machine-readable form; the default is a short human summary. The Jamf Extension Attribute scripts in `packaging/ea/` use `--json`.

```console
$ patch-engine status --json
{
  "engine_version": "0.2.5",
  "last_run": 1700000000,
  "pending_updates": [
    {
      "app": "Slack",
      "app_id": "slack",
      "installed_version": "4.53.292",
      "latest_version": "4.53.304",
      "deferrals_left": 2,
      "defer_until": null
    }
  ],
  "pending_count": 1,
  "deferrals_left": 2,
  "last_error": null,
  "effective_interval_hours": 4,
  "last_check": 1699990000,
  "next_check": 1700004120
}
```

`status` reads only the state file; it does not contact vendor URLs. A missing state file is reported as an empty run. The shape is documented in [Status JSON](/patch-engine/reference/status-json/).

## `doctor`

Checks the first-day pieces and prints a table or JSON. It exits `1` when any check is `fail`; warnings do not fail the command.

```console
$ patch-engine doctor
patch-engine doctor 0.2.5 (aarch64)
  ok   platform     macOS 15.3 aarch64
  warn catalog key  no embedded key; pass --catalog-key for a signed manifest
  warn catalog      no catalog configured; pass --catalog or set catalog_url in the profile
  warn swiftDialog  not found; `run` prompts will fail, while check/plan/install still work
  ok   console user marios (uid 501)
  warn helper       not running; root installs need the helper pkg, or use --user-mode
  ok   state        /Users/you/Library/Application Support/patch-engine/state.json (will be created on first run)
  ok   profile      not installed; defaults apply
  ok   schedule     every 4h; last check never; next check due now
  ok   HOME         /Users/you
  warn signature    no code signature; sign the engine for helper installs

summary: 5 ok, 5 warn, 0 fail
```

The checks are: platform, embedded or overridden catalog key, catalog load/verify, swiftDialog, console user, helper socket and daemon, state file, managed profile, `HOME`, and the engine code signature.

`--json` prints the same data:

```json
{
  "engine_version": "0.2.5",
  "checks": [{ "name": "platform", "status": "ok", "detail": "macOS 15.3 aarch64" }],
  "catalog": {
    "source": "catalog/catalog.json",
    "digest": "sha256:c627828c8cff9c4cfd1b696522c7b8ee1f4156f0a81319d43bb2a0938b660c99",
    "generated_at": "2026-12-11T19:38:14.986942Z",
    "schema_version": 1,
    "loaded_at": 1700000000
  },
  "summary": { "ok": 1, "warn": 0, "fail": 0 }
}
```

## `install <app>`

Installs one catalog app. The app is matched by `id` or display name.

```console
$ patch-engine install chrome --user-mode --dry-run
app: Google Chrome (chrome)
download: https://dl.google.com/chrome/mac/universal/stable/GGRO/googlechrome.dmg
installer: Dmg
team id: EQHXZ8M8AV
sha256: not pinned
staging: /Users/you/Library/Caches/patch-engine/downloads/chrome/chrome.dmg
destination: /Users/you/Applications/Google Chrome.app
```

Without `--dry-run` the engine downloads to `~/Library/Caches/patch-engine/downloads/<app-id>/`, verifies the catalog SHA-256 when present, checks the app or installer signature and Team ID with `codesign`, `pkgutil` and `spctl`, then installs into `~/Applications`.

User mode handles `dmg` and `zip` installers. `pkg` and `pkg in dmg` artifacts are downloaded and verified, then reported as needing the root helper; they are not installed in user mode.

Without `--user-mode`, the engine downloads and verifies the artifact as the user, then sends the install request to the root helper. The helper must be running and listens on `/var/run/patch-engine/helper.sock`. It copies the artifact into a root-owned staging path, re-verifies it, installs it, and logs the request.

A wrong Team ID or a SHA-256 mismatch is a hard error and leaves the existing app untouched.

For local development, sign the debug engine after building so the helper can recognise it:

```sh
codesign --force --sign - --identifier com.helloworldpc.patch-engine \
  target/debug/patch-engine
```

## `catalog keygen`

```console
$ patch-engine catalog keygen --out keys
wrote keys/catalog.key
wrote keys/catalog.pub
```

`catalog.key` is written with mode `0600` on Unix. The command refuses to overwrite an existing key pair.

## `catalog build`

Compiles every `*.toml` in a directory into one manifest. With `--key`, the output is signed.

```console
$ patch-engine catalog build catalog --out catalog.json --key keys/catalog.key
wrote catalog.json (15 apps, signed)
```

Without `--key` it writes an unsigned manifest for inspection. Release builds refuse unsigned manifests.

## `catalog lint`

Checks catalog hygiene beyond the schema validation that `catalog build` and
`catalog verify` already do.

```console
$ patch-engine catalog lint catalog
catalog lint: 68 apps, 75 warnings, 0 errors
  warning 1password: sha256 is not pinned
  warning aws-cli: install_path is outside /Applications
```

It checks:

- Team ID format
- bundle ID shape
- absolute install paths under `/Applications`
- `min_os` format
- sha256 presence
- empty blocking-process names
- download and version-source URLs

`--json` prints the full result for CI. Errors exit non-zero; warnings do not.

## `catalog verify`

```console
$ patch-engine catalog verify catalog.json --key keys/catalog.pub
ok: 15 apps, schema version 1
digest: sha256:c627828c8cff9c4cfd1b696522c7b8ee1f4156f0a81319d43bb2a0938b660c99
short digest: sha256:c627828c8cff
generated_at: 2026-12-11T19:38:14.986942Z
```

Exits non-zero if the signature is missing or does not match. The digest is
SHA-256 over the canonical manifest bytes, so reformatting the file does not
change it.

## `catalog export`

Writes the whole catalog as Markdown or JSON.

```console
$ patch-engine catalog export --format markdown --out catalog.md
wrote catalog.md

$ patch-engine catalog export --format json --catalog catalog/catalog.json
```

The report includes id, name, version when the URL pins one, install mode,
manager, Team ID, download URL, minimum OS and blocking processes.

## `catalog diff`

Compares two catalogs, or the current catalog with an earlier point in time.

```console
$ patch-engine catalog diff --since yesterday --format markdown
$ patch-engine catalog diff --from old-catalog.json --to catalog/catalog.json --format json
$ patch-engine catalog diff --from https://example.com/catalog.json --to catalog/catalog.json
```

`--since` accepts `yesterday`, `24h`, `7d`, an RFC 3339 timestamp or
`YYYY-MM-DD`. It checks the local snapshot store first, then the git history of
`catalog/catalog.json`. `--from` and `--to` accept a path or URL. The report
shows added, removed and changed apps, calls out Team ID changes separately and
appends the full catalog.

Without `--out`, both commands write to stdout. Without `--to`, `catalog diff`
uses `--catalog`, then the repo `catalog` directory.

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | The command completed. `check` can still contain `update`, `not installed` or `error` rows; `install` can report a pkg as needing the helper; `run` records failed installs and retries them |
| `1` | Catalog, signature, network, Team ID, SHA-256, dialog or other runtime error |
| `2` | Usage error from the argument parser |

## Paths

| Path | What |
| --- | --- |
| `~/Library/Caches/patch-engine/downloads/` | Downloads |
| `~/Library/Caches/patch-engine/downloads/dialog/` | Dialog scratch files |
| `~/Library/Application Support/patch-engine/state.json` | State |
| `/var/run/patch-engine/helper.sock` | Helper socket |
| `/var/run/patch-engine/staging/` | Helper staging |
| `~/Library/Logs/patch-engine/` | Engine logs (daily rotation, 7 files) |
| `/var/log/patch-engine-helper.log` | Helper log |
| `/Library/Managed Preferences/com.helloworldpc.patch-engine.plist` | Managed profile |

## Not implemented yet

Per-app run history is later polish. The helper still needs the `#16` end-to-end validation.

## Next

- [Catalog format](/patch-engine/reference/catalog-format/) for the entries.
- [Environment variables](/patch-engine/reference/environment/) for every knob.
- [Status JSON](/patch-engine/reference/status-json/) for the EA shape.
