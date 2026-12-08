# Introduction

patch-engine keeps Mac apps up to date. It is deployed from Jamf and asks users
to update with a [swiftDialog](https://github.com/swiftDialog/swiftDialog)
prompt, with deferrals and deadlines.

It is written in Rust. The core is OS-agnostic, so Windows and Linux can follow
the Mac version.

The project is at an early stage. The catalog loader, Ed25519-signed manifests,
`patch-engine check`, user-mode and helper installs, the `plan`/`run` deferral
flow with swiftDialog, `status --json`, the managed profile and the Jamf pkg
work today. Python/Node special handling, the signed release and the two-Mac
pilot are next.
