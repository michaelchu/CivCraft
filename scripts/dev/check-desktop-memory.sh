#!/usr/bin/env bash
# Checks that the idle macOS desktop build does not accumulate memory per frame.
# Usage: check-desktop-memory.sh [path to a built civcraft binary]
set -euo pipefail

app_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)
source_dir=${CIVCRAFT_SOURCE_DIR:-}

if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "SKIP: The desktop memory check uses the macOS heap tool."
    exit 0
fi
if [[ -z "$source_dir" || ! -d "$source_dir/Conquests/Art/Terrain" ]]; then
    echo "SKIP: Set CIVCRAFT_SOURCE_DIR to a Civ III installation containing Conquests/Art/Terrain to run the desktop memory check."
    exit 0
fi
export CIVCRAFT_SOURCE_DIR
CIVCRAFT_SOURCE_DIR=$(cd -- "$source_dir" && pwd -P)

if [[ $# -gt 0 ]]; then
    binary=$(cd -- "$(dirname -- "$1")" && pwd)/$(basename -- "$1")
else
    (cd "$app_dir" && cargo build --offline --release --features desktop-audio --bin civcraft)
    binary="$app_dir/target/release/civcraft"
fi

warmup_seconds=15
idle_seconds=20
# Retaining a frame's Metal objects adds over 10,000 nodes a second. An idle screen stays within
# a few hundred.
max_growth=5000

# Saves and preferences go to the working directory, so keep them out of the checkout.
work_dir=$(mktemp -d)
pid=
cleanup() {
    if [[ -n "$pid" ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
        pid=
    fi
}
trap 'cleanup; rm -rf "$work_dir"' EXIT
cd "$work_dir"

heap_nodes() {
    heap "$pid" -s 2>/dev/null | awk '/^All zones: [0-9]+ nodes/ { print $3; exit }'
}

check() {
    local label=$1 before after
    shift
    "$binary" "$@" >"$work_dir/output.log" 2>&1 &
    pid=$!
    sleep "$warmup_seconds"
    before=$(heap_nodes) || true
    sleep "$idle_seconds"
    after=$(heap_nodes) || true
    if [[ -z "$before" || -z "$after" ]]; then
        echo "Could not sample the $label; the game may have exited early:" >&2
        cat "$work_dir/output.log" >&2
        exit 1
    fi
    cleanup
    echo "$label: $before -> $after heap nodes over ${idle_seconds}s"
    if ((after - before > max_growth)); then
        echo "The $label is leaking: growth exceeds $max_growth nodes." >&2
        exit 1
    fi
}

check "main menu"
# Prepare a repeatable campaign without driving the desktop setup menus.
(cd "$app_dir" && cargo run --offline --release --bin headless_sim -- \
    --seed 42 --map-size tiny --turns 1 --report "$work_dir/report.json" \
    --save-campaign "$work_dir/campaign.save")
check "campaign" --load "$work_dir/campaign.save" --autosave false
echo "Desktop memory check passed."
