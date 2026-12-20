#!/bin/sh
# Reference reports for behavior-neutral refactors (docs/SIM_SPLIT_PLAN.md).
#
#   scripts/split-baseline.sh generate OUT_DIR
#       Build release headless_sim and write the reference runs into OUT_DIR:
#       60-turn tiny Genesis reports at seeds 42, 7 and 99, the army-combat,
#       air-warfare and nuclear-warfare scenarios at seed 42, plus full
#       540-turn campaigns on a small Genesis map at seeds 42, 7 and 99 (long runs).
#   scripts/split-baseline.sh compare BASELINE_DIR NEW_DIR
#       Both sets must contain all nine complete runs and their evidence.
#       Sidecars must be byte-identical. Main
#       report JSONs must match except run.elapsed_seconds, run.git_commit and
#       run.working_tree_dirty (the last differs between a clean baseline and
#       a working tree that holds the refactor).
set -eu

if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
  . "$HOME/.cargo/env"
fi
cd "$(dirname "$0")/../.."

usage() {
  sed -n '2,14p' "$0" | sed 's/^# \{0,1\}//' >&2
  exit 2
}

# name:arguments, one run per line.
RUNS="seed42:--seed 42 --turns 60 --map-size tiny --map-generator genesis
seed7:--seed 7 --turns 60 --map-size tiny --map-generator genesis
seed99:--seed 99 --turns 60 --map-size tiny --map-generator genesis
army-combat:--scenario army-combat --seed 42
air-warfare:--scenario air-warfare --seed 42
nuclear-warfare:--scenario nuclear-warfare --seed 42
long42:--seed 42 --turns 540 --map-size small --map-generator genesis
long7:--seed 7 --turns 540 --map-size small --map-generator genesis
long99:--seed 99 --turns 540 --map-size small --map-generator genesis"

# Validate each side independently. Identical omissions must never pass comparison.
validate() {
  printf '%s\n' "$RUNS" | python3 -I scripts/baselines/validate-baseline.py "$1"
}

generate() {
  out=$1
  mkdir -p "$out"
  if [ -n "$(find "$out" -mindepth 1 -maxdepth 1 2>/dev/null | head -n 1)" ]; then
    echo "error: $out is not empty" >&2
    exit 1
  fi
  cargo build --offline --release --bin headless_sim
  printf '%s\n' "$RUNS" | while IFS=: read -r name args; do
    echo "== $name: $args" >&2
    # shellcheck disable=SC2086
    ./target/release/headless_sim $args --report-detail lean \
      --report "$out/$name.json" >"$out/$name.log" 2>&1 || {
      echo "error: run $name failed; see $out/$name.log" >&2
      exit 1
    }
  done
  # Logs hold timings; keep them out of the comparison set.
  mkdir -p "$out/logs"
  mv "$out"/*.log "$out/logs/"
  validate "$out"
  echo "reports written to $out" >&2
}

main_reports() {
  printf '%s\n' "$RUNS" | while IFS=: read -r name _; do echo "$name.json"; done
}

normalize() {
  python3 -I - "$1" <<'PY'
import json, sys
report = json.load(open(sys.argv[1]))
run = report.get("run", {})
for key in ("elapsed_seconds", "git_commit", "working_tree_dirty"):
    run.pop(key, None)
print(json.dumps(report, sort_keys=True, indent=1))
PY
}

compare() {
  base=$1
  new=$2
  status=0
  for dir in "$base" "$new"; do
    [ -d "$dir" ] || { echo "error: $dir is not a directory" >&2; exit 2; }
    validate "$dir"
  done
  scratch=$(mktemp -d)
  trap 'rm -rf "$scratch"' EXIT
  mains=$(main_reports)
  # Same set of files on both sides (ignoring logs).
  (cd "$base" && find . -type f -not -path './logs/*' | sort) >"$scratch/base.list"
  (cd "$new" && find . -type f -not -path './logs/*' | sort) >"$scratch/new.list"
  if ! diff "$scratch/base.list" "$scratch/new.list" >"$scratch/list.diff"; then
    echo "FAIL: file sets differ (< baseline, > new)"
    cat "$scratch/list.diff"
    status=1
  fi
  while IFS= read -r file; do
    file=${file#./}
    [ -f "$new/$file" ] || continue
    if printf '%s\n' "$mains" | grep -qxF "$file"; then
      normalize "$base/$file" >"$scratch/a"
      normalize "$new/$file" >"$scratch/b"
      if cmp -s "$scratch/a" "$scratch/b"; then
        echo "ok    $file (ignoring run.elapsed_seconds, run.git_commit, run.working_tree_dirty)"
      else
        echo "FAIL  $file differs:"
        diff "$scratch/a" "$scratch/b" | head -20
        status=1
      fi
    elif cmp -s "$base/$file" "$new/$file"; then
      echo "ok    $file"
    else
      echo "FAIL  $file differs (sidecars must be byte-identical)"
      status=1
    fi
  done <"$scratch/base.list"
  if [ "$status" -eq 0 ]; then echo "all reports match"; fi
  exit "$status"
}

case "${1:-}" in
  generate) [ $# -eq 2 ] || usage; generate "$2" ;;
  compare) [ $# -eq 3 ] || usage; compare "$2" "$3" ;;
  *) usage ;;
esac
