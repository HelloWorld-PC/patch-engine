---
title: Catalog trust
description: "The development key, the release key, the signed manifest, rotation and the CI gates that protect the catalog."
---

The catalog is the trust root. If an attacker can change an entry, they can point an update at their own installer. patch-engine handles that with Ed25519 signatures and a small number of explicit trust decisions.

## The manifest

The source of truth is one TOML file per app in `catalog/`. `catalog build` compiles them into one JSON document:

```json
{
  "schema_version": 1,
  "apps": [ /* sorted by id */ ]
}
```

`catalog build --key <private-key>` signs the canonical JSON with Ed25519 and writes `{ "manifest": …, "signature": "…" }`. `catalog verify --key <public-key>` checks the signature, the schema version and the entry validation.

A release build verifies the manifest before it uses a single entry. A TOML directory is a development convenience only.

## The development key

The repo commits:

- `catalog/catalog.pub` — the development public key
- `catalog/catalog.json` — the signed development catalog

The matching private key lives outside the repo at `~/.config/patch-engine/catalog/catalog.key`. It is used for local builds, `scripts/resign-catalog.sh` and the daily refresh job.

:::caution[Do not ship the development key]
A release must not embed `catalog/catalog.pub` as its trust root. `scripts/release-build.sh` refuses to build when `PATCH_ENGINE_CATALOG_PUBKEY` contains the development key. The protected release key ceremony is still open; see [Security model](/patch-engine/concepts/security-model/#not-yet-implemented).
:::

## The release key

The intended production setup is the [release key ceremony](/patch-engine/guides/release-key/):

1. Generate a separate release key pair offline.
2. Store the private key in the organisation's secret manager.
3. Put the public key in `vars.PATCH_ENGINE_CATALOG_PUBKEY`.
4. Sign the release catalog with the release key.
5. Keep the development key for local work only.

`PATCH_ENGINE_CATALOG_PUBKEY` accepts multiple hex keys separated by commas or newlines. A manifest is accepted if **any** trusted key verifies it, which is what makes rotation possible.

## Rotation

Rotation uses an overlap release so existing clients are not stranded:

1. Generate key B and store it.
2. Publish release N+1 with `PATCH_ENGINE_CATALOG_PUBKEY=A,B`.
3. Sign the catalog with B and publish it. Clients on N+1 accept it; clients on N cannot until they receive N+1.
4. Publish release N+2 with `PATCH_ENGINE_CATALOG_PUBKEY=B`.
5. Retire key A after the fleet is on N+1 or later.

The `release-catalog` CI job covers the multi-key path: a catalog signed with either throwaway key passes, and a catalog signed with an untrusted or development key is refused.

## Per-environment catalogs

A managed profile can carry a `catalog_public_key`. The control plane uses it to
publish a per-environment catalog signed with that organization's key, containing
the approved versions for that environment. The agent trusts the profile key in
addition to the embedded release key, so the upstream catalog and the
environment catalog both verify.

The private key never leaves the control plane. The public key is delivered
inside the root-owned Jamf profile, the same trust boundary as the rest of the
managed policy.

## CI gates

| Gate | What it checks |
| --- | --- |
| `catalog drift` | The committed `catalog.json` matches the TOML entries |
| `release-catalog` | A signed catalog is accepted, and a tampered or untrusted one is refused |
| `catalog verify` | Signature, schema version and entry validation |
| `catalog refresh` | The daily job rebuilds and re-signs the live catalog |

## The daily refresh

The refresh workflow updates Python, Node and Cursor, signs with `CATALOG_SIGNING_KEY`, opens or updates a review PR, and runs a live catalog check. The private key never leaves the repository secret. See [Catalog refresh](/patch-engine/guides/catalog-refresh/).

## Next

- [Catalog signing](/patch-engine/guides/signing/) for the commands.
- [Catalog format](/patch-engine/reference/catalog-format/) for the fields.
- [Security model](/patch-engine/concepts/security-model/) for the privilege boundary.
