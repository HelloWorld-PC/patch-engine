# Catalog format

The catalog is a directory with one TOML file per app, for example
`catalog/slack.toml`. The engine compiles the directory into one JSON manifest
and signs it with Ed25519. A release build refuses an unsigned or tampered
manifest.

## Example

```toml
id = "slack"
name = "Slack"
bundle_id = "com.tinyspeck.slackmacgap"
install_path = "/Applications/Slack.app"
installer_type = "pkg"
expected_team_id = "BQR82RBBHL"
blocking_processes = ["Slack"]
min_os = "15.0"

[download_url]
universal = "https://slack.com/api/desktop.latestRelease?redirect=1&variant=pkg&arch=universal"

[version_source]
type = "vendor_json"
url = "https://slack.com/api/desktop.latestRelease?arch=universal&variant=pkg"
json_pointer = "/version"
```

## Fields

| Field | Required | Meaning |
| --- | --- | --- |
| `id` | yes | Stable identifier, unique in the catalog |
| `name` | yes | Display name |
| `bundle_id` | yes | The app's bundle identifier |
| `install_path` | yes | Absolute path to the `.app`, normally under `/Applications`; must not contain `..` |
| `installer_type` | yes | One of `dmg`, `pkg`, `zip`, `pkg_in_dmg` |
| `expected_team_id` | yes | Apple Team ID the app must be signed with |
| `installed_version_key` | no | `short` (default), `bundle`, `node`, `python` or `java`; see [Installed version](#installed-version) |
| `sha256` | no | Expected SHA-256 of the downloaded file, 64 hex characters |
| `blocking_processes` | no | Process names that must be quit before installing |
| `min_os` | no | Minimum macOS version, for example `15.0` (parsed now; enforced in a later phase) |
| `download_url` | yes | At least one of `arm64`, `x86_64`, `universal` |
| `version_source` | yes | Where the latest version comes from |

`dmg` and `zip` installers work in user mode and copy into `~/Applications`.
User mode only maps `install_path` values under `/Applications/`, and fails
closed if `HOME` is unset. `pkg` and `pkg_in_dmg` install through the root
helper; the helper copies the verified artifact into its root-owned staging
path and re-verifies it there. When `sha256` is set, a download that does not
match is refused.

Google Drive and Gemini use the Omaha update endpoint with an arm64/macOS 26
request body. Drive is universal, so that version applies across the fleet.
Gemini is Apple-silicon-only and intentionally has no `x86_64` URL.

`download_url` is a table:

```toml
[download_url]
arm64 = "https://example.com/App-arm64.dmg"
x86_64 = "https://example.com/App-x64.dmg"
universal = "https://example.com/App-universal.dmg"
```

Use `universal` when one file covers both architectures. The engine prefers an
exact architecture match and falls back to `universal`.

## Installed version

By default the engine reads `CFBundleShortVersionString` from
`Contents/Info.plist` and falls back to `CFBundleVersion` only when the short
version is missing. The `version_source` must resolve the same numbering scheme,
normally the short version; mixing a short version with a build number can make
an app look permanently up to date.

Some vendors do not follow that convention. Brave's installed
`CFBundleShortVersionString` is the Chromium-style `158.1.100.62`, while the
appcast's `shortVersionString` is the Brave-style `1.100.62.0`. Its bundle
`CFBundleVersion` (`200.62`) does match the appcast `sparkle:version`, so the
entry sets:

```toml
installed_version_key = "bundle"

[version_source]
type = "sparkle_feed"
url = "https://updates.bravesoftware.com/sparkle/Brave-Browser/stable-arm64/appcast.xml"
prefer_build_version = true
```

### Python and Node

The python.org and nodejs.org pkg layouts are not app bundles, so their catalog
entries use command probes:

```toml
# Python 3.14, installed side by side under the framework
install_path = "/Library/Frameworks/Python.framework/Versions/3.14/Resources/Python.app"
installed_version_key = "python"
```

`python` runs the framework's `Versions/3.x/bin/python3 --version` and falls
back to the `Python.app` plist. `node` runs `/usr/local/bin/node --version` and
accepts the `v` prefix:

```toml
install_path = "/usr/local"
installed_version_key = "node"
```

These entries are pkg-only. In `--user-mode` they are reported as needing the
helper; their installed versions are not mapped into the home directory.
The probes only inspect the catalog-managed paths: a Homebrew Python or an nvm
Node is a different install and is reported as not installed, not overwritten.
The root helper never executes these binaries while reporting an install; the
command probes run only in the engine-user context.

### Java

Java 25 LTS uses Eclipse Temurin. The Adoptium installer endpoint always points
at the current 25.0.x pkg, so no version is pinned in the catalog:

```toml
install_path = "/Library/Java/JavaVirtualMachines/temurin-25.jdk"
installed_version_key = "java"
expected_team_id = "JCDTMS22B4"

[download_url]
arm64 = "https://api.adoptium.net/v3/installer/latest/25/ga/mac/aarch64/jdk/hotspot/normal/eclipse"
x86_64 = "https://api.adoptium.net/v3/installer/latest/25/ga/mac/x64/jdk/hotspot/normal/eclipse"

[version_source]
type = "redirect_header"
url = "https://api.adoptium.net/v3/installer/latest/25/ga/mac/aarch64/jdk/hotspot/normal/eclipse"
header = "location"
```

The `java` probe reads `Contents/Home/release` (`JAVA_VERSION`), falling back to
the `.jdk` plist. The pkg must be signed by the Eclipse Foundation.

Safari is intentionally not in the catalog; it updates with macOS. Mac App
Store apps and Apple system apps are also out of scope for this engine.

## Version sources

`version_source` is a tagged table. The `type` key picks the source.

### `vendor_json`

Fetch JSON and read a string or number at an RFC 6901 JSON Pointer. An empty
pointer means the document root.

```toml
[version_source]
type = "vendor_json"
url = "https://example.com/releases.json"
json_pointer = "/current/version"
```

For a POST endpoint, add `method = "post"` and a JSON `body`. A leading Google
`)]}'` prefix is stripped before parsing.

```toml
[version_source]
type = "vendor_json"
url = "https://update.googleapis.com/service/update2/json"
method = "post"
body = '{"request": ... }'
json_pointer = "/response/apps/0/updatecheck/nextversion"
```

### `sparkle_feed`

Read the first `<item>` in a Sparkle appcast. It uses
`sparkle:shortVersionString` first, then `sparkle:version`, as either an element
or an attribute. Set `prefer_build_version = true` to use only
`sparkle:version`, for feeds whose short version does not match the installed
bundle.

```toml
[version_source]
type = "sparkle_feed"
url = "https://example.com/appcast.xml"
prefer_build_version = false # optional, this is the default
```

### `redirect_header`

Request the URL without following redirects and read the version from a header,
`Location` by default. The first dotted numeric version in the header value is
used.

```toml
[version_source]
type = "redirect_header"
url = "https://example.com/download/latest"
header = "location" # optional, this is the default
```

### `fixed_url`

Parse the first dotted numeric version from a fixed URL, for example
`App-1.2.3.dmg`.

```toml
[version_source]
type = "fixed_url"
url = "https://example.com/App-1.2.3.dmg"
```

## Signing

Generate a key pair once. The private key is written with mode `0600`; never
commit it.

```sh
patch-engine catalog keygen --out keys
```

Compile and sign the catalog:

```sh
patch-engine catalog build catalog --out catalog.json --key keys/catalog.key
```

Verify it independently:

```sh
patch-engine catalog verify catalog.json --key keys/catalog.pub
```

The repo commits `catalog/catalog.pub` and the signed `catalog/catalog.json`.
The dev private key is kept outside the repo at
`~/.config/patch-engine/catalog/catalog.key`. After changing any TOML, rebuild
and re-sign the manifest; CI verifies the committed manifest matches the TOMLs.
A release binary embeds the public key with
`PATCH_ENGINE_CATALOG_PUBKEY=$(cat catalog/catalog.pub)`.

For the committed development catalog, the repeatable step is:

```sh
scripts/resign-catalog.sh
```

It uses `PATCH_ENGINE_CATALOG_KEY` when set, otherwise the default dev key path,
then rebuilds and verifies `catalog/catalog.json`. Run it after changing a
pinned vendor URL or any catalog entry.

Some vendors only publish a versioned artifact URL or a JSON feed that contains
the URL. Phase 4 pins the current artifact URL in the signed catalog; a new
vendor release means updating the entry and re-signing the catalog. Python 3.x
and Node have extra side-by-side/LTS handling in a later phase.

The signature covers the canonical JSON of `{ schema_version, apps }`, with
apps sorted by `id`. Changing any field invalidates the signature, and a
manifest with an unsupported `schema_version` is refused.

`PATCH_ENGINE_CATALOG_PUBKEY` can contain one or more comma-separated public
keys. A release accepts a catalog signed by any of them, which allows a key
rotation overlap. See the security model for the release-key process.

This encoding is a wire format. Renaming or reordering fields, changing serde
attributes, or adding a field changes the signed bytes; re-sign and redistribute
the catalog. A pinned vector in `crates/core/src/manifest.rs` catches accidental
changes.

The private key stays offline; the public key is embedded in a release build:

```sh
PATCH_ENGINE_CATALOG_PUBKEY=$(cat keys/catalog.pub) cargo build --release
```

Debug builds can pass a key at runtime instead of rebuilding:

```sh
patch-engine check --catalog catalog.json --catalog-key keys/catalog.pub
```

`--catalog-key` does not exist in release builds.

A directory of TOML files is accepted for development. It is unsigned, and the
engine logs a warning; release builds only accept a signed manifest.

## Automated refresh

`.github/workflows/catalog-refresh.yml` runs daily and can be started manually.
It updates Python, Node and Cursor from their vendor endpoints, leaves Claude
and Grok pinned for manual review, signs `catalog/catalog.json` with
`CATALOG_SIGNING_KEY`, and opens or updates the `catalog-refresh` PR. It never
merges. A live `check` against the signed catalog fails the workflow on source
errors.

Add `CATALOG_SIGNING_KEY` as a repository secret containing the catalog signing
key. For the development catalog that is the same key used by
`scripts/resign-catalog.sh`; production uses the protected release key. The
workflow uses `GITHUB_TOKEN` unless `CATALOG_REFRESH_TOKEN` is set, and triggers
CI explicitly because token pushes do not create pull-request events.

Review every automated PR: a changed download URL or Team ID is a security
change, even when the signature verifies. Safari and Mac App Store apps remain
out of scope because they update with macOS or the App Store.
