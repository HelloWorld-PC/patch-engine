---
title: Managed profile
description: "Every key in the com.helloworldpc.patch-engine configuration profile, with an example payload."
---

Domain: `com.helloworldpc.patch-engine`, read from `/Library/Managed Preferences/com.helloworldpc.patch-engine.plist`.

The profile is optional. Missing keys keep their defaults.

## Keys

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `deferrals` | integer | `3` | Deferrals allowed per update |
| `deadline_days` | integer | `5` | Days after the first prompt before the countdown |
| `countdown_minutes` | integer | `5` | Countdown length before a forced update |
| `quiet_hours_start` | integer 0–23 | `19` | Quiet-hours start (local time) |
| `quiet_hours_end` | integer 0–23 | `8` | Quiet-hours end (local time) |
| `allowed_apps` | array of strings | all | Catalog ids or names to manage |
| `catalog_url` | string | CLI default | Signed manifest URL used by `run` |

`allowed_apps` matches ids or display names, case-insensitively. `catalog_url` is used only when `--catalog` is omitted; an explicitly passed `--catalog` wins.

## Example payload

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

As a `.mobileconfig`, wrap the keys in a `PayloadContent` dictionary with `PayloadType` `com.helloworldpc.patch-engine` and a unique `PayloadIdentifier`.

## How precedence works

1. Command-line flags (`--catalog`) win over the profile.
2. The profile wins over built-in defaults.
3. A missing profile means all defaults.

`run` and `plan` apply the policy and filter the catalog to `allowed_apps`. `check`, `install` and `status` read the catalog but do not apply the prompt policy.

## Deploying with Jamf

1. Create a **Configuration Profile** with a custom payload for `com.helloworldpc.patch-engine`.
2. Scope it to the same computers as the pkg policy.
3. Deliver the catalog at `catalog_url`, or let the pkg include a signed manifest.
4. Run `patch-engine plan` once on a test Mac to confirm the profile is visible.

:::note[Local testing]
The profile is read from the managed preferences path only. `defaults write` is not supported; use a real MDM profile or pass the flags explicitly for a local test.
:::

## Next

- [Deferrals and policy](/patch-engine/concepts/policy/) for what the values do.
- [Jamf deployment](/patch-engine/guides/jamf/) for the pkg and Extension Attributes.
- [CLI](/patch-engine/reference/cli/) for the flags that override the profile.
