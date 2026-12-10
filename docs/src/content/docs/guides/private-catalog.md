---
title: Private catalog
description: Run patch-engine against your own apps and your own signed catalog URL.
---

The reference catalog is a starting point. A fleet can own its catalog: add internal apps, pin versions, sign with its own key and host the manifest at its own URL.

## The trust-root rule

A binary only accepts a catalog signed by a key it embeds. That has one important consequence:

- The public GitHub release embeds the upstream release key, so it accepts only the upstream-signed catalog.
- A private catalog signed with **your** key needs a binary built with **your** public key:

```sh
PATCH_ENGINE_CATALOG_PUBKEY="$(cat private.pub)" \
  cargo build --release -p patch-engine -p patch-engine-helper
```

A `cargo install` build has no embedded key and can use `--catalog-key private.pub`, but a fleet binary should embed the key.

## 1. Copy the catalog

```sh
git clone https://github.com/HelloWorld-PC/patch-engine
cp -R patch-engine/catalog ./private-catalog
```

Remove the entries you do not manage and add your own TOML files. [Catalog format](/patch-engine/reference/catalog-format/) has every field.

## 2. Generate a catalog key

```sh
patch-engine catalog keygen --out private-keys
```

Keep `private-keys/catalog.key` offline or in your secret manager. The public key is `private-keys/catalog.pub`.

## 3. Sign and verify

```sh
patch-engine catalog build private-catalog \
  --out private-catalog.json \
  --key private-keys/catalog.key

patch-engine catalog verify private-catalog.json \
  --key private-keys/catalog.pub
```

`catalog build` validates every entry before signing.

## 4. Host it

Publish `private-catalog.json` over HTTPS, for example on your own web server, an object store or a release asset. Set the profile:

```xml
<key>catalog_url</key>
<string>https://example.com/private-catalog.json</string>
```

The engine uses it when `--catalog` is omitted. You can also pass it explicitly:

```sh
patch-engine check --catalog https://example.com/private-catalog.json
```

## 5. Pin versions when needed

A moving vendor target uses `redirect_header`, `sparkle_feed` or `vendor_json`. To pin an exact build, use `fixed_url`:

```toml
[download_url]
universal = "https://example.com/App-1.2.3.dmg"

[version_source]
type = "fixed_url"
url = "https://example.com/App-1.2.3.dmg"
```

`fixed_url` does not fetch; it reads the version from the URL, so `check` stays fast and offline for that entry.

## 6. Restrict the fleet view

Use the profile `allowed_apps` list to expose only the apps a group should see:

```xml
<key>allowed_apps</key>
<array><string>slack</string><string>chrome</string></array>
```

`run --app` and `plan --app` scope a single test without changing the profile.

## 7. Rotate the catalog key

Use the overlap in [Catalog trust](/patch-engine/concepts/catalog-trust/#rotation): embed A and B, sign with B, ship the new binary, then drop A. The release key ceremony applies to a private catalog too; see [Release key ceremony](/patch-engine/guides/release-key/).

## Next

- [Catalog signing](/patch-engine/guides/signing/) for the commands.
- [Catalog format](/patch-engine/reference/catalog-format/) for the fields.
- [Deferrals and policy](/patch-engine/concepts/policy/) for the profile.
- [Data boundary](/patch-engine/concepts/data-boundary/) for what the catalog can contact.
