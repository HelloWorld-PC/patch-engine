# CLI usage

The binary is `patch-engine`. Today it has one command, `list`.

```text
Usage: patch-engine <COMMAND>

Commands:
  list  List the apps in the catalog
  help  Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version
```

## `patch-engine list`

Loads every `*.toml` file in the catalog directory and prints one line per app,
sorted by name, with tab separated `name`, `bundle_id` and `team_id`.

| Flag | Default | Meaning |
| --- | --- | --- |
| `--catalog <DIR>` | `catalog` | Directory with one TOML file per app, relative to the current directory |

```console
$ patch-engine list --catalog catalog
Slack	com.tinyspeck.slackmacgap	BQR82RBBHL
```

Files without a `.toml` extension are ignored. A missing directory or a file
with a missing field makes the command print `Error: ...` and exit with code 1.
The entry format is in [Catalog format](catalog-format.md).

When working from a clone, run it through Cargo with the package name, because
the workspace has two binaries:

```sh
cargo run -p patch-engine -- list
```

## `patch-engine-helper`

The root helper is a separate binary meant to run as a LaunchDaemon, not by
hand. It is a stub: it prints `patch-engine-helper: not implemented` and exits
with code 1. See [Security model](security-model.md).

## Planned

Not yet implemented: commands to check installed versions against the catalog,
prompt users with swiftDialog, honour deferrals, install updates through the
helper and emit reports. Their names and flags are not fixed yet.
