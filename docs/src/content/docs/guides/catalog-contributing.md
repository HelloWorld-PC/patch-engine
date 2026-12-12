---
title: Contributing a catalog entry
description: "How to add, verify and deprecate an app in the signed catalog."
---

# Contributing a catalog entry

One app is one TOML file in `catalog/`. The id is the file stem.

## Add an entry

```toml
id = "slack"
name = "Slack"
bundle_id = "com.tinyspeck.slackmacgap"
install_path = "/Applications/Slack.app"
installer_type = "pkg"
expected_team_id = "BQR82RBBHL"
blocking_processes = ["Slack"]
min_os = "13.0"

[download_url]
universal = "https://downloads.slack-edge.com/mac_releases/Slack.pkg"

[version_source]
type = "vendor_json"
url = "https://downloads.slack-edge.com/mac_releases/latest-mac.yml"
json_pointer = "/version"
```

## Verify before opening a PR

```bash
patch-engine catalog lint catalog
patch-engine catalog build catalog --out /tmp/catalog.json
patch-engine catalog verify /tmp/catalog.json --key catalog/catalog.pub
patch-engine catalog export --format markdown
```

`catalog lint` reports warnings for entries that are valid but weakly pinned.
Errors block the build.

## Review rules

- the URL must serve the artifact without a login
- `expected_team_id` must match the signed app
- `bundle_id` must match the app bundle
- `install_path` must be under `/Applications` unless the app is a CLI tool
- `min_os` is the oldest macOS the current artifact supports
- blocked and managed apps keep their entry, but must not be installed

## Deprecation

- removing an app takes a deprecation note in the changelog first
- the entry stays for two minor releases with `install_mode = "unsupported"`
- after that it is removed and the removal is listed in the changelog
- a rename keeps the old id as an alias in the control plane until the next major
