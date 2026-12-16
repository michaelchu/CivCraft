#!/bin/sh
# Run from the repository root. Use a separate process per tileset so each
# capture starts with fresh renderer caches and the same camera and seed.
set -eu
prefix=${1:-shots/genesis/small}
mkdir -p "$(dirname "$prefix")"
cargo build --offline --release --features desktop-audio,ui-review --example island_art --example island
bin=${CARGO_TARGET_DIR:-target}/release/examples
"$bin/island_art" --reference
"$bin/island" "$prefix.png" target/reference-art --genesis-small
for theme in snoopy-greener civ3; do
    "$bin/island" "$prefix-$theme.png" "$theme" --genesis-small
done
