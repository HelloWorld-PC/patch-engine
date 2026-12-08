# Introduction

patch-engine keeps Mac apps up to date. It is deployed from Jamf and asks users
to update with a [swiftDialog](https://github.com/swiftDialog/swiftDialog)
prompt, with deferrals and deadlines.

It is written in Rust. The core is OS-agnostic, so Windows and Linux can follow
the Mac version.

The project is at an early stage. The catalog loader, Ed25519-signed manifests,
`patch-engine check` and user-mode `dmg`/`zip` installs work today; root and
`pkg` installs, the helper and prompting are next.
