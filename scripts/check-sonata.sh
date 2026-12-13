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
#   no_campaign_past_expiry  no campaign still running past its expiry at
#                            the end of the run (s.campaigns.dangling, from
#                            the agent's campaign_launched/end reports) and
#                            s.agent_traces.fault_campaign_expired == 0
#   no_unit_unassigned       s.agent_traces.fault_unassigned_unit == 0
#   no_other_agent_fault     no other s.agent_traces kind starting "fault_"
#                            (agents report their own faults through
#                            SeatTurn::trace)
#   traces_complete          s.trace_limit_turns == 0: no turn passed the
#                            256-report limit, after which later reports
#                            (a fault among them) are dropped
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
#   keeps_founding_cities    s.expansion.stalled_reviews == 0: at no
#                            strategy review that chose Expand after a review
#                            that also chose Expand, with a city able to
#                            build a Settler at both, did the seat have none
#                            alive or in production and no city founded
#                            since the earlier review
#   campaigns_end_orderly    every campaign launched ends in a capture or an
#                            orderly withdrawal: s.campaigns.destroyed_piecemeal
#                            == 0 (no campaign that brought no unit home,
#                            none alive at its end and none given another job
#                            while it ran, after losing members on two or
#                            more turns: it stayed in the field while its
#                            losses mounted), no dangling campaign (running
#                            past its expiry at the end of the run) and no end
#                            report without a launch. A force lost all in one
#                            turn had no turn to withdraw; it is counted
#                            (destroyed) but does not fail
#   no_city_lost_undefended  s.cities_lost_undefended == 0: no city lost
#                            within THREAT_TURNS (2) of a city_threat report
#                            (a seen enemy at war could reach it) unless a
#                            report of that run says defended 1 (a defender
#                            standing or on its way, or a defender or Walls
#                            in production)
# The last three read the agent's expansion, campaign and city_threat
# reports (Sonata's sonata/audit.rs; see the seats analyzer). For an agent
# that makes no `expansion` report they are not run and are listed, with
# the reference figures, under "not judged".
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
    | ($s.campaigns // {}) as $c
    | ($s.expansion // {}) as $e
    | (($t.expansion // 0) > 0) as $reports
    | ([ ["run_completed", ($status == 0 and .run.status == "completed"),
          "exit \($status), \(.run.stop_reason // "-") at turn \(.run.final_turn // "-")"],
        ["events_complete", (.coverage.analyzer_event_coverage_complete == true),
          "dropped \(.coverage.collector_dropped_events // "-")"],
        ["traces_complete", ($s != null and $s.trace_limit_turns == 0),
          "\($s.trace_limit_turns // "-") turns over the report limit"],
        ["no_campaign_past_expiry",
          ((($t.fault_campaign_expired // 0) == 0) and (($c.dangling // []) | length == 0)),
          "\(($c.dangling // []) | length) dangling, \($t.fault_campaign_expired // 0) fault_campaign_expired"],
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
          "agent \(size($agent_avg)) over \($s.growth_cities // 0) cities, classic \(size($classic_avg)) over \($classic_cities) (need \(100 - $tolerance)%)"]
      ]
      + (if $reports then [
        ["keeps_founding_cities", (($e.stalled_reviews // 0) == 0),
          "\($e.stalled_reviews // 0) stalled of \($e.expand_reviews // 0) Expand reviews\(if $e.first_stall_turn then ", first at turn \($e.first_stall_turn)" else "" end); \($e.cities_founded // 0) founded"],
        ["campaigns_end_orderly",
          ($c.destroyed_piecemeal == 0 and (($c.dangling // []) | length == 0) and (($c.unmatched_ends // 0) == 0)),
          "\($c.launched // 0) launched: \($c.captured // 0) captured, \($c.withdrawn // 0) withdrawn, \($c.destroyed // 0) destroyed (\($c.destroyed_piecemeal // "-") piecemeal), \($c.running // 0) running, \(($c.dangling // []) | length) dangling, \($c.unmatched_ends // 0) unmatched"],
        ["no_city_lost_undefended", (($s.cities_lost_undefended // 0) == 0),
          "\($s.cities_lost // 0) lost, \($s.cities_lost_seen // 0) seen coming, \($s.cities_lost_undefended // 0) undefended"]
      ] else [] end)) as $checks
    | (if $reports then [] else [
        "keeps_founding_cities, campaigns_end_orderly, no_city_lost_undefended: not run (no expansion reports)"
      ] end) as $unjudged
    | "  CHECK                      RESULT",
      ($checks[] | row(.[0]; .[1]; .[2])),
      "  not judged (reference only):",
      ($unjudged[] | "    \(.)"),
      "    cities lost \($s.cities_lost // "-"); longest Expand stretch without founding \($e.longest_expand_gap // "-") turns; reviews finding sites outside Expand \($e.other_reviews_with_sites // "-")",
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

# Imagining earns its cost: checks passed and score, paired by seed. The
# design keeps imagining when the runs with it are better (fewer failed
# checks, or as few and a higher score) in at least IMAGINE_WIN_SHARE (60%)
# of the paired games; a tie or a missing run is not a win.
if [ "$imagine_pair" -eq 1 ]; then
  echo
  echo "== imagining on vs off (checks failed/agent score)"
  printf '%-6s %-12s %-12s %s\n' SEED ON OFF BETTER
  score() {
    jq -r --argjson seat "$seat" \
      '.analytics.metrics["seats.civilizations"][]? | select(.id == $seat) | .score' "$1" \
      2>/dev/null | grep . || true
  }
  wins=0 losses=0 ties=0 missing=0
  for s in $(echo "$seeds" | tr , ' '); do
    on="$out/game-$s-imagine" off="$out/game-$s-no-imagine"
    fail_on=$(tail -n 1 "$on.table" 2>/dev/null | sed -n 's/^FAILED \([0-9]*\)$/\1/p')
    fail_off=$(tail -n 1 "$off.table" 2>/dev/null | sed -n 's/^FAILED \([0-9]*\)$/\1/p')
    score_on=$(score "$on.json") score_off=$(score "$off.json")
    if [ -z "$fail_on" ] || [ -z "$fail_off" ] || [ -z "$score_on" ] || [ -z "$score_off" ]; then
      better=missing missing=$((missing + 1))
    elif [ "$fail_on" -lt "$fail_off" ]; then better=on
    elif [ "$fail_on" -gt "$fail_off" ]; then better=off
    elif [ "$score_on" -gt "$score_off" ]; then better=on
    elif [ "$score_on" -lt "$score_off" ]; then better=off
    else better=tie
    fi
    case $better in
    on) wins=$((wins + 1)) ;; off) losses=$((losses + 1)) ;; tie) ties=$((ties + 1)) ;;
    esac
    printf '%-6s %-12s %-12s %s\n' "$s" "${fail_on:--}/${score_on:--}" \
      "${fail_off:--}/${score_off:--}" "$better"
  done
  pairs=$((wins + losses + ties + missing))
  echo "on better $wins, off better $losses, tied $ties, missing $missing, of $pairs pairs"
  # wins / pairs >= 60%, missing pairs counted against.
  if [ "$pairs" -gt 0 ] && [ $((wins * 100)) -ge $((pairs * 60)) ]; then
    echo "imagining earns its cost: on better in $wins of $pairs (IMAGINE_WIN_SHARE 60%)"
  else
    echo "imagining does not earn its cost: on better in $wins of $pairs (needs 60%)"
  fi
fi

echo
echo "reports in $out"
if [ "$failed" -ne 0 ]; then
  echo "$failed failed scenario runs and game checks" >&2
  exit 1
fi
echo "all scenarios and game checks passed"
