#!/bin/sh
set -eu

if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
  # Git clients may launch hooks without the interactive shell's Rustup PATH.
  # Load Rustup's standard Cargo environment before running the checks.
  . "$HOME/.cargo/env"
fi

repo_root=$(git rev-parse --show-toplevel)
cd "$repo_root"
cargo fmt --all -- --check
cargo clippy --workspace --offline --all-targets -- -D warnings
# Headless build: no desktop feature, so desktop-only gates must hold.
cargo clippy --offline --no-default-features --features scenarios --bin headless_sim --bin report_read -- -D warnings
cargo test --workspace --all-targets
cargo test --workspace --doc
