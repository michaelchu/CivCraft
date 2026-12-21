"""Create a portable, offline timeline from one or more lean headless reports."""
import argparse
import json
import re
from collections import Counter, defaultdict
from pathlib import Path

# No world snapshots, opponents' private decisions or other game state are
# needed to explain a seat. A page contains a separate timeline per seat.
RECORDS = {
    "director", "director_evidence", "civilization_strategy", "research_route",
    "city_roles", "victory_plan", "regional_command", "director_trade",
    "war_declared", "war_declared_on_us", "peace_made", "operation_forecast",
    "campaign_launched", "campaign_aborted", "campaign_captured", "campaign_ended",
    "campaign_expired", "coastal_watch",
    "amphibious_assault", "space_launch", "research_goal", "production_prompt",
    "support_budget", "war_readiness", "war_deferred", "deal_proposed",
}


def actions(row, technologies):
    """Each entry refers to the acting seat's own pieces or cities."""
    kind = row["kind"]
    p = row["payload"]
    if kind == "production.completed":
        owner = next(e["id"] for e in row["entities"] if e["kind"] == "civilization")
        yield owner, "Produced", p["item"]
    elif kind in ("military.combat", "military.bombard"):
        verb = "Attacked with" if kind == "military.combat" else "Bombarded with"
        yield p["attacker_owner"], verb, p["attacker_kind"]
        if kind == "military.combat":
            yield p["defender_owner"], "Defended with", p["defender_kind"]
    elif kind == "research.technology_changed" and p["action"] == "acquired":
        tech = technologies.get(p["technology_id"], str(p["technology_id"]))
        yield p["owner"], "Acquired", tech + " (" + p["source"] + ")"
    elif kind == "lifecycle.changed" and p["event"] == "city_transferred" and p["reason"] == "conquest":
        yield p["city"]["owner"], "Lost", p["city"]["name"]
        yield p["new_owner"], "Took", p["city"]["name"]


def campaigns(path):
    report = json.loads(path.read_text(encoding="utf-8"))
    run = report["run"]
    if run["status"] != "completed":
        raise ValueError("Finish the headless run before generating a timeline")
    if report["coverage"]["collector_dropped_events"]:
        raise ValueError("Incomplete timeline. Rerun with a larger event budget")
    if run["configuration"]["report_detail"] != "lean":
        raise ValueError("Use --report-detail lean so trace strings are available")
    seats = defaultdict(lambda: defaultdict(list))
    activity = defaultdict(lambda: defaultdict(lambda: defaultdict(Counter)))
    technologies = {t["id"]: t["name"] for t in report.get("technology_catalog", [])}
    evidence = report["evidence"]["events"]
    stream = (path.parent / evidence["path"]).resolve()
    if path.parent.resolve() not in stream.parents:
        raise ValueError("The events file must be inside the report directory")
    seen = 0
    with stream.open(encoding="utf-8") as source:
        for seen, line in enumerate(source, 1):
            row = json.loads(line)
            if row["kind"] == "agent.trace_limit":
                raise ValueError("The turn trace limit was reached. Timeline incomplete")
            if row["kind"] != "agent.trace":
                for owner, verb, item in actions(row, technologies):
                    activity[owner][row["turn"]][verb][item] += 1
                continue
            event = row["payload"]
            if event["kind"] in RECORDS:
                seats[event["seat"]][row["turn"]].append([event["kind"], event["detail"]])
    if seen != evidence["records"] or stream.stat().st_size != evidence["bytes"]:
        raise ValueError("Events file differs from the report. Check the adjacent run directory")
    for seat, turns in sorted(seats.items()):
        if not any(k == "director" for events in turns.values() for k, _ in events):
            continue
        name = "Unknown"
        traits = ""
        for events in turns.values():
            for k, text in events:
                if k == "director_evidence" and (m := re.search(r'identity=Some\("(.+?)"\)', text)):
                    name = m.group(1).replace("_", " ").title()
                if k == "civilization_strategy" and (m := re.search(r"traits=(\S+)", text)):
                    traits = m.group(1).replace(",", " · ").title()
        seed = run["configuration"].get("seed")
        label = f"{name}  ·  Seat {seat}  ·  Seed {seed}" if not run["configuration"].get("load_campaign") else f"{name}  ·  Seat {seat}  ·  Replay"
        yield {
            "label": label, "traits": traits, "seed": seed, "seat": seat,
            "turns": sorted(turns.items()), "activity": activity[seat],
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", nargs="+", type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    try:
        campaigns_by_seat = [item for path in args.reports for item in campaigns(path)]
    except (OSError, ValueError, KeyError) as exc:
        parser.error(str(exc))
    if not campaigns_by_seat:
        parser.error("No director traces found. Assign a sonata-director seat and retain agent events.")
    data = json.dumps(campaigns_by_seat, separators=(",", ":")).replace("<", r"\u003c")
    page = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    try:
        with args.out.open("x", encoding="utf-8") as dest:
            dest.write(page.replace("__CAMPAIGNS__", data))
    except OSError as exc:
        parser.error(str(exc))
    print(f"{len(campaigns_by_seat)} seat timelines in {args.out}")


if __name__ == "__main__":
    main()
