# Architecture

| Crate | Role |
| --- | --- |
| `patch-engine-core` | Catalog, version compare, deferral logic, and the extension traits |
| `patch-engine-protocol` | The report format the agent sends |
| `patch-engine-macos` | macOS specifics: signature checks, installs, swiftDialog |
| `patch-engine-helper` | Small root helper, run as a LaunchDaemon |
| `patch-engine` | The command line tool |

## Least privilege

The engine runs as the user. Only the helper runs as root, and it re-verifies
every signature before it installs anything. There is also a planned mode
without root, installing into the user's home.

## Extension points

The core defines four traits with do-nothing defaults: `CatalogSource`,
`PolicyRule`, `Reporter` and `LicenceCheck`. Other crates can plug in their own.
