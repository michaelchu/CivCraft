#!/usr/bin/env python3
"""Audit six-seat Sonata batches. See docs/HEADLESS_ANALYTICS.md."""
import argparse
from collections import Counter
import csv
import json
from pathlib import Path
import re
import sys
import tomllib

RULES = Path(__file__).resolve().parents[2] / "data/rulesets/civcraft/content/units.toml"
# Stable native advance IDs in rules/native/bindings.rs.
ADVANCES = {"knight": (11, "iron"), "cavalry": (91, "saltpeter")}


def norm(name):
    return "".join(c.lower() for c in name if c.isalnum())


def rows(path):
    with path.open() as f:
        yield from map(json.loads, f)


def capacity(counts, turn, detail, known):
    info = dict(pair.split("=") for pair in detail.split())
    period = "early" if turn < 200 else "mid" if turn <= 400 else "late"
    for unit, (tech, resource) in ADVANCES.items():
        inferred, cities = map(int, info[unit].split("/"))
        actual = tech in known
        counts[f"{unit}_{period}_samples"] += 1
        counts[f"{unit}_{period}_false_positive"] += inferred and not actual
        counts[f"{unit}_{period}_false_negative"] += actual and not inferred
        if period == "mid" and actual:
            counts[f"{unit}_unlocked"] += 1
            counts[f"{unit}_available"] += cities > 0
            if not cities:
                for res in ("horses", resource):
                    counts[f"{unit}_without_{res}"] += int(info[res].split("/")[1]) == 0


def campaign(plans, turn, event, seats):
    detail = event["detail"]
    if not detail.startswith("plan "):
        return
    key = event["seat"], int(detail.split()[1])
    action = event["kind"].removeprefix("campaign_")
    if action == "launched" and turn <= 400:
        rival = int(detail.split()[5])
        if rival in seats or rival not in range(6):
            return
        if key in plans:
            raise ValueError(f"Duplicate launch {key}")
        eta = int(re.search(r"eta (\d+)", detail)[1])
        plans[key] = dict(start=turn, eta=eta, outcome="open")
    elif key in plans:
        if action == "phase" and " to siege" in detail:
            plans[key].setdefault("arrival", turn)
        if action in ("captured", "aborted", "expired", "dissolved", "ended"):
            plans[key]["outcome"] = action


