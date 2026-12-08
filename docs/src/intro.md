# Introduction

patch-engine keeps Mac apps up to date. It is deployed from Jamf and asks users
to update with a [swiftDialog](https://github.com/swiftDialog/swiftDialog)
prompt, with deferrals and deadlines.

It is written in Rust. The core is OS-agnostic, so Windows and Linux can follow
the Mac version.

The project is at an early stage. The catalog loader, Ed25519-signed manifests,
`patch-engine check`, user-mode and helper installs, and the `plan`/`run`
deferral flow with swiftDialog work today. Jamf packaging and `status --json`
are next.
