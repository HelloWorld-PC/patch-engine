---
title: Status JSON
description: "The StatusReport shape printed by patch-engine status --json and read by the Jamf Extension Attributes."
---

`patch-engine status --json` prints a `StatusReport`. It reads only `~/Library/Application Support/patch-engine/state.json`; it never contacts a vendor.

## Shape

| Field | Type | Meaning |
| --- | --- | --- |
| `engine_version` | string | Version of the binary that wrote the state |
| `last_run` | integer or `null` | Unix seconds of the last completed run |
| `pending_updates` | array | One object per pending app |
| `pending_count` | integer | Length of `pending_updates` |
| `deferrals_left` | integer | Fewest deferrals left across pending apps |
| `last_error` | string or `null` | Last run error, if any |
| `managed_apps` | array | Apps owned by an MDM, App Store or softwareupdate (omitted when empty) |
| `app_history` | array | Up to 10 recent outcomes per app (omitted when empty) |
| `recent_runs` | array | The last five completed runs, oldest first (omitted when empty) |

Each `pending_updates` object:

| Field | Type | Meaning |
| --- | --- | --- |
| `app` | string | Display name |
| `app_id` | string | Catalog id |
| `installed_version` | string or `null` | Installed version seen at the last run |
| `latest_version` | string or `null` | Latest version seen at the last run |
| `deferrals_left` | integer | Deferrals remaining for this app |
| `defer_until` | integer or `null` | Unix seconds the next attempt is deferred until |

Each `managed_apps` object:

| Field | Type | Meaning |
| --- | --- | --- |
| `app` | string | Display name |
| `app_id` | string | Catalog id |
| `manager` | string | `mdm`, `app_store` or `softwareupdate` |
| `installed_version` | string or `null` | Installed version seen at the last run |

Managed apps are not counted in `pending_count` or `pending_updates`.

Each `app_history` object:

| Field | Type | Meaning |
| --- | --- | --- |
| `app` | string | Display name |
| `app_id` | string | Catalog id |
| `entries` | array | Oldest first, up to 10 outcomes |

Each entry:

| Field | Type | Meaning |
| --- | --- | --- |
| `at` | integer | Unix seconds |
| `outcome` | string | `installed`, `failed`, `deferred` or `skipped` |
| `version` | string or `null` | Latest version seen at the run |
| `detail` | string or `null` | Short reason, such as `quiet hours` or `blocked by profile` |

## Example

```json
{
  "engine_version": "0.2.0",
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
  "managed_apps": [
    {
      "app": "Pages",
      "app_id": "pages",
      "manager": "app_store",
      "installed_version": "14.0"
    }
  ],
  "app_history": [
    {
      "app": "Slack",
      "app_id": "slack",
      "entries": [
        {
          "at": 1699990000,
          "outcome": "deferred",
          "version": "4.53.304",
          "detail": "deferred one hour"
        },
        {
          "at": 1700000000,
          "outcome": "installed",
          "version": "4.53.304",
          "detail": "installed Slack 4.53.304 at /Applications/Slack.app"
        }
      ]
    }
  ],
  "recent_runs": [
    {
      "at": 1700000000,
      "outcome": "installed",
      "installed": 1,
      "failed": 0,
      "detail": "installed silently"
    }
  ]
}
```

Each `recent_runs` entry has `at`, `outcome` (`up_to_date`, `installed`, `deferred`, `skipped` or `failed`), `installed`, `failed` and an optional `detail`.

## Extension Attributes

`packaging/ea/` maps the report to Jamf values:

| Script | JSON field | Fallback |
| --- | --- | --- |
| `version.sh` | `.engine_version` | `unknown` |
| `last-run.sh` | `.last_run` | `never` |
| `pending.sh` | `.pending_count` | `0` |
| `deferrals.sh` | `.deferrals_left` | `0` |
| `last-error.sh` | `.last_error` | `none` |

Before the first `run`, the state file is absent and every EA returns its fallback. `pending_count` excludes `managed_apps`.

## Reading it safely

```sh
patch-engine status --json | jq -r '.pending_count'
patch-engine status --json | jq -r '.pending_updates[] | "\(.app) \(.installed_version) -> \(.latest_version)"'
```

## Next

- [Jamf deployment](/patch-engine/guides/jamf/) for the EA scripts.
- [Deferrals and policy](/patch-engine/concepts/policy/) for what the fields mean.
- [CLI](/patch-engine/reference/cli/#status) for the command.
