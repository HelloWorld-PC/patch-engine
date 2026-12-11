---
title: Jamf deployment
description: "Build the pkg, load the launchd jobs, deliver the managed profile and collect Extension Attributes."
---

:::note[Using Jamf Now?]
Jamf Now uses **Blueprints** and custom profiles, not Jamf Pro's Configuration Profiles. See [Jamf Now setup](/patch-engine/guides/jamf-now/).
:::


This page covers the packaging path: pkg layout, launchd jobs, the managed profile, Extension Attributes and signing.

## Build the pkg

Run from the repo root on a Mac:

```sh
cargo build --release -p patch-engine -p patch-engine-helper
packaging/build-pkg.sh 0.2.0
```

The script produces `patch-engine-0.2.0.pkg` with:

| Path on the Mac | What |
| --- | --- |
| `/usr/local/bin/patch-engine` | The CLI and agent |
| `/usr/local/libexec/patch-engine-helper` | The root helper |
| `/Library/LaunchDaemons/com.helloworldpc.patch-engine.helper.plist` | Helper daemon, `RunAtLoad` |
| `/Library/LaunchAgents/com.helloworldpc.patch-engine.agent.plist` | Per-user `run` agent, at login and every 4 hours |

The pkg postinstall loads the helper with `launchctl bootstrap system`. The agent is loaded by launchd at the next login; if the user is already logged in, bootstrap it for that session with:

```sh
launchctl bootstrap gui/$(id -u) /Library/LaunchAgents/com.helloworldpc.patch-engine.agent.plist
```

The pkg does not install a catalog. A release build refuses an unsigned TOML directory, so set `catalog_url` in the profile or pass `--catalog` to a signed manifest.

## Managed profile

Domain: `com.helloworldpc.patch-engine`, read from `/Library/Managed Preferences/com.helloworldpc.patch-engine.plist`.

The profile carries the policy, the allowed apps and the catalog URL. The full key list is in [Managed profile](/patch-engine/guides/profile/).

## `status --json`

The agent writes `~/Library/Application Support/patch-engine/state.json`; `status --json` reads it without network access. The shape is documented in [Status JSON](/patch-engine/reference/status-json/).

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

Upload each script as a Jamf Computer Extension Attribute. They use `/usr/bin/plutil`, which is present on macOS, and fall back to a stable value when the agent has not run yet.

## Signing and notarization

Set the identity and notary profile when building the pkg:

```sh
PATCH_ENGINE_INSTALLER_IDENTITY="Developer ID Installer: <Your Org> (<TEAMID>)" \
PATCH_ENGINE_NOTARY_PROFILE=<keychain-profile> \
packaging/build-pkg.sh 0.2.0
```

The script calls `productsign`, `notarytool submit --wait` and `stapler staple`. Sign the engine and helper with the Developer ID Application certificate before building the pkg, as described in the [security model](/patch-engine/concepts/security-model/#signing-and-notarization).

:::caution[Not wired into CI yet]
The release workflow publishes signed, checksummed archives, but it does not run `packaging/build-pkg.sh` with a notarized pkg. The pkg signing path is documented and supported locally; the CI pkg is still on the roadmap.
:::

## Upgrade

The pkg is an in-place upgrade. It replaces the binaries and plists, and the postinstall boots the helper out before bootstrapping it again, so there is no double-load. State and logs are untouched.

1. Build and sign the new pkg.
2. Upload it to Jamf and point the policy at the new version.
3. Run the policy on a test Mac.
4. Confirm the version, the daemon and the preserved deferrals:

```sh
/usr/local/bin/patch-engine --version
launchctl print system/com.helloworldpc.patch-engine.helper
/usr/local/bin/patch-engine status --json
```

## Uninstall

`packaging/uninstall.sh` returns a Mac to its pre-install state. It must run as root; `--dry-run` works without root.

```sh
sudo packaging/uninstall.sh --dry-run
sudo packaging/uninstall.sh
sudo packaging/uninstall.sh --keep-state --keep-logs --keep-profile
```

It boots out the helper daemon and the console user's agent, removes `/usr/local/bin/patch-engine`, `/usr/local/libexec/patch-engine-helper` and both plists, and removes the console user's state, logs and the local managed profile unless the matching `--keep-*` flag is set.

| Data | Default | Keep with |
| --- | --- | --- |
| `~/Library/Application Support/patch-engine/` | removed | `--keep-state` |
| `~/Library/Logs/patch-engine/` | removed | `--keep-logs` |
| `/Library/Managed Preferences/com.helloworldpc.patch-engine.plist` | removed | `--keep-profile` |

For a Jamf uninstall policy, upload the script and run it from **Files and Processes > Execute Command** as root. If the profile is still scoped to the Mac, Jamf delivers it again; remove it from the configuration profile scope separately.

The script removes user data for the user at the console. If nobody is logged in it cannot resolve a home directory and leaves state and logs in place; log in as the user and run it again, or remove those directories manually.

## Trying it from Jamf Pro

1. Upload the signed pkg under **Settings > Computer management > Packages**.
2. Create a policy that installs it, scoped to a test group.
3. Deliver the profile in the same policy or a separate configuration profile.
4. Add a second policy with **Files and Processes > Execute Command**: `/usr/local/bin/patch-engine status --json`.
5. Check the EA values after an inventory update.

## Known limits

- The root helper still needs the `#16` real `sudo` end-to-end validation before a production fleet trusts the install path.
- The profile is read from the managed preferences path; local `defaults write` testing is not supported.
- Per-app outcomes are in `status --json` (`app_history`); file logging is not implemented yet.
- The two-Mac Jamf pilot (`#21`) and the 48-hour unattended run are still open.

## Next

- [Managed profile](/patch-engine/guides/profile/) for every key.
- [Status JSON](/patch-engine/reference/status-json/) for the EA shape.
- [Troubleshooting](/patch-engine/troubleshooting/) when the helper or EA is empty.
