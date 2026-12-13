#!/usr/bin/env bash
# Judge a computer player by the checks of the Sonata design's "Evaluation"
# section (docs/superpowers/specs/2026-12-12-sonata-ai-design.md).
#
#   scripts/check-sonata.sh [--agent NAME] [--seeds 42,7,...] [--turns N]
#                           [--seat N] [--imagine-pair] [--jobs N] [--out DIR]
#
#   --agent NAME    registered agent to judge (default sonata)
#   --seeds LIST    comma-separated full-game seeds (default the 12 below)
#   --turns N       turns per full game (default 200)
#   --seat N        seat the agent plays; the others stay classic (default 1)
#   --imagine-pair  also run every game with --no-imagine and compare
#   --jobs N        runs in parallel (default 2)
#   --out DIR       reports and logs (default a new temporary directory)
#
# It builds release headless_sim once (lean build with the scenarios feature;
# set CARGO_BUILD_JOBS to limit the build), then:
#  1. runs every registered scenario named "<agent>-..." at seeds 42, 7 and 99,
#     each for its own intended length;
#  2. plays the full-game matrix: one game per seed, the agent in --seat and
#     classic AI in every other seat, with the `government` and `seats`
#     analyzers;
#  3. with --imagine-pair, plays the same games again with --no-imagine;
#  4. prints one table per game: each "Full games" check as pass or FAIL, then
#     score, cities and advances of every seat for reference only.
# Exits non-zero if any scenario, game run or check fails.
#
# Checks and the report fields they read (`m` = .analytics.metrics,
# `s` = the agent's record in m["seats.civilizations"]):
#   run_completed            the headless run exited 0 with status completed
#   events_complete          .coverage.analyzer_event_coverage_complete (else
#                            the counts below could miss events)
#   no_campaign_past_expiry  s.agent_traces.fault_campaign_expired == 0
#   no_unit_unassigned       s.agent_traces.fault_unassigned_unit == 0
#   no_other_agent_fault     no other s.agent_traces kind starting "fault_"
#                            (agents report their own faults through
#                            SeatTurn::trace; e.g. a disorderly campaign end)
#   no_government_flip_flop  no .findings[] of kind government_flip_flop or
#                            government_revolution_repeats_current for the seat
#   upkeep_losses_ok         s.forced_upkeep_losses (economy.upkeep_shortfall
#                            building_sale + unit_upkeep_action) <= 3
#                            (MAX_UPKEEP_LOSSES)
#   disorder_runs_ok         s.longest_disorder_streak <= 2 (turn-end
#                            snapshots of each city's disorder flag)
#   research_never_stalled   s.research_stalled_turns == 0 (turn ends with
#                            cities and no current research)
#   cities_grow_vs_classic   the agent's average city size at age 60
#                            (GROWTH_TURNS held by the nation) is at least
#                            90% (1 - GROWTH_TOLERANCE) of the classic seats'
#                            average in the same game, pooled over their
#                            cities: s.growth_size_total / s.growth_cities
#                            against the same sums over the other seats.
#                            Cities whose land cannot feed them (size limit
#                            below 6, or no food surplus with every citizen
#                            working a tile) are left out on both sides. It
#                            passes when no classic city qualifies, and fails
#                            when classic cities do and none of the agent's do.
# Not judged from the report (shown as "n/a"; an agent can report a breach
# itself as a fault_* trace): founding cities while E3 finds sites, campaigns
# ending in a capture or orderly withdrawal, and cities lost to a force seen
# THREAT_TURNS ahead without a defense. Cities lost are listed for reference.
set -eu

if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
  . "$HOME/.cargo/env"
fi
cd "$(dirname "$0")/.."

agent=sonata
# 42, 7 and 99 as the design names them, and nine more fixed here.
seeds=42,7,99,1,3,5,11,13,17,23,31,64
turns=200
seat=1
imagine_pair=0
jobs=2
out=
scenario_seeds="42 7 99"
max_upkeep_losses=3
max_disorder_run=2
growth_tolerance_percent=10

usage() {
  sed -n '2,/^set -eu/p' "$0" | sed '$d; s/^# \{0,1\}//' >&2
  exit 2
}
while [ $# -gt 0 ]; do
  case $1 in
  --agent) agent=${2:?}; shift 2 ;;
  --seeds) seeds=${2:?}; shift 2 ;;
  --turns) turns=${2:?}; shift 2 ;;
  --seat) seat=${2:?}; shift 2 ;;
  --imagine-pair) imagine_pair=1; shift ;;
  --jobs) jobs=${2:?}; shift 2 ;;
  --out) out=${2:?}; shift 2 ;;
  -h | --help) usage ;;
  *) echo "unknown option $1" >&2; usage ;;
  esac
done
case $agent in *[!a-z0-9_-]* | '') echo "bad agent name $agent" >&2; exit 2 ;; esac
for n in "$turns" "$seat" "$jobs" $(echo "$seeds" | tr , ' '); do
  case $n in *[!0-9]* | '') echo "not a number: $n" >&2; exit 2 ;; esac
