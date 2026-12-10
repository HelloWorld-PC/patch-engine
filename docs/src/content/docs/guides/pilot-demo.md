---
title: Pilot demo
description: "A safe ten-minute evaluation flow: signed catalog, JSON output, user-mode install and status."
---

A repeatable demo for a fleet evaluation. It is read-only until the optional install and needs no root.

## Before you start

- The release binary from [GitHub Releases](https://github.com/HelloWorld-PC/patch-engine/releases) (it embeds the release catalog key).
- A Mac with the release catalog reachable.
- Nothing in `/Applications` is touched; installs go to `~/Applications`.

```sh
TAG=v0.1.8
mkdir -p /tmp/pe-demo && cd /tmp/pe-demo
curl -LO "https://github.com/HelloWorld-PC/patch-engine/releases/download/${TAG}/patch-engine-${TAG}-macos-universal.tar.gz"
tar xzf "patch-engine-${TAG}-macos-universal.tar.gz"
```

The script `scripts/pilot-demo.sh` runs the same flow:

```sh
BIN=/tmp/pe-demo/patch-engine scripts/pilot-demo.sh
```

## 1. Environment

```sh
./patch-engine doctor
```

Show the table. The expected warnings on a fresh Mac are swiftDialog, the helper and the unsigned release identifier; there should be **0 fail**.

## 2. Signed catalog and check

```sh
./patch-engine check \
  --catalog https://github.com/HelloWorld-PC/patch-engine/releases/latest/download/catalog.json \
  --json
```

Point out:

- the release URL loads a 15-app signed manifest,
- the summary (`update`, `not_installed`, `up_to_date`, `error`),
- no network calls beyond the catalog and vendor version endpoints.

## 3. Machine-readable plan

```sh
./patch-engine plan --app firefox --json \
  --catalog https://github.com/HelloWorld-PC/patch-engine/releases/latest/download/catalog.json
```

Point out the per-app action (`install_silently`, `prompt`, `deferred`, `skip_quiet_hours`, `countdown`), the policy block and the console user.

## 4. Dry-run install

```sh
./patch-engine install firefox --user-mode --dry-run \
  --catalog https://github.com/HelloWorld-PC/patch-engine/releases/latest/download/catalog.json
```

Show the download URL, installer type, Team ID, staging path and `~/Applications` destination. Nothing is downloaded.

## 5. Optional real install

```sh
./patch-engine install firefox --user-mode \
  --catalog https://github.com/HelloWorld-PC/patch-engine/releases/latest/download/catalog.json
```

This installs Firefox into `~/Applications`, verifies the signature and Team ID, and never asks for root. Then:

```sh
./patch-engine check --user-mode \
  --catalog https://github.com/HelloWorld-PC/patch-engine/releases/latest/download/catalog.json | grep -i firefox
```

## 6. State and history

```sh
./patch-engine status --json
```

Show `pending_updates`, `recent_runs` and the bounded history. This is the same file the Jamf Extension Attributes read.

## 7. Trust proof

If you have the development catalog, show that a release binary rejects it:

```sh
./patch-engine check --catalog /path/to/development/catalog/catalog.json
```

Expected: `catalog signature does not match any trusted key`.

Then show the release catalog is accepted:

```sh
./patch-engine check \
  --catalog https://github.com/HelloWorld-PC/patch-engine/releases/latest/download/catalog.json
```

## Checklist

- [ ] `doctor` has 0 fail.
- [ ] `check --json` loads the signed catalog.
- [ ] `plan --json` shows a per-app action and policy.
- [ ] `install --dry-run` shows a dmg and Team ID, and changes nothing.
- [ ] Optional install lands in `~/Applications`, no root.
- [ ] `status --json` shows the state and history.
- [ ] A dev-signed catalog is rejected; the release catalog is accepted.

## Next

- [Jamf Now setup](/patch-engine/guides/jamf-now/) for the managed profile.
- [No-root mode](/patch-engine/guides/no-root/) for the helper-free path.
- [Data boundary](/patch-engine/concepts/data-boundary/) for the network story.
- [Status JSON](/patch-engine/reference/status-json/) for the EA shape.
