#!/bin/sh
# Reproducible cross-revision Sonata equivalence harness.
#
#   scripts/sonata-baseline.sh generate OUT_DIR
#       Build release headless_sim and capture Sonata-specific evidence into OUT_DIR:
#       - All registered sonata-* scenarios at seed 42
#       - Three 60-turn mixed-seat tiny Genesis campaigns (--seat-agent 1=sonata)
#         at seeds 42, 7 and 99, including saved campaign bytes (with Sonata memory)
#       - One 10-turn save/load resume run from the seed-42 save
#       - A manifest recording git commit, dirty state, configurations and outcomes
#
#   scripts/sonata-baseline.sh validate [--strict] [--expected-scenarios FILE]
#       [--skip-save-decode] OUT_DIR
#       Validate evidence integrity independently for one directory.
#
#   scripts/sonata-baseline.sh compare [--strict] [--expected-scenarios FILE]
#       [--expected-failures FILE] [--skip-save-decode] BASELINE_DIR NEW_DIR
#       Validate both directories independently, then compare normalized reports,
#       deterministic sidecars, campaign saves, and scenario outcomes.
#       Exit codes:
#         0  Evidence valid, behavior equivalent, and scenarios pass (or only
#            identical acknowledged baseline failures in non-strict mode).
#         1  Evidence integrity failure, behavioral divergence, new/changed
#            scenario failure, or unacknowledged failure.
#         2  Evidence valid and equivalent, but --strict rejected failed scenarios.
set -eu

if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
  . "$HOME/.cargo/env"
fi
SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
cd "$SCRIPT_DIR/../.."

usage() {
  sed -n '2,25p' "$0" | sed 's/^# \{0,1\}//' >&2
  exit 2
}

CAMPAIGN_SEEDS="42 7 99"
CAMPAIGN_TURNS=60
RESUME_SEED=42
RESUME_TURNS=10
SONATA_SEAT=1
VALIDATOR="$SCRIPT_DIR/validate-sonata-baseline.py"
DEFAULT_HEADLESS_BIN="$(pwd)/target/release/headless_sim"

generate() {
  out=$1
  mkdir -p "$out"
  if [ -n "$(find "$out" -mindepth 1 -maxdepth 1 2>/dev/null | head -n 1)" ]; then
    echo "error: $out is not empty" >&2
    exit 1
  fi

  mkdir -p "$out/scenarios" "$out/campaigns" "$out/logs"
  cargo build --offline --release --no-default-features --features scenarios --bin headless_sim
  bin=./target/release/headless_sim

  "$bin" --list-scenarios | grep '^sonata-' | sort >"$out/scenarios.txt"
  if [ ! -s "$out/scenarios.txt" ]; then
    echo "error: no sonata-* scenarios listed by headless_sim" >&2
    exit 1
  fi

  : >"$out/status.txt"
  while IFS= read -r name; do
    if "$bin" --scenario "$name" --seed 42 --report-detail lean \
      --report "$out/scenarios/$name.json" >"$out/logs/scenario-$name.log" 2>&1; then
      printf 'PASS scenario %s\n' "$name" >>"$out/status.txt"
    else
      printf 'FAIL scenario %s\n' "$name" >>"$out/status.txt"
    fi
  done <"$out/scenarios.txt"

  for seed in $CAMPAIGN_SEEDS; do
    if "$bin" --seed "$seed" --turns "$CAMPAIGN_TURNS" --map-size tiny --map-generator genesis \
      --seat-agent "${SONATA_SEAT}=sonata" --report-detail lean \
      --save-campaign "$out/campaigns/sonata-seed${seed}.save" \
      --report "$out/campaigns/sonata-seed${seed}.json" >"$out/logs/campaign-seed${seed}.log" 2>&1; then
      printf 'PASS campaign seed%s\n' "$seed" >>"$out/status.txt"
    else
      printf 'FAIL campaign seed%s\n' "$seed" >>"$out/status.txt"
    fi
  done

  if "$bin" --load-campaign "$out/campaigns/sonata-seed${RESUME_SEED}.save" \
    --turns "$RESUME_TURNS" --report-detail lean \
    --save-campaign "$out/campaigns/sonata-seed${RESUME_SEED}-resumed.save" \
    --report "$out/campaigns/sonata-seed${RESUME_SEED}-resumed.json" \
    >"$out/logs/campaign-seed${RESUME_SEED}-resumed.log" 2>&1; then
    printf 'PASS resume seed%s\n' "$RESUME_SEED" >>"$out/status.txt"
  else
    printf 'FAIL resume seed%s\n' "$RESUME_SEED" >>"$out/status.txt"
  fi

  git_commit=$(git rev-parse HEAD)
  if [ -z "$(git status --porcelain)" ]; then
    dirty=false
  else
    dirty=true
  fi

  python3 -I - "$out" "$git_commit" "$dirty" "$SONATA_SEAT" "$CAMPAIGN_TURNS" "$RESUME_SEED" "$RESUME_TURNS" <<'PY'
import json, pathlib, sys
out = pathlib.Path(sys.argv[1])
scenarios = [line.strip() for line in (out / "scenarios.txt").read_text().splitlines() if line.strip()]
manifest = {
    "harness_version": 2,
    "git_commit": sys.argv[2],
    "working_tree_dirty": sys.argv[3] == "true",
    "profile": "release",
    "sonata_seat": int(sys.argv[4]),
    "campaign_seeds": [42, 7, 99],
    "campaign_turns": int(sys.argv[5]),
    "resume_seed": int(sys.argv[6]),
    "resume_turns": int(sys.argv[7]),
    "scenarios": scenarios,
}
(out / "manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
PY

  python3 -I "$VALIDATOR" validate --headless-bin "$DEFAULT_HEADLESS_BIN" "$out"
  echo "Sonata baseline written to $out (commit $git_commit, dirty=$dirty)" >&2
}

[ $# -ge 1 ] || usage
cmd=$1
shift
case "$cmd" in
  generate)
    [ $# -eq 1 ] || usage
    generate "$1"
    ;;
  validate)
    python3 -I "$VALIDATOR" validate --headless-bin "$DEFAULT_HEADLESS_BIN" "$@"
    ;;
  compare)
    python3 -I "$VALIDATOR" compare --headless-bin "$DEFAULT_HEADLESS_BIN" "$@"
    ;;
  *)
    usage
    ;;
esac
