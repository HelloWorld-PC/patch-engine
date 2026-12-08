# CLI usage

The binary is `patch-engine`. Phase 3 provides `check`, `install`, the root
helper and the catalog signing commands. `plan`, `run` and `status --json`
come in later phases.

```text
Usage: patch-engine [OPTIONS] <COMMAND>

Commands:
  check    Check installed apps against the latest catalog versions
  install  Install one app from the catalog
  catalog  Catalog maintenance: keys, build, verify
  help     Print this message or the help of the given subcommand(s)

Options:
      --catalog <CATALOG>  Catalog directory, signed manifest file, or URL [default: catalog]
      --user-mode          Look for apps under ~/Applications instead of /Applications
      --dry-run            Show what would happen without changing anything
      --verbose            Verbose logging
      --catalog-key <PATH> Public key for signed catalogs (debug builds only)
  -h, --help               Print help
  -V, --version            Print version
```

## Global flags

| Flag | Default | Meaning |
| --- | --- | --- |
| `--catalog <PATH\|URL>` | `catalog` | Directory of TOMLs (debug builds), signed manifest file, or signed manifest URL |
| `--user-mode` | off | Use `~/Applications` for installs and installed-version lookups |
| `--dry-run` | off | Print the `install` plan; `check` is read-only anyway |
| `--verbose` | off | Debug logging to stderr |
| `--catalog-key <PATH>` | embedded key | Debug builds only: public key used to verify a signed manifest |

`--catalog-key` is compiled out of release builds. Release binaries use the
public key embedded with `PATCH_ENGINE_CATALOG_PUBKEY` at build time, refuse an
unsigned TOML directory, and fail if no public key was embedded.

## `patch-engine check`

Loads the catalog, reads each installed app's version, fetches the latest
version from its `version_source`, and prints one row per app.

```console
$ patch-engine check --catalog catalog
APP    INSTALLED  LATEST    STATUS
Slack  4.53.292   4.53.304  update

1 update, 0 not installed, 0 up to date, 0 error(s)
```

Statuses:

| Status | Meaning |
| --- | --- |
| `up-to-date` | Installed version is the same as, or newer than, the latest |
| `update` | Installed version is older than the latest |
| `not installed` | The app was not found at `install_path` |
| `error` | The installed version or the latest version could not be read |

A single app's error becomes an `error` row and is printed to stderr; the rest
of the check continues. The whole run has a 60 second deadline, so one slow
vendor cannot stall it; apps not reached are reported as errors. `check` writes
nothing.

For the Slack entry, `--user-mode` looks at `~/Applications/Slack.app` instead
of `/Applications/Slack.app`.

## `patch-engine install <app>`

Installs one catalog app. The app is matched by `id` or display name.

```console
$ patch-engine install chrome --user-mode --dry-run
app: Google Chrome (chrome)
download: https://dl.google.com/chrome/mac/universal/stable/GGRO/googlechrome.dmg
installer: Dmg
team id: EQHXZ8M8AV
sha256: not pinned
staging: /Users/you/Library/Caches/patch-engine/downloads/chrome/chrome.dmg
destination: /Users/you/Applications/Google Chrome.app
```

Without `--dry-run` the engine downloads to
`~/Library/Caches/patch-engine/downloads/<app-id>/`, verifies the catalog
SHA-256 when present, checks the app or installer signature and Team ID with
`codesign`, `pkgutil` and `spctl`, then installs into `~/Applications`.

```console
$ patch-engine install chrome --user-mode
downloading https://dl.google.com/chrome/mac/universal/stable/GGRO/googlechrome.dmg
sha256: ... (not pinned in catalog)
downloaded 289280846 bytes to /Users/you/Library/Caches/patch-engine/downloads/chrome/chrome.dmg
installed Google Chrome 159.0.8154.59 at /Users/you/Applications/Google Chrome.app
```

User mode handles `dmg` and `zip` installers. `pkg` and `pkg in dmg` artifacts
are downloaded and verified, then reported as needing the root helper; they are
not installed in user mode.

Without `--user-mode`, the engine downloads and verifies the artifact as the
user, then sends the install request to the root helper. The helper must be
running and listens on `/var/run/patch-engine/helper.sock`. It copies the
artifact into a root-owned staging path, re-verifies it, installs it, and logs
the request.

User mode requires `HOME`. Without it the command fails instead of falling back
to `/Applications` or a shared temp directory, and `check --user-mode` reports
the app as an error.

A wrong Team ID or a SHA-256 mismatch is a hard error and leaves the existing
app untouched. The downloaded artifact is kept on verification failure for
inspection and removed after a successful install or a reported helper-only
app.

For local development, sign the debug engine after building so the helper can
recognise it:

```sh
codesign --force --sign - --identifier com.helloworldpc.patch-engine \
  target/debug/patch-engine
```

A debug helper accepts an ad-hoc engine with that identifier. A release helper
must be built with `PATCH_ENGINE_TEAM_ID` and requires the matching Team ID.

## `patch-engine catalog keygen`

```console
$ patch-engine catalog keygen --out keys
wrote keys/catalog.key
wrote keys/catalog.pub
```

`catalog.key` is written with mode `0600` on Unix. The command refuses to
overwrite an existing key pair.

## `patch-engine catalog build`

Compiles every `*.toml` in a directory into one manifest. With `--key`, the
output is signed.

```console
$ patch-engine catalog build catalog --out catalog.json --key keys/catalog.key
wrote catalog.json (1 apps, signed)
```

Without `--key` it writes an unsigned manifest for inspection. Release builds
refuse unsigned manifests.

## `patch-engine catalog verify`

```console
$ patch-engine catalog verify catalog.json --key keys/catalog.pub
ok: 1 apps, schema version 1
```

Exits non-zero if the signature is missing or does not match.

The repo commits `catalog/catalog.pub` and a signed `catalog/catalog.json`.
Debug builds can use the committed catalog directly:

```sh
patch-engine check --catalog catalog/catalog.json --catalog-key catalog/catalog.pub
```

Release builds embed the key:

```sh
PATCH_ENGINE_CATALOG_PUBKEY=$(cat catalog/catalog.pub) cargo build --release
patch-engine check --catalog catalog/catalog.json
```

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | The command completed. `check` can still contain `update`, `not installed` or `error` rows; `install` can report a pkg as needing the helper |
| `1` | Catalog, signature, network, Team ID, SHA-256 or other runtime error |
| `2` | Usage error from the argument parser |

## Paths

- Downloads: `~/Library/Caches/patch-engine/downloads/`
- Helper socket: `/var/run/patch-engine/helper.sock`
- Helper staging: `/var/run/patch-engine/staging/`
- Helper log: `/var/log/patch-engine-helper.log`
- Engine state and logs: `~/Library/Application Support/patch-engine/` and
  `~/Library/Logs/patch-engine/` (later phases)

## Not implemented yet

`plan`, `run` and `status --json` are later phases. The helper runs by hand
with `sudo`; pkg and LaunchDaemon packaging is phase 6.
