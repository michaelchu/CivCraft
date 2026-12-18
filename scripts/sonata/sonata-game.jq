# Shared full-game checks for check-sonata.sh and compare-sonata.py.
def pad($n): tostring | if length < $n then . + (" " * ($n - length)) else . end;
def size($x): if $x == null then "-" else ($x * 100 | round / 100 | tostring) end;
def row($name; $ok; $detail):
  "  \($name | pad(26)) \(if $ok == null then "n/a " elif $ok then "pass" else "FAIL" end)  \($detail)";
3 as $max_losses
| 2 as $max_run
| 10 as $tolerance
| (.analytics.metrics["seats.civilizations"] // []) as $civs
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
| if $ARGS.named.format == "json" then
    {failed: [$checks[] | select(.[1] == false) | .[0]], expansion_observed: $reports}
  else
    .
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
  end
