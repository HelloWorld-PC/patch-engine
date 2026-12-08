# Deploying with Jamf

> patch-engine is at 0.0.1 and does not install updates yet. Use this page to
> package and test it, not to patch a production fleet.

## What exists today

`packaging/build-pkg.sh` builds an installer pkg. Run it on a Mac from the
repo root after a release build:

```sh
cargo build --release -p patch-engine -p patch-engine-helper
packaging/build-pkg.sh 0.0.1
```

This produces `patch-engine-0.0.1.pkg` with the identifier
`com.helloworldpc.patch-engine` and this layout:

| Path on the Mac | What |
| --- | --- |
| `/usr/local/bin/patch-engine` | The CLI |
| `/usr/local/libexec/patch-engine-helper` | The root helper |
| `/Library/LaunchDaemons/com.helloworldpc.patch-engine.helper.plist` | LaunchDaemon, label `com.helloworldpc.patch-engine.helper`, `RunAtLoad` |

Things to know:

- The pkg is **not signed**. Sign it before uploading to Jamf, see
  [Security model](security-model.md#signing-and-notarization).
- The pkg has no postinstall script, so the LaunchDaemon loads at next boot.
  The helper is a stub that exits with code 1.
- The pkg does not install a catalog. Point `--catalog` at a signed manifest
  file or URL; release builds refuse an unsigned TOML directory.

## Trying it from Jamf Pro

1. Upload the signed pkg under **Settings > Computer management > Packages**.
2. Create a policy that installs it, scoped to a test group.
3. To check the install, add a second policy with **Files and Processes >
   Execute Command**, for example
   `/usr/local/bin/patch-engine check --catalog /path/to/catalog`. The output
   shows in the policy logs and in `/var/log/jamf.log` on the Mac.

## Planned

None of this is implemented yet:

- **Configuration profile.** Settings delivered as a profile in a custom
  domain and read from `/Library/Managed Preferences/<domain>.plist`. The
  domain and keys are not defined yet.
- **swiftDialog prompts.** When Jamf runs the engine as root, it would open
  the prompt in the logged in user's session with `launchctl asuser`. swiftDialog
  would need to be deployed separately.
- **Deferrals and deadlines** driven by policy settings.
- **Extension attributes** reporting per app status (`up_to_date`,
  `update_available`, `deferred`, `updated`, `failed`, from the report format).
- **Logging** to `/var/log/jamf.log` during policy runs.
- **Signed and notarized pkg** built in CI.
