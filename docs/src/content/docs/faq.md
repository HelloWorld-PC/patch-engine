---
title: FAQ
description: "Common questions about root, Jamf, catalogs, offline use, privacy and scope."
---

## Does patch-engine need root?

No. The engine runs as the user. Only `patch-engine-helper` runs as root, and only for installs into `/Applications` or pkg installers. `--user-mode` needs no helper at all.

## Does it require Jamf?

No. Jamf is the recommended delivery path, but the binary works on a single Mac with a signed catalog. The managed profile is optional; without it, the built-in defaults apply.

## Why is Safari not in the catalog?

Safari updates with macOS. Forcing a separate Safari update is not supported by Apple and would fight the OS.

## Does it manage Homebrew or nvm installs?

No. The Python and Node entries target the upstream python.org and nodejs.org pkg layouts. A Homebrew Python or an nvm Node is a different install; the catalog reports it as not installed rather than overwriting it.

## What happens if nobody is logged in?

`run` installs pending updates silently. There is no prompt because there is no one to prompt. A LaunchAgent needs a logged-in Aqua session; the pkg also installs a LaunchDaemon for the helper.

## Does it phone home?

The engine contacts the vendor version endpoints declared in the catalog and the catalog URL. It does not send telemetry to HelloWorld PC. `status --json` never contacts the network.

## Can it run offline?

`check`, `plan` and `run` need the version endpoints and the artifact downloads unless the app is already up to date. `status --json` is fully offline, which is why the Jamf Extension Attributes use it.

## What data leaves the Mac?

The version requests themselves, plus whatever a vendor's endpoint normally sees (IP address, user agent). There is no separate patch-engine service.

## Why does a pkg app show as "not installed" in user mode?

Pkg installers need the root helper. User mode downloads and verifies them, then reports that they need the helper instead of faking an install, with the next step: run without `--user-mode`. `run` records it and retries when the helper is available. `uv` and `fnm` user-level Python/Node managers are out of scope for the PoC.

## How do I add an app?

Add a TOML entry under `catalog/`, rebuild and sign the manifest, and open a PR. [Catalog format](/patch-engine/reference/catalog-format/) has every field, and [Catalog signing](/patch-engine/guides/signing/) has the commands.

## Can I pin a version?

Set `version_source` to `fixed_url` and point it at a versioned artifact. Most entries use a moving vendor endpoint on purpose, so the catalog stays current without a release.

## Is the release signed?

The archive has a checksum, a cosign keyless signature and build provenance. It does **not** have a Developer ID signature or a notarized pkg yet. [Verify a release](/patch-engine/getting-started/verify/) and [Security model](/patch-engine/concepts/security-model/) cover the difference.

## Does it work on Linux or Windows?

The core is OS-agnostic, but the supported adapter today is macOS. Windows and Linux would need their own adapters for installed-version lookup, signature checks and installers.

## How do I report a security issue?

Use GitHub's [private vulnerability reporting](https://github.com/HelloWorld-PC/patch-engine/security/advisories/new). Do not open a public issue.
