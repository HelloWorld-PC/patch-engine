#!/usr/bin/env bash
# patch-engine gate. Runs in pre-commit and final mode.
set -euo pipefail

cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
mdbook build docs