done
out=${out:-$(mktemp -d "${TMPDIR:-/tmp}/civcraft-check-$agent.XXXXXX")}
mkdir -p "$out"

cargo build --offline --release --no-default-features --features scenarios \
  --bin headless_sim
bin=$(pwd)/target/release/headless_sim
export bin out agent seat turns

failed=0

# 1. Focused scenarios.
"$bin" --list-scenarios | grep "^$agent-" >"$out/scenarios.txt" || true
: >"$out/scenario-runs.txt"
while read -r name; do
  for s in $scenario_seeds; do echo "$name $s" >>"$out/scenario-runs.txt"; done
done <"$out/scenarios.txt"
if [ ! -s "$out/scenarios.txt" ]; then
  echo "== scenarios: none registered with the prefix \"$agent-\""
else
  echo "== scenarios ($(wc -l <"$out/scenarios.txt") registered, seeds $scenario_seeds)"
  xargs -P "$jobs" -n 2 sh -c '
    name=$1 seed=$2 base="$out/scenario-$1-$2"
    if "$bin" --scenario "$name" --seed "$seed" --report-detail lean \
      --report "$base.json" >"$base.log" 2>&1; then status=0; else status=$?; fi
    echo "$status" >"$base.status"
  ' run-scenario <"$out/scenario-runs.txt"
  printf '%-40s %-6s %-6s %s\n' SCENARIO SEED RESULT CHECKS
  while read -r name s; do
    base="$out/scenario-$name-$s"
    status=$(cat "$base.status")
    checks=$(jq -r '"\(.summary.scenario_checks_passed)/\(.summary.scenario_checks_total)"' \
      "$base.json" 2>/dev/null || echo "-")
    if [ "$status" -eq 0 ]; then result=pass; else result=FAIL; failed=$((failed + 1)); fi
    printf '%-40s %-6s %-6s %s\n' "$name" "$s" "$result" "$checks"
  done <"$out/scenario-runs.txt"
fi

# 2 and 3. The full-game matrix, with and without imagining.
: >"$out/game-runs.txt"
for s in $(echo "$seeds" | tr , ' '); do
  echo "$s imagine" >>"$out/game-runs.txt"
  if [ "$imagine_pair" -eq 1 ]; then echo "$s no-imagine" >>"$out/game-runs.txt"; fi
done
echo
echo "== full games: $agent in seat $seat, classic elsewhere, $turns turns, seeds $seeds"
xargs -P "$jobs" -n 2 sh -c '
  seed=$1 mode=$2 base="$out/game-$1-$2"
  set -- --seed "$seed" --turns "$turns" --seat-agent "$seat=$agent" \
    --analytics government,seats --report-detail lean --report "$base.json"
  if [ "$mode" = no-imagine ]; then set -- "$@" --no-imagine; fi
  if "$bin" "$@" >"$base.log" 2>&1; then status=0; else status=$?; fi
  echo "$status" >"$base.status"
' run-game <"$out/game-runs.txt"

