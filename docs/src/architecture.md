# Architecture

| Crate | Role |
| --- | --- |
| `patch-engine-core` | Catalog schema and loader, signed manifest, version sources, check logic, download and SHA-256, version compare, deferral logic, extension traits |
| `patch-engine-protocol` | The report format the agent sends |
| `patch-engine-macos` | macOS specifics: installed version lookup, signature checks, user-mode installers, swiftDialog |
| `patch-engine-helper` | Small root helper, run as a LaunchDaemon |
| `patch-engine` | The command line tool |

## Catalog and check

The catalog is one TOML file per app. `catalog::load_dir` validates every entry,
rejects duplicate ids, and sorts the result by id.

`manifest` compiles the entries into one JSON document and signs it with
Ed25519. The signature covers the canonical JSON of `{ schema_version, apps }`.
A release build embeds the public key with
`PATCH_ENGINE_CATALOG_PUBKEY`; a signed manifest is verified before it is used.
A directory of TOMLs is accepted for development only.

`version_source` resolves the latest version through one of four sources:
`vendor_json`, `sparkle_feed`, `redirect_header` or `fixed_url`. The HTTP
fetcher is separate from the parsers, so the parsers are unit-tested without a
network.

`check` reads each app's installed version through a caller-supplied lookup,
compares it with the latest version, and returns one row per app. An app-level
error becomes an `error` row; it does not abort the whole check. The macOS
adapter reads `Contents/Info.plist`, preferring `CFBundleShortVersionString`
and falling back to `CFBundleVersion`.

## Download and install

`download` streams an artifact to the user cache, hashes it while writing,
enforces a size cap and renames a `.part` file only after a complete download.

The macOS adapter verifies the artifact before touching an app:
`codesign --verify --deep --strict`, `TeamIdentifier` from `codesign -dv`,
`pkgutil --check-signature` for pkg files, and `spctl` assessment. User mode
mounts dmg files read-only, extracts zip files, finds the app by bundle ID,
copies with `ditto` and swaps it into `~/Applications` with a rename. `pkg` and
`pkg in dmg` artifacts are verified and reported as needing the root helper.

## Least privilege

The engine runs as the user. Only the helper runs as root, and it re-verifies
every signature before it installs anything. There is also a planned mode
without root, installing into the user's home.

## Extension points

The core defines four traits with do-nothing defaults: `CatalogSource`,
`PolicyRule`, `Reporter` and `LicenceCheck`. Other crates can plug in their own.
`DirCatalog` and `ManifestCatalog` are the default `CatalogSource`
implementations.
