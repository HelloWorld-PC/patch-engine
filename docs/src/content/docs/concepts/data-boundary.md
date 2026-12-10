---
title: Data boundary
description: Every network request patch-engine makes, and what it never sends.
---

patch-engine has no backend, no account and no control plane. Every request it makes is declared by the catalog or configured by the profile.

## Every outbound request

| Request | When | Destination |
| --- | --- | --- |
| Catalog manifest | `check`, `plan`, `run`, `install`, `doctor` load the catalog | The `--catalog` URL, or the profile `catalog_url`, or a local file/directory |
| Latest version | Once per app per `check`/`plan`/`run` | The app's `version_source` URL (`vendor_json`, `sparkle_feed`, `redirect_header`) |
| Artifact download | When an install actually runs | The app's `download_url` |

`fixed_url` version sources do not make a request; the version is parsed from the URL.

There is nothing else. No telemetry, analytics, crash reporting, licence check, update ping, account sync or vendor control plane.

## What is sent

A standard HTTPS request to the catalog or vendor host:

- the host and path from the catalog,
- the user agent `patch-engine/<version>`,
- normal HTTP headers and the source IP.

It does **not** send the app inventory, installed versions, user name, hostname, serial number, state file or a device identifier. The vendor sees the request it would see from a browser or its own updater.

## What stays local

- Catalog signature verification.
- The state file, deferrals and history.
- The managed profile from `/Library/Managed Preferences`.
- The helper Unix socket at `/var/run/patch-engine/helper.sock`; the helper never listens on the network.
- Logs under `~/Library/Logs/patch-engine/`.
- `status --json` reads the state file only.

## TLS and proxies

The engine uses the macOS trust store through native root certificates. A TLS-inspecting proxy sees the request; install its root CA in the System keychain so `check` can reach vendor endpoints.

## The catalog is the allowlist

If an entry is not in the signed catalog, the engine cannot contact it. An empty or restricted catalog means no vendor requests. The profile `allowed_apps` list narrows the check/run set further.

The daily catalog refresh runs in GitHub Actions, not on the fleet. The Mac only contacts the catalog URL and the vendor endpoints in the manifest.

## How to verify

```sh
patch-engine catalog verify catalog/catalog.json --key catalog/catalog.pub
patch-engine plan --verbose
```

`plan` is read-only and prints the catalog it loaded. Use a network monitor or a proxy to observe the requests; they should match the table above.

## Next

- [Security model](/patch-engine/concepts/security-model/) for the privilege boundary.
- [Catalog trust](/patch-engine/concepts/catalog-trust/) for the signed catalog.
- [No-root mode](/patch-engine/guides/no-root/) for the helper-free path.
