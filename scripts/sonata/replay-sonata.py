#!/usr/bin/env python3
"""Compare one decision from a save. Both policies share a 90-second limit."""
import argparse
import json
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LIMIT_SECONDS = 90


def read_result(report, seat, requested):
    data = json.loads(report.read_text())
    run, coverage = data["run"], data["coverage"]
    scenario = run["scenario"]
    if scenario["kind"] != "saved_campaign" or scenario["agents"].get(str(seat)) != "sonata":
        raise ValueError(f"save must already have Sonata in seat {seat}")
    if run["status"] != "completed" or (run["turns_simulated"] != requested and not run["game_over"]):
        raise ValueError(f"incomplete run in {report}")
    metrics = data["analytics"]["metrics"]["seats.civilizations"]
    civ = next(item for item in metrics if item["id"] == seat)
    if (not coverage["analyzer_event_coverage_complete"] or coverage["collector_dropped_events"]
            or coverage["events_compacted_by_kind"].get("agent.trace") or civ["trace_limit_turns"]):
        raise ValueError(f"incomplete observations in {report}")
    with (report.parent / data["evidence"]["snapshots"]["path"]).open() as snapshots:
        start = json.loads(next(snapshots))
        if start["phase"] != "initial":
            raise ValueError(f"missing initial position in {report}")
        rows = []
        for line in snapshots:
            snap = json.loads(line)
            player = next(c for c in snap["civilizations"] if c["id"] == seat)
            research = next(c for c in snap["research"]["civilizations"] if c["owner"] == seat)
            settled = research.get("science_output") or {}
            # A snapshot includes the rates for the next turn. Only compare
            # science that was actually produced in the completed turn.
            turn = snap["turn"] - 1
            active = research["alive"] and player["cities"] > 0
            science = settled.get("science") if active and settled.get("turn") == turn else None
            rows.append((turn, science, player["gold"], player["cities"], player["units"]))
    if [r[0] for r in rows] != list(range(start["turn"], run["final_turn"])) or len(rows) != run["turns_simulated"]:
        raise ValueError(f"incomplete turn history in {report}")
    observed = [row[1] for row in rows if row[1] is not None]
    if len(observed) != civ["science"]["observed_turns"] or sum(observed) != civ["science"]["total"]:
        raise ValueError(f"science observations disagree in {report}")
    traces = civ["agent_traces"]
    return start, scenario["agent_profiles"][str(seat)], rows, {
        "science": sum(observed) if observed else "-", "cities lost": civ["cities_lost"],
        "upkeep losses": civ["forced_upkeep_losses"], "fallbacks": traces.get("profile_science", 0),
        "relief turns": traces.get("profile_relief", 0),
        "faults": sum(n for k, n in traces.items() if k.startswith("fault_")),
    }


def replay(args, out):
    deadline = time.monotonic() + LIMIT_SECONDS
    results = []
    for label, profile in (("control", args.control), ("candidate", args.candidate)):
        report = out / f"{label}.json"
        command = [str(args.binary.resolve()), "--load-campaign", str(args.save),
                   "--agent-profile", f"{args.seat}={profile}", "--turns", str(args.turns),
                   "--checkpoint-every", "1", "--report-detail", "lean",
                   "--analytics", "government,seats", "--report", str(report)]
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise subprocess.TimeoutExpired(command, LIMIT_SECONDS)
        with (out / f"{label}.log").open("w") as log:
            subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, timeout=remaining, check=True)
        results.append(read_result(report, args.seat, args.turns))
    control, candidate = results
    if control[0] != candidate[0] or control[1]["budgets"] != candidate[1]["budgets"]:
        raise ValueError("starting positions or planning limits differ")
    for label, (_, profile, rows, metrics) in zip(("control", "candidate"), results):
        print(label, profile["settings"]["name"], " | ".join(f"{k} {v}" for k, v in metrics.items()))
        print("".join(f"{k:>10}" for k in ("turn", "science", "gold", "cities", "units")))
        for row in rows:
            print("".join(f"{value if value is not None else '-':>10}" for value in row))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("save", type=Path)
    parser.add_argument("control", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--seat", required=True, type=int)
    parser.add_argument("--turns", default=3, type=int)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/headless_sim")
    parser.add_argument("--out", type=Path, help="new folder for the two reports")
    args = parser.parse_args()
    if args.turns < 1 or args.seat < 0:
        parser.error("give a positive turn count and a nonnegative seat")
    if args.out:
        args.out.mkdir(parents=True)
    out = args.out or Path(tempfile.mkdtemp(prefix="sonata-replay-"))
    print(f"Reports in {out}", flush=True)
    replay(args, out)


if __name__ == "__main__":
    try:
        main()
    except subprocess.TimeoutExpired:
        sys.exit(f"Stopped at the shared {LIMIT_SECONDS}-second limit. Try fewer turns.")
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"Replay failed. Check the report and log files. {error}")
