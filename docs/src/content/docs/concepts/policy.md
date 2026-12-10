---
title: Deferrals and policy
description: "How patch-engine decides when to prompt, defer, count down and install, and how the managed profile changes the defaults."
---

`run` is not a blunt "install everything" job. It decides per app, then per run:

| Situation | What happens |
| --- | --- |
| Nobody is logged in | Install silently; no dialog |
| The app is closed | Install silently; show a short banner when it is done |
| A blocking process is running | Prompt once for all pending apps |
| The user defers | Store the deferral and try again at the chosen time |
| All deferrals are used, or the deadline passed | Run a countdown, then install |
| Quiet hours, Focus or presenting | Skip the prompt; silent installs still proceed |

## Defaults

| Setting | Default |
| --- | --- |
| Deferrals per update | 3 |
| Deadline after the first prompt | 5 days |
| Countdown | 5 minutes |
| Quiet hours | 19:00–08:00 local |
| Defer choices | 1 hour, 4 hours, tomorrow 08:00 |

The managed profile overrides these values, and can override them per app; see [Managed profile](/patch-engine/guides/profile/).

## Per-app overrides

The profile's `app_overrides` dictionary lets one app use different deferrals, deadline, countdown or quiet hours without changing the fleet default. Missing fields fall back to the global policy, and `plan --json` shows the effective policy on each app. A key that matches no catalog app is ignored; a typo falls back to the global policy.

This is how a browser can be forced sooner than a creative app, or a licensed tool can keep a longer deadline. The override is still policy, not a licence bypass: `blocked_apps` and `managed_by` win over it.

## The deferral lifecycle

1. The first time an app is due, `run` records `first_prompt_at`.
2. The prompt offers **Update now** or **Defer**. Defer opens a second dialog: **1 hour**, **4 hours**, **Tomorrow**.
3. Cmd+Q counts as a one-hour deferral.
4. `defer_until` is stored as a Unix timestamp. `plan` and `run` skip the app until then.
5. After three deferrals, or once the deadline passes, the update becomes mandatory: a countdown dialog runs and then the update proceeds.

The countdown is clamped so it cannot be shorter than one second. A debug build can shorten it with `PATCH_ENGINE_COUNTDOWN_SECONDS`.

## Quiet hours

Quiet hours wrap midnight. With the default 19:00–08:00 window:

- 18:59 is outside the window.
- 19:00 is inside.
- 07:59 is inside.
- 08:00 is outside.

Setting the start and end to the same hour disables the window. Quiet hours suppress prompts, not silent installs.

## Focus and presentations

The macOS adapter makes a best-effort check for Focus mode and a presentation holding a display assertion. When either is active, `run` skips the prompt and tries again next run. It is not a guarantee: a missed detection only means a prompt is shown at a slightly worse time.

## State

State lives at `~/Library/Application Support/patch-engine/state.json` and is written atomically. A malformed file is an error, so a failed write cannot silently lose deferrals.

The state stores, per app:

- the app name and id,
- the installed and latest version seen at the last run,
- the deferral count and `defer_until`,
- the first prompt time and the last error.

The last 20 completed runs are kept in the state's `history` array for diagnostics; `status` shows the last five. The last 10 outcomes per app are kept in `app_history` and shown in `status` as installed, failed, deferred or skipped. `status --json` reads this file only and never contacts a vendor.

## Testing overrides

These are development helpers for debug builds, not deployment settings:

| Variable | Effect |
| --- | --- |
| `PATCH_ENGINE_NOW_UNIX` | Treat this Unix timestamp as the local clock; use it to test the five-day deadline in minutes |
| `PATCH_ENGINE_COUNTDOWN_SECONDS` | Shorten the countdown dialog timer |
| `PATCH_ENGINE_DIALOG` | Use a specific swiftDialog binary instead of `/usr/local/bin/dialog` |

They are compiled out of release builds. See [Environment variables](/patch-engine/reference/environment/).

## Next

- [Managed profile](/patch-engine/guides/profile/) for the deployment values.
- [CLI reference](/patch-engine/reference/cli/#patch-engine-run) for the command flags.
- [Troubleshooting](/patch-engine/troubleshooting/) when a prompt does not appear.