# One table per game; the last line of jq output is "FAILED <n>".
game_table() { # report status
  jq -r --argjson seat "$seat" --argjson status "$2" \
    --argjson max_losses "$max_upkeep_losses" --argjson max_run "$max_disorder_run" \
    --argjson tolerance "$growth_tolerance_percent" '
    def pad($n): tostring | if length < $n then . + (" " * ($n - length)) else . end;
    def size($x): if $x == null then "-" else ($x * 100 | round / 100 | tostring) end;
    def row($name; $ok; $detail):
      "  \($name | pad(26)) \(if $ok == null then "n/a " elif $ok then "pass" else "FAIL" end)  \($detail)";
    (.analytics.metrics["seats.civilizations"] // []) as $civs
    | ($civs | map(select(.id == $seat)) | first) as $s
    | ($s.agent_traces // {}) as $t
    | ($civs | map(select(.id != $seat))) as $classic
    | ($classic | map(.growth_cities // 0) | add // 0) as $classic_cities
    | (if $classic_cities > 0
        then ($classic | map(.growth_size_total // 0) | add) / $classic_cities
        else null end) as $classic_avg
    | ($s.growth_average_size // null) as $agent_avg
    | [.findings[]? | select(.kind == "government_flip_flop"
          or .kind == "government_revolution_repeats_current")
        | select(any(.entities[]?; .kind == "civilization" and .id == $seat))] as $flips
    | ($t | to_entries | map(select((.key | startswith("fault_"))
        and .key != "fault_campaign_expired" and .key != "fault_unassigned_unit"))) as $other
    | [ ["run_completed", ($status == 0 and .run.status == "completed"),
          "exit \($status), \(.run.stop_reason // "-") at turn \(.run.final_turn // "-")"],
        ["events_complete", (.coverage.analyzer_event_coverage_complete == true),
          "dropped \(.coverage.collector_dropped_events // "-")"],
        ["no_campaign_past_expiry", (($t.fault_campaign_expired // 0) == 0),
          "\($t.fault_campaign_expired // 0) fault_campaign_expired"],
        ["no_unit_unassigned", (($t.fault_unassigned_unit // 0) == 0),
          "\($t.fault_unassigned_unit // 0) fault_unassigned_unit"],
        ["no_other_agent_fault", ($other | length == 0),
          ($other | map("\(.value) \(.key)") | join(", ") | if . == "" then "none" else . end)],
        ["no_government_flip_flop", ($flips | length == 0),
          "\($flips | length) findings (\($flips | map(.kind) | unique | join(", ")))"],
        ["upkeep_losses_ok", ($s != null and $s.forced_upkeep_losses <= $max_losses),
          "\($s.forced_upkeep_losses // "-") forced losses (max \($max_losses)), \($s.treasury_writeoffs // "-") write-offs"],
        ["disorder_runs_ok", ($s != null and $s.longest_disorder_streak <= $max_run),
          "longest run \($s.longest_disorder_streak // "-") turns (max \($max_run))\(if $s.longest_disorder_city then ", city \($s.longest_disorder_city)" else "" end)"],
        ["research_never_stalled", ($s != null and $s.research_stalled_turns == 0),
          "\($s.research_stalled_turns // "-") turns\(if $s.first_research_stall_turn then ", first at turn \($s.first_research_stall_turn)" else "" end)"],
        ["cities_grow_vs_classic",
          ($classic_avg == null
            or ($agent_avg != null and $agent_avg * 100 >= (100 - $tolerance) * $classic_avg)),
          "agent \(size($agent_avg)) over \($s.growth_cities // 0) cities, classic \(size($classic_avg)) over \($classic_cities) (need \(100 - $tolerance)%)"],
        ["keeps_founding_cities", null, "needs the agent'"'"'s E3 sites"],
        ["campaigns_end_orderly", null, "agent reports breaches as fault_*"],
        ["no_city_lost_undefended", null, "\($s.cities_lost // "-") cities lost"]
      ] as $checks
    | "  CHECK                      RESULT",
      ($checks[] | row(.[0]; .[1]; .[2])),
      "  reference only:",
      "    \("SEAT" | pad(5)) \("CIVILIZATION" | pad(14)) \("PLAYER" | pad(8)) \("ALIVE" | pad(6)) \("SCORE" | pad(6)) \("CITIES" | pad(7)) \("TECHS" | pad(6)) LOST",
      ($civs[] | "    \(.id | pad(5)) \(.name | pad(14)) \((if .id == $seat then "agent" else "classic" end) | pad(8)) \((if .alive then "yes" else "no" end) | pad(6)) \(.score | pad(6)) \(.cities | pad(7)) \(.techs | pad(6)) \(.cities_lost)"),
      "FAILED \([$checks[] | select(.[1] == false)] | length)"
  ' "$1"
}

while read -r s mode; do
  base="$out/game-$s-$mode"
  status=$(cat "$base.status")
  echo
  echo "-- seed $s, $mode ($base.json)"
  if ! jq -e . "$base.json" >/dev/null 2>&1; then
    echo "  FAIL: no report (exit $status); see $base.log"
    failed=$((failed + 1))
    continue
  fi
  game_table "$base.json" "$status" >"$base.table" || echo "FAILED 1" >>"$base.table"
  sed '$d' "$base.table"
  n=$(tail -n 1 "$base.table" | sed -n 's/^FAILED \([0-9]*\)$/\1/p')
  failed=$((failed + ${n:-1}))
done <"$out/game-runs.txt"

# Imagining earns its cost: checks passed and score, paired by seed.
if [ "$imagine_pair" -eq 1 ]; then
  echo
  echo "== imagining on vs off (checks failed, agent score)"
  printf '%-6s %-12s %-12s %s\n' SEED ON OFF BETTER
  for s in $(echo "$seeds" | tr , ' '); do
    on="$out/game-$s-imagine" off="$out/game-$s-no-imagine"
    fail_on=$(tail -n 1 "$on.table" 2>/dev/null | cut -d' ' -f2)
    fail_off=$(tail -n 1 "$off.table" 2>/dev/null | cut -d' ' -f2)
    score() {
      jq -r --argjson seat "$seat" \
        '.analytics.metrics["seats.civilizations"][]? | select(.id == $seat) | .score' "$1" \
        2>/dev/null || echo 0
    }
    score_on=$(score "$on.json") score_off=$(score "$off.json")
    better=same
    if [ "${fail_on:-99}" -lt "${fail_off:-99}" ]; then better=on
    elif [ "${fail_on:-99}" -gt "${fail_off:-99}" ]; then better=off
    elif [ "${score_on:-0}" -gt "${score_off:-0}" ]; then better=on
    elif [ "${score_on:-0}" -lt "${score_off:-0}" ]; then better=off
    fi
    printf '%-6s %-12s %-12s %s\n' "$s" "${fail_on:--}/${score_on:--}" \
      "${fail_off:--}/${score_off:--}" "$better"
  done
fi

echo
echo "reports in $out"
if [ "$failed" -ne 0 ]; then
  echo "$failed failed scenario runs and game checks" >&2
  exit 1
fi
echo "all scenarios and game checks passed"
