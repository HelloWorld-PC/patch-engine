---
title: Release key ceremony
description: Generate, store and use a separate release catalog key so production builds never trust the committed development key.
---

The committed `catalog/catalog.pub` is a **development key**. A production release must embed a separate release public key, and the catalog served to those clients must be signed by the matching release private key.

This page is the ceremony. It is deliberately manual: the release private key should never live in the repository or in a pull-request-controlled workflow.

## What you need

- An offline Mac, a hardware token or an access-controlled secret store.
- The release public key (hex) for the repository variable `PATCH_ENGINE_CATALOG_PUBKEY`.
- A published URL for the release-signed catalog, used as the profile `catalog_url`.

## 1. Generate the key pair

On the offline Mac, from a checkout of the tag you are about to release:

```sh
scripts/release-keygen.sh ~/release-key
```

This writes `catalog.key` (mode `0600`) and `catalog.pub` in a `0700` directory. The script refuses to overwrite an existing pair.

Store `catalog.key` in the secret manager or on encrypted offline media. Record the public key. Never commit either file.

## 2. Set the release public key

Set the repository variable `PATCH_ENGINE_CATALOG_PUBKEY` to the public key hex. The release workflow embeds it in the binary:

```sh
gh variable set PATCH_ENGINE_CATALOG_PUBKEY \
  --repo HelloWorld-PC/patch-engine \
  --body "$(cat ~/release-key/catalog.pub)"
```

Verify a release build trusts it:

```sh
PATCH_ENGINE_CATALOG_PUBKEY="$(cat ~/release-key/catalog.pub)" \
  cargo build --release -p patch-engine -p patch-engine-helper
patch-engine catalog verify release-catalog.json --key ~/release-key/catalog.pub
```

Do **not** set the variable to the committed development key. `scripts/release-build.sh` refuses a build whose value includes that key.

## 3. Sign the release catalog

After the release tag exists, sign a copy of the catalog with the release key:

```sh
scripts/release-catalog-sign.sh \
  ~/release-key/catalog.key \
  ~/release-key/catalog.pub \
  dist/catalog.json
```

The script builds `dist/catalog.json`, verifies it against the release public key and prints its SHA-256. The committed `catalog/catalog.json` stays the development catalog; the release copy is separate.

Publish `dist/catalog.json` at the `catalog_url` your managed profile uses. The daily refresh keeps producing the development catalog; release clients use the release-signed URL.

### Protected CI option

If you can accept the release private key in an audited CI environment, use the `sign release catalog` workflow instead of the offline command:

1. Create a GitHub environment named `release-catalog` with **required reviewers**.
2. Add the private key as an **environment secret** named `RELEASE_CATALOG_KEY` (the hex value, no newline).
3. Keep `PATCH_ENGINE_CATALOG_PUBKEY` as the repository variable with the matching public key.
4. Run **Actions → sign release catalog → Run workflow** with an existing `vX.Y.Z` tag.

The workflow:

- only runs from `workflow_dispatch`; it cannot run from a pull request,
- requires the protected environment approval,
- fails if the key or public key is missing — it never falls back to the development key,
- verifies the signed manifest against the release public key,
- uploads `catalog.json` and `catalog.pub` to the release with `--clobber`,
- writes the SHA-256 to the step summary.

Trade-off: the key is online and access is audited. The offline path above remains available and is the better choice for a team that will not put the key in CI.

### A stable URL on the release

The simplest stable URL is a release asset:

```sh
gh release upload vX.Y.Z dist/catalog.json ~/release-key/catalog.pub \
  --repo HelloWorld-PC/patch-engine
```

Then set the profile `catalog_url` to:

```text
https://github.com/HelloWorld-PC/patch-engine/releases/latest/download/catalog.json
```

`latest` always points at the newest release, and the asset is the release-signed manifest.

## 4. Verify end to end

On a test Mac with the release binary:

```sh
patch-engine check --catalog https://example.com/catalog.json
```

A catalog signed by the development key must fail:

```text
catalog signature does not match any trusted key
```

## Custody options

| Option | Fits | Trade-off |
| --- | --- | --- |
| Offline Mac + encrypted media | small teams, infrequent releases | a manual step each release |
| Hardware token or HSM | regulated fleets | tooling and ceremony overhead |
| Secret manager + protected CI environment | frequent releases | the key is online, but access is audited; use the `sign release catalog` workflow |

The rule is the same in every option: the private key never enters the repository and never appears in a pull request.

## Rotation

Use the overlap described in [Catalog trust](/patch-engine/concepts/catalog-trust/#rotation): embed A and B, sign with B, ship N+1, then drop A in N+2. `PATCH_ENGINE_CATALOG_PUBKEY` accepts multiple keys separated by commas or newlines.

## Checklist

- [ ] Release key pair generated offline; private key stored; public key recorded.
- [ ] `PATCH_ENGINE_CATALOG_PUBKEY` set to the release public key, not the development key.
- [ ] Release catalog signed with the release key and published at `catalog_url`.
- [ ] A release binary accepts the release catalog and rejects the development-signed one.
- [ ] Rotation plan documented before the first production release.

## Next

- [Catalog trust](/patch-engine/concepts/catalog-trust/) for the model.
- [Catalog signing](/patch-engine/guides/signing/) for the commands.
- [Catalog refresh](/patch-engine/guides/catalog-refresh/) for the daily development catalog.
