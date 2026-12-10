---
title: Catalog coverage
description: How an IT app matrix maps to patch-engine classes, and how to add apps without overpromising.
---

A fleet app matrix has more than "approved" and "not approved". patch-engine models each row as one of a small number of classes. The public catalog is a reference; the real matrix belongs in a private coverage file.

## Classes

| Class | Behaviour |
| --- | --- |
| **managed** | Install and update from a catalog entry. |
| **update_only** | Update only when the app is already installed; never install it on a clean Mac. |
| **mdm / app_store / softwareupdate** | Managed elsewhere. Report the manager; never install or update. |
| **external** | Homebrew/npm/CLI or a vendor with no stable installer. A pkg entry is used only where a real vendor pkg exists; otherwise out of scope. |
| **internal** | A private app in a private catalog. |
| **blocked** | The profile `blocked_apps` list makes the engine refuse, even if the catalog has an entry. MDM policy remains the primary block. |
| **unsupported** | Safari extensions, licensed Creative Cloud, system extensions and anything that needs MDM approval or a licence to install. |

The first two are catalog data. The rest are policy or an explicit "not our job" declaration.

## The private coverage matrix

Keep the real matrix outside the public repository. A CSV with these columns works:

```text
app,group,class,catalog_id,install_mode,managed_by,team_id,source,notes
```

- `group` — the IT matrix section (open, engineering, restricted, pilot, installed-only, disabled, blocked).
- `class` — one of the classes above.
- `catalog_id` — the id used in the catalog, if managed.
- `team_id` — the Apple Team ID, verified from the installed app.
- `source` — installer type and URL or vendor endpoint.
- `notes` — for example `ITW-829`, licence required, system extension.

The file is sensitive: keep it in the team vault, not in `docs/`.

## 1. Inventory the Mac

```sh
scripts/inventory-apps.sh > inventory.tsv
```

It lists installed app bundles with bundle id, version, Team ID and path. Use it to fill `team_id` and to see which matrix rows are present on a test Mac. It does not cover pkg-only tools or CLI installs; add those manually.

## 2. Classify every row

For each matrix row, decide:

- **managed** — stable vendor installer, version endpoint, Team ID, no licence gate.
- **update_only** — same, but must not be installed where absent.
- **mdm/app_store/softwareupdate** — Keynote/Numbers/Pages/Xcode, Office via VPP, Jamf Protect, Self Service+, Command Line Tools.
- **external** — Homebrew, npm/Salesforce CLI; a vendor pkg only where one exists.
- **internal** — the organisation's own app.
- **blocked** — the disabled/blocked list.
- **unsupported** — Safari extensions, Creative Cloud, system-extension agents that require MDM profiles.

## 3. Add a managed entry

An entry needs:

- bundle id and install path,
- Apple Team ID (verify with `codesign -dv --verbose=4`),
- installer type and a vendor URL,
- a version source (`vendor_json`, `sparkle_feed`, `redirect_header` or `fixed_url`),
- blocking processes and optional SHA-256.

Then sign the catalog and test on a Mac. See [Catalog format](/patch-engine/reference/catalog-format/) and [Private catalog](/patch-engine/guides/private-catalog/).

## 4. Apply the policy

- `allowed_apps` scopes a blueprint/team.
- `blocked_apps` refuses disabled/blocked apps in `check`, `plan`, `run` and `install`.
- `install_mode = update_only` handles "allowed only where installed": an absent app is reported and skipped, never installed.
- `managed_by` reports MDM, App Store and softwareupdate apps without trying to install or update them.
- Per-app overrides tune deferrals/deadlines per app (ticket #75).

Device/team scoping itself stays in Jamf smart groups and blueprints; the engine enforces the app-level policy.

## What patch-engine will not do

- Install App Store/VPP apps or Safari extensions.
- Activate or license Adobe/Creative Cloud or other licensed software.
- Approve system extensions or MDM profiles.
- Replace Homebrew or npm.
- Install an app that needs an authenticated vendor download without a reachable URL.

Being explicit about these is part of outperforming a restrictive service: the product does one job well and does not pretend to do the rest.

## Next

- [Private catalog](/patch-engine/guides/private-catalog/) for internal apps.
- [Jamf Now setup](/patch-engine/guides/jamf-now/) for the managed profile.
- [Data boundary](/patch-engine/concepts/data-boundary/) for the network story.
- [Catalog format](/patch-engine/reference/catalog-format/) for the fields.
