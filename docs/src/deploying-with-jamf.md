# Deploying with Jamf

This page covers the phase 6 packaging: pkg layout, launchd jobs, the managed
profile, Extension Attributes and signing.

## Build the pkg

Run from the repo root on a Mac:

```sh
cargo build --release -p patch-engine -p patch-engine-helper
packaging/build-pkg.sh 0.1.0
```

The script produces `patch-engine-0.1.0.pkg` with:

| Path on the Mac | What |
| --- | --- |
| `/usr/local/bin/patch-engine` | The CLI and agent |
| `/usr/local/libexec/patch-engine-helper` | The root helper |
| `/Library/LaunchDaemons/com.helloworldpc.patch-engine.helper.plist` | Helper daemon, `RunAtLoad` |
| `/Library/LaunchAgents/com.helloworldpc.patch-engine.agent.plist` | Per-user `run` agent, at login and every 4 hours |

The pkg postinstall loads the helper with `launchctl bootstrap system`. The
agent is loaded by launchd at the next login; if the user is already logged in,
bootstrap it for that session with:

```sh
launchctl bootstrap gui/$(id -u) /Library/LaunchAgents/com.helloworldpc.patch-engine.agent.plist
```

The pkg does not install a catalog. A release build refuses an unsigned TOML
directory, so set `catalog_url` in the profile or pass `--catalog` to a signed
manifest.

## Managed profile

Domain: `com.helloworldpc.patch-engine`, read from
`/Library/Managed Preferences/com.helloworldpc.patch-engine.plist`.

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `deferrals` | integer | `3` | Deferrals allowed per update |
| `deadline_days` | integer | `5` | Days after the first prompt before the countdown |
| `countdown_minutes` | integer | `5` | Countdown length before a forced update |
| `quiet_hours_start` | integer 0–23 | `19` | Quiet-hours start (local time) |
| `quiet_hours_end` | integer 0–23 | `8` | Quiet-hours end (local time) |
| `allowed_apps` | array of strings | all | Catalog ids or names to manage |
| `catalog_url` | string | CLI default | Signed manifest URL used by `run` |

Example payload keys:

```xml
<key>deferrals</key><integer>2</integer>
<key>deadline_days</key><integer>7</integer>
<key>countdown_minutes</key><integer>3</integer>
<key>quiet_hours_start</key><integer>20</integer>
<key>quiet_hours_end</key><integer>7</integer>
<key>allowed_apps</key>
<array><string>slack</string><string>chrome</string></array>
<key>catalog_url</key>
<string>https://example.com/catalog.json</string>
```

`run` and `plan` use the profile policy and filter the catalog to
`allowed_apps`. `catalog_url` is used when `--catalog` is left at its default
`catalog` value. An explicitly passed `--catalog` wins.

## `status --json`

The agent writes `~/Library/Application Support/patch-engine/state.json`; the
`status --json` command reads it without network access and prints:

```json
{
  "engine_version": "0.1.0",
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
  "deferrals_left": 2,
  "last_error": null
}
```

## Extension Attributes

The scripts in `packaging/ea/` call `status --json` and extract one field:

| Script | EA value |
| --- | --- |
| `version.sh` | Engine version |
| `last-run.sh` | Last run Unix time, or `never` |
| `pending.sh` | Number of pending updates |
| `deferrals.sh` | Fewest deferrals left across pending updates |
| `last-error.sh` | Last run error, or `none` |

Upload each script as a Jamf Computer Extension Attribute. They use
`/usr/bin/plutil`, which is present on macOS, and fall back to a stable value
when the agent has not run yet.

## Signing and notarization

Set the identity and notary profile when building the pkg:

```sh
PATCH_ENGINE_INSTALLER_IDENTITY="Developer ID Installer: <Your Org> (<TEAMID>)" \
PATCH_ENGINE_NOTARY_PROFILE=<keychain-profile> \
packaging/build-pkg.sh 0.1.0
```

The script calls `productsign`, `notarytool submit --wait` and `stapler staple`.
Sign the engine and helper with the Developer ID Application certificate before
building the pkg, as described in the
[security model](security-model.md#signing-and-notarization).

## Trying it from Jamf Pro

1. Upload the signed pkg under **Settings > Computer management > Packages**.
2. Create a policy that installs it, scoped to a test group.
3. Deliver the profile in the same policy or a separate configuration profile.
4. Add a second policy with **Files and Processes > Execute Command**:
   `/usr/local/bin/patch-engine status --json`.
5. Check the EA values after an inventory update.

## Known limits

- The root helper still needs the #16 real `sudo` end-to-end validation before
  a production fleet trusts the install path.
- The profile is read from the managed preferences path; local
  `defaults write` testing is not supported.
- File logging and per-app `status` history are not implemented yet.