def measure(snapshots, events, seats, costs):
    counts = Counter()
    plans, held, checkpoints = {}, {}, {}
    acquired = []
    for snap in snapshots:
        last = snap["turn"]
        research = snap["research"]["civilizations"]
        checkpoints[last] = {x["owner"]: set(x["known_technology_ids"]) for x in research}
        if last in (201, 301, 401):
            for i in seats:
                for key in ("score", "gold", "cities", "culture"):
                    counts[f"{key}_{last}"] += snap["civilizations"][i][key]
                output = research[i]["science_output"] or {}
                counts[f"science_{last}"] += output.get("science", 0)
                counts[f"population_{last}"] += sum(
                    city["population"] for city in snap["cities"] if city["owner"] == i
                )

    if not checkpoints or min(checkpoints) != 1:
        raise ValueError("A turn-one snapshot is required")
    known = {i: techs.copy() for i, techs in checkpoints[1].items()}
    pending = sorted(checkpoints, reverse=True)
    for event in events:
        turn, kind, data = event["turn"], event["kind"], event["payload"]
        # A checkpoint can follow some same-turn trades. Require an exact
        # match at a boundary in the event stream on that turn.
        while pending and pending[-1] < turn:
            checkpoint = pending.pop()
            if known != checkpoints[checkpoint]:
                raise ValueError(f"Research replay differs at turn {checkpoint}")
        if pending and pending[-1] == turn and known == checkpoints[turn]:
            pending.pop()
        if kind == "agent.trace_limit":
            raise ValueError("Truncated agent trace")
        if kind == "research.technology_changed" and data["owner"] in known:
            techs = known[data["owner"]]
            if data["action"] == "acquired":
                techs.add(data["technology_id"])
            elif data["action"] == "lost":
                techs.discard(data["technology_id"])
            else:
                raise ValueError(data["action"])
        if kind == "agent.trace" and data["kind"] == "strategic_capacity":
            capacity(counts, turn, data["detail"], known[data["seat"]])
        if turn < 200:
            continue
        if kind == "agent.trace" and data["kind"].startswith("campaign_"):
            campaign(plans, turn, data, seats)
        if kind != "lifecycle.changed":
            continue
        if data["event"] in ("city_transferred", "city_destroyed"):
            city = data["city"]["id"]
            if city in held:
                held.pop(city)["lost"] = turn
            if turn <= 400 and data["event"] == "city_transferred" and data["reason"] == "conquest":
                old = data["city"]["owner"]
                if old in range(6) and old not in seats and data["new_owner"] in seats:
                    held[city] = dict(start=turn, lost=None)
                    acquired.append(held[city])
        if turn <= 400 and data["event"] == "unit_created" and data["origin"]["source"] == "built":
            unit = data["unit"]
            if unit["owner"] in seats:
                combat, shields = costs[norm(unit["kind"])]
                counts["built"] += 1
                counts["unit_shields"] += shields
                if combat:
                    counts["combat_built"] += 1
                    counts["combat_shields"] += shields
    if any(known != checkpoints[t] for t in pending):
        raise ValueError("Incomplete research replay")
    counts["takes"] = len(acquired)
    for n in (10, 20, 40):
        for city in acquired:
            end = city["start"] + n
            if end < last:
                counts[f"eligible{n}"] += 1
                counts[f"held{n}"] += city["lost"] is None or city["lost"] > end
    counts["launched"] = len(plans)
    for plan in plans.values():
        counts["outcome_" + plan["outcome"]] += 1
        if "arrival" in plan:
            actual = plan["arrival"] - plan["start"]
            counts["siege"] += 1
            counts["actual_sum"] += actual
            counts["eta_sum"] += plan["eta"]
            counts["late"] += actual > plan["eta"]
            counts["absolute_error_sum"] += abs(actual - plan["eta"])
    return counts


def analyze(report, seats, costs):
    data = json.loads(report.read_text())
    run = data["run"]
    if (run["scenario"]["agents"] != {str(i): "sonata" for i in seats}
            or run["status"] != "completed" or run["stop_reason"] != "game_over"
            or data["coverage"]["collector_dropped_events"]):
        raise ValueError(f"Unexpected seats or incomplete report {report}")
    snapshots, events = (
        rows(report.parent / data["evidence"][name]["path"]) for name in ("snapshots", "events")
    )
    return dict(seed=run["configuration"]["seed"], **measure(snapshots, events, seats, costs))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("batches", type=Path, nargs="+", help="roots with original/ and reverse/")
    args = parser.parse_args()
    with RULES.open("rb") as f:
        units = tomllib.load(f)["units"]
    stats = ("attack", "defense", "bombard_strength")
    costs = {norm(u["name"]): (any(u.get(k, 0) > 0 for k in stats), u["cost_shields"]) for u in units}
    results = []
    expected = None
    for group in args.batches:
        for rev, batch in enumerate(("original", "reverse")):
            seeds = set()
            for report in sorted((group / batch).glob("*/report.json")):
                result = analyze(report, range(rev, 6, 2), costs)
                if result["seed"] in seeds:
                    raise ValueError(f"Duplicate seed in {report}")
                seeds.add(result["seed"])
                results.append(dict(condition=str(group), batch=batch, **result))
            if not seeds or (expected is not None and seeds != expected):
                raise ValueError(f"Missing or unmatched seeds in {group / batch}")
            expected = seeds
    fields = list(dict.fromkeys(k for row in results for k in row))
    writer = csv.DictWriter(sys.stdout, fieldnames=fields, restval=0)
    writer.writeheader()
    writer.writerows(results)


if __name__ == "__main__":
    main()
