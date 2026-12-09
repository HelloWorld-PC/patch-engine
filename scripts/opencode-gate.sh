#!/usr/bin/env bash
# patch-engine gate. Runs in pre-commit and final mode.
set -euo pipefail

cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
# The docs site is built by the CI docs job; it needs Node 22 and npm.
