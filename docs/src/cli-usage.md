# CLI usage

The binary is `patch-engine`. Phase 1 provides `check` and the catalog signing
commands. `plan`, `install`, `run` and `status --json` come in later phases.

```text
Usage: patch-engine [OPTIONS] <COMMAND>

Commands:
  check    Check installed apps against the latest catalog versions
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
| `--user-mode` | off | Look for the app under `~/Applications` instead of `/Applications` |
| `--dry-run` | off | Accepted globally; `check` is read-only anyway |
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

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | The command completed. `check` can still contain `update`, `not installed` or `error` rows |
| `1` | Catalog, signature, network or other runtime error |
| `2` | Usage error from the argument parser |

## Paths

The state file and logs are not written yet. Later phases use:

- State: `~/Library/Application Support/patch-engine/state.json`
- Logs: `~/Library/Logs/patch-engine/`

## Not implemented yet

`plan`, `install <app>`, `run` and `status --json` are later phases. The root
helper is still a stub.
