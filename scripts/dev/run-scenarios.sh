#!/bin/sh
# Run every registered headless scenario and print a pass/fail table.
#
#   scripts/run-scenarios.sh [OUT_DIR]
#
# Builds release headless_sim once (lean build, scenarios feature), then runs
# each scenario from --list-scenarios except the generated-ai generator with
# no --turns, so every scenario runs for its own intended length. The seed is
# $SEED (default 42) and $JOBS runs go in parallel (default: CPU count).
# Reports and logs go to OUT_DIR (default: a fresh temporary directory).
# Exits non-zero if any scenario fails.
set -eu

if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
  . "$HOME/.cargo/env"
fi
cd "$(dirname "$0")/../.."

seed=${SEED:-42}
jobs=${JOBS:-$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)}
out=${1:-$(mktemp -d "${TMPDIR:-/tmp}/civcraft-scenarios.XXXXXX")}
mkdir -p "$out"

cargo build --offline --release --no-default-features --features scenarios \
  --bin headless_sim
bin=$(pwd)/target/release/headless_sim

"$bin" --list-scenarios | grep -vx 'generated-ai' >"$out/scenarios.txt"

# One run per scenario; each writes "<name> <exit status> <seconds>".
export bin out seed
xargs -P "$jobs" -n 1 sh -c '
  name=$1
  start=$(date +%s)
  if "$bin" --scenario "$name" --seed "$seed" --report-detail lean \
    --report "$out/$name.json" >"$out/$name.log" 2>&1; then
    status=0
  else
    status=$?
  fi
  echo "$name $status $(( $(date +%s) - start ))" >"$out/$name.status"
' run-scenario <"$out/scenarios.txt"

failed=0
total=0
printf '%-44s %-6s %s\n' SCENARIO RESULT SECONDS
while read -r name; do
  total=$((total + 1))
  read -r _ status seconds <"$out/$name.status"
  if [ "$status" -eq 0 ]; then
    result=pass
  else
    result=FAIL
    failed=$((failed + 1))
  fi
  printf '%-44s %-6s %s\n' "$name" "$result" "$seconds"
done <"$out/scenarios.txt"

echo "$((total - failed)) of $total scenarios passed at seed $seed; reports in $out"
if [ "$failed" -ne 0 ]; then
  echo "failed checks are listed at the end of each FAIL scenario's $out/<name>.log" >&2
  exit 1
fi
