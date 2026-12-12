---
title: Catalog format
description: "Every field in a patch-engine catalog entry, the four version sources and the installed-version probes."
---

The catalog is a directory with one TOML file per app, for example `catalog/slack.toml`. The engine compiles the directory into one JSON manifest and signs it with Ed25519. A release build refuses an unsigned or tampered manifest.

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
| `installer_type` | yes, unless `managed_by` | One of `dmg`, `pkg`, `zip`, `pkg_in_dmg`; defaults to `pkg` |
| `install_mode` | no | `install` (default) or `update_only`; see [Update-only entries](#update-only-entries) |
| `managed_by` | no | `mdm`, `app_store` or `softwareupdate`; the engine never installs or updates it |
| `expected_team_id` | yes, unless `managed_by` | Apple Team ID the app must be signed with |
| `installed_version_key` | no | `short` (default), `bundle`, `node`, `python` or `java`; see [Installed version](#installed-version) |
| `sha256` | no | Expected SHA-256 of the downloaded file, 64 hex characters |
| `blocking_processes` | no | Process names that must be quit before installing |
| `min_os` | no | Minimum macOS version, for example `15.0` |
| `download_url` | yes, unless `managed_by` | At least one of `arm64`, `x86_64`, `universal` |
| `version_source` | yes, unless `managed_by` | Where the latest version comes from |

`dmg` and `zip` installers work in user mode and copy into `~/Applications`. User mode only maps `install_path` values under `/Applications/`, and fails closed if `HOME` is unset. `pkg` and `pkg_in_dmg` install through the root helper; the helper copies the verified artifact into its root-owned staging path and re-verifies it there. When `sha256` is set, a download that does not match is refused.

:::note[`min_os` is parsed, not enforced]
The field is validated and carried in the manifest, but the installer does not yet refuse an app below the minimum macOS version. It is reserved for a later enforcement pass.
:::

## Update-only entries

Some apps are allowed only where they are already installed: Office, OneDrive, Docker Desktop and licensed tools. Set:

```toml
install_mode = "update_only"
```

The default is `install`.

| Command | Behaviour for an absent update-only app |
| --- | --- |
| `check` | Reports `not installed (update only)` instead of a plain missing app |
| `check --json` | Includes `"install_mode": "update_only"`; the summary counts it in `update_only_not_installed` instead of `not_installed` |
| `plan` | Shows `skip: update only, not installed`; the entry never becomes an install action |
| `run` | Prints that it is skipping the app and never downloads it |
| `install <app>` | Refuses with a clear error instead of installing |

When the app **is** installed, an out-of-date version updates normally, and `plan --json` reports `"install_mode": "update_only"` either way. An unknown value fails `catalog build` rather than silently defaulting.

This is catalog data, not an MDM replacement: Jamf or another MDM still decides which Macs may have the app at all.

## Managed elsewhere

Some apps are owned by another manager and must never be installed or updated by patch-engine:

```toml
managed_by = "app_store"   # or "mdm" or "softwareupdate"
```

A managed entry can omit `version_source`, `download_url`, `installer_type` and `expected_team_id`:

```toml
id = "pages"
name = "Pages"
bundle_id = "com.apple.iWork.Pages"
install_path = "/Applications/Pages.app"
managed_by = "app_store"
```

| Command | Behaviour |
| --- | --- |
| `check` | Reports `managed elsewhere` with the manager; no vendor request is made |
| `check --json` | Adds `"managed_by": "app_store"` and the `managed_elsewhere` summary count |
| `plan` | Shows `managed elsewhere: app_store`; never an install action |
| `run` | Prints the skip and never downloads or installs |
| `install <app>` | Refuses with a clear manager error |
| `status --json` | Lists it under `managed_apps`, not `pending_updates` |

The engine will never install App Store/VPP apps, Safari extensions, system extensions or licensed software that needs MDM approval. An unknown `managed_by` value fails `catalog build` rather than silently becoming unmanaged.

## Download URLs

`download_url` is a table:

```toml
[download_url]
arm64 = "https://example.com/App-arm64.dmg"
x86_64 = "https://example.com/App-x64.dmg"
universal = "https://example.com/App-universal.dmg"
```

Use `universal` when one file covers both architectures. The engine prefers an exact architecture match and falls back to `universal`.

Google Drive and Gemini use the Omaha update endpoint with an arm64/macOS 26 request body. Drive is universal, so that version applies across the fleet. Gemini is Apple-silicon-only and intentionally has no `x86_64` URL.

## Installed version

By default the engine reads `CFBundleShortVersionString` from `Contents/Info.plist` and falls back to `CFBundleVersion` only when the short version is missing. The `version_source` must resolve the same numbering scheme, normally the short version; mixing a short version with a build number can make an app look permanently up to date.

Brave is the exception. Its installed `CFBundleShortVersionString` is Chromium-style `158.1.100.62`, while the appcast's `shortVersionString` is Brave-style `1.100.62.0`. Its `CFBundleVersion` (`200.62`) does match the appcast `sparkle:version`, so the entry sets:

```toml
installed_version_key = "bundle"

[version_source]
type = "sparkle_feed"
url = "https://updates.bravesoftware.com/sparkle/Brave-Browser/stable-arm64/appcast.xml"
prefer_build_version = true
```

### Python and Node

The python.org and nodejs.org pkg layouts are not app bundles, so their entries use command probes:

```toml
# Python 3.14, installed side by side under the framework
install_path = "/Library/Frameworks/Python.framework/Versions/3.14/Resources/Python.app"
installed_version_key = "python"
```

`python` runs the framework's `Versions/3.x/bin/python3 --version` and falls back to the `Python.app` plist. `node` runs `/usr/local/bin/node --version` and accepts the `v` prefix:

```toml
install_path = "/usr/local"
installed_version_key = "node"
```

These entries are pkg-only. In `--user-mode` they are reported as needing the helper; their installed versions are not mapped into the home directory. The probes only inspect the catalog-managed paths: a Homebrew Python or an nvm Node is a different install and is reported as not installed, not overwritten. The root helper never executes these binaries while reporting an install; the command probes run only in the engine-user context.

### Java

Java 25 LTS uses Eclipse Temurin. The Adoptium installer endpoint always points at the current 25.0.x pkg, so no version is pinned:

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

The `java` probe reads `Contents/Home/release` (`JAVA_VERSION`), falling back to the `.jdk` plist. The pkg must be signed by the Eclipse Foundation.

### Java 8

Java 8 reports `1.8.0_514`, while Adoptium publishes `8.0.514`. Use the `java8` probe and a `leading_version` source:

```toml
install_path = "/Library/Java/JavaVirtualMachines/temurin-8.jdk"
installed_version_key = "java8"
expected_team_id = "JCDTMS22B4"

[version_source]
type = "vendor_json"
url = "https://api.adoptium.net/v3/assets/latest/8/hotspot?os=mac&image_type=jdk&vendor=eclipse&architecture=x64"
json_pointer = "/0/version/semver"
leading_version = true
```

`java8` normalises `1.8.0_514` to `8.0.514` before comparison.

### Command probes

Tools without an app bundle can use a command probe:

```toml
install_path = "/usr/local"
installed_version_key = "command"
version_command = ["/usr/local/bin/aws", "--version"]
```

The engine runs the command as the signed-in user, reads the first dotted version from stdout or stderr, and never runs it as root. The helper does not execute command probes during install.

Safari is intentionally not in the catalog; it updates with macOS. Mac App Store apps and Apple system apps are out of scope.

## Version sources

`version_source` is a tagged table. The `type` key picks the source.

### `vendor_json`

Fetch JSON and read a string or number at an RFC 6901 JSON Pointer. An empty pointer means the document root.

```toml
[version_source]
type = "vendor_json"
url = "https://example.com/releases.json"
json_pointer = "/current/version"
```

Some vendors publish a build or channel suffix, such as `9.6.0,46406` or `4.42,2026-12`. Set `leading_version = true` to compare only the first dotted version:

```toml
[version_source]
type = "vendor_json"
url = "https://formulae.brew.sh/api/cask/cyberduck.json"
json_pointer = "/version"
leading_version = true
```

### `sparkle_feed`

Read a Sparkle appcast. By default it uses `shortVersionString`; set `prefer_build_version = true` to use `sparkle:version`.

```toml
[version_source]
type = "sparkle_feed"
url = "https://example.com/appcast.xml"
prefer_build_version = false
```

### `redirect_header`

Follow a redirect and read a header, typically `location`, then extract the version from the final URL.

```toml
[version_source]
type = "redirect_header"
url = "https://example.com/latest/download"
header = "location"
```

### `fixed_url`

Pin a URL and read the version from the file name or an embedded value. Useful for a vendor that publishes a stable URL but no version endpoint.

```toml
[version_source]
type = "fixed_url"
url = "https://example.com/App-1.2.3.dmg"
```

## Validation

`catalog build` validates each entry before signing:

- required fields are present,
- `install_path` is absolute and contains no `..`,
- `download_url` has at least one architecture,
- `expected_team_id` is non-empty,
- ids are unique,
- `sha256`, when set, is 64 hex characters.

The same checks run when a manifest is loaded, so a signed but invalid manifest is refused.

## Next

- [Catalog signing](/patch-engine/guides/signing/) to sign after editing.
- [Catalog trust](/patch-engine/concepts/catalog-trust/) for the trust model.
- [Catalog refresh](/patch-engine/guides/catalog-refresh/) for the moving targets.
