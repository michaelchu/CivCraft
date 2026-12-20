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
# Audio and the UI review gallery are off by default, so lint them explicitly.
cargo clippy --offline --features desktop-audio,ui-review -- -D warnings
# Headless build: no desktop feature, so desktop-only gates must hold.
cargo clippy --offline --no-default-features --features scenarios --bin headless_sim --bin report_read -- -D warnings
# nextest (as CI runs it) runs test binaries in parallel; plain cargo test is
# the fallback where it is not installed. Neither runs doc tests.
if cargo nextest --version >/dev/null 2>&1; then
  cargo nextest run --workspace --all-targets
else
  cargo test --workspace --all-targets
fi
cargo test --workspace --doc
