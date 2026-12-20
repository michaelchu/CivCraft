#!/usr/bin/env python3
"""Compare Sonata policies from identical starts. See docs/SONATA_PROFILES.md."""
import argparse
import csv
import hashlib
import json
import shutil
import statistics
import subprocess
import sys
import tempfile
from collections import defaultdict, deque
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CHECKS = ROOT / "scripts/sonata/sonata-game.jq"
SEEDS = "42,7,99,1,3,5,11,13,17,23,31,64"
CAMPAIGNS = ("launched", "captured", "withdrawn", "destroyed", "running")
DEFENCE = ("warned_losses", "losses_below_need", "losses_no_standing", "losses_relying_on_arrivals",
           "losses_without_timely_response", "losses_readiness_unknown")
RELIEF = ("warnings", "warnings_below_need", "warnings_empty", "warnings_relying_on_arrivals",
          "relief_sent", "relief_arrived", "relief_refused")
CIVIC_BUILDS = ("courthouses", "forbidden_palaces")
SCIENCE = ("science_turns", "science_total", "zero_science_turns")
TRACES = ("profile_rates", "profile_science", "profile_garrison", "profile_launch", "profile_government",
          "profile_relief", "campaign_bombarded",
          "campaign_siege_imagined", "deal_proposed", "deal_accepted", "peace_made",
          "war_declared", "war_declared_on_us", "defence_short", "defence_unaffordable")


def arguments():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profiles", type=Path, nargs="*", help="candidate TOML files")
    parser.add_argument("--baseline", type=Path, help="default: built-in Sonata")
    parser.add_argument("--classic", action="store_true", help="also compare every arm to Classic in the same seat")
    parser.add_argument("--seeds", default=SEEDS, help="comma-separated seeds")
    parser.add_argument("--seats", default="1", help="cycle these tiny-map seats over the seeds")
    parser.add_argument("--landforms", default="continents", help="cycle these landforms over the seeds")
    parser.add_argument("--turns", type=int, default=200)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--out", type=Path, help="new output directory")
    parser.add_argument("--binary", type=Path, help="use an already built release headless_sim")
    args = parser.parse_args()
    if not args.profiles and not args.classic:
        parser.error("supply at least one candidate or --classic")
    try:
        seeds = list(map(int, args.seeds.split(",")))
        seats = list(map(int, args.seats.split(",")))
    except ValueError:
        parser.error("seeds and seats must be comma-separated integers")
    lands = args.landforms.split(",")
    if not set(lands) <= {"continents", "pangaea", "archipelago"}:
        parser.error("unknown landform")
    if not set(seats) <= set(range(4)) or not all(0 <= seed < 2**64 for seed in seeds):
        parser.error("expected seats 0–3 and unsigned 64-bit seeds")
    if len(set(seeds)) != len(seeds) or args.turns <= 0 or args.jobs <= 0:
        parser.error("use unique seeds, positive turns and positive jobs")
    args.cases = [(seed, seats[i % len(seats)], lands[i % len(lands)]) for i, seed in enumerate(seeds)]
    return args


def play(binary, out, turns, job):
    (seed, seat, land), arm, path = job
    stem = f"{seed}-{seat}-{land}-{arm}"
    report = out / (stem + ".json")
    command = [str(binary), "--map-size", "tiny", "--seed", str(seed), "--landform", land,
               "--turns", str(turns), "--analytics", "government,seats",
               "--trace-max-events", "250000", "--trace-max-bytes", "134217728",
               "--report-detail", "lean", "--report", str(report)]
    if arm != "classic":
        command += ["--seat-agent", f"{seat}=sonata"]
    if path:
        command += ["--agent-profile", f"{seat}={path}"]
    with (out / (stem + ".log")).open("w") as log:
        status = subprocess.run(command, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT).returncode
    if status:
        raise ValueError(f"{stem} failed (exit {status}), see {stem}.log")
    return read_game(report, turns, job)


def defence_metrics(losses, warnings):
    """Join each loss to the last city_threat in the analyzer's warning interval."""
    if losses is None:  # Classic has no corresponding seat reports.
        return dict.fromkeys(DEFENCE)
    result = dict.fromkeys(DEFENCE, 0)
    for loss in losses:
        if not loss["seen"]:
            continue
        latest = next((w for w in reversed(warnings.get(loss["city"], []))
                       if loss["warned_from"] <= w[0] <= loss["turn"]), None)
        if latest is None:
            raise ValueError(f"missing warning for city {loss['city']} lost on turn {loss['turn']}")
        _, need, standing, coming = latest
        present = loss.get("defenders_present")
        relief = loss.get("timely_relief")
        production = loss.get("production_in_time")
        if None in (present, relief, production):
            result["losses_readiness_unknown"] += 1
        elif not (present or relief or production):
            result["losses_without_timely_response"] += 1
        result["warned_losses"] += 1
        result["losses_below_need"] += standing < need
        result["losses_no_standing"] += standing == 0
        result["losses_relying_on_arrivals"] += standing < need <= standing + coming
    return result


def event_metrics(report, seat, coverage, evidence, losses):
    """Find exact dates even when several events fall between snapshots."""
    required = {"government.changed", "military.bombard", "production.completed", "settlement.city_founded"}
    agent = losses is not None
    compacted = coverage["events_compacted_by_kind"]
    sidecar = report.parent / evidence["path"]
    if (coverage["collector_dropped_events"] or any(compacted.get(k) for k in required)
            or (agent and compacted.get("agent.trace"))
            or coverage["events_not_retained"] != sum(compacted.values())
            or sidecar.stat().st_size != evidence["bytes"]):
        raise ValueError(f"incomplete event data in {report}")
    result = dict(first_adoption=None, first_settler=None, second_founding=None, city_bombards=0, other_bombards=0)
    result.update(dict.fromkeys(RELIEF, 0 if agent else None))
    result.update(dict.fromkeys(CIVIC_BUILDS, 0))
    warnings = defaultdict(list)
    founded = 0
    with sidecar.open() as events:
        for line in events:
            trace = agent and ('"city_threat"' in line or '"profile_relief"' in line)
            if not trace and not any(kind in line for kind in required):
                continue
            event = json.loads(line)
            content = event["payload"]
            if trace and event["kind"] == "agent.trace" and content["seat"] == seat:
                fields = content["detail"].split()
                counts = dict(zip(fields[::2], fields[1::2]))
                if content["kind"] == "city_threat":
                    need, here, coming = (int(counts[k]) for k in ("need", "standing", "coming"))
                    result["warnings"] += 1
                    result["warnings_below_need"] += here < need
                    result["warnings_empty"] += here == 0
                    result["warnings_relying_on_arrivals"] += here < need <= here + coming
                    warnings[int(counts["city"])].append((event["turn"], need, here, coming))
                elif content["kind"] == "profile_relief":
                    sent, arrived, refused = (int(counts[k]) for k in ("sent", "arrived", "refused"))
                    if min(sent, arrived, refused) < 0 or arrived > sent:
                        raise ValueError(f"inconsistent reinforcement counts in {report}")
                    result["relief_sent"] += sent
                    result["relief_arrived"] += arrived
                    result["relief_refused"] += refused
            if event["kind"] == "government.changed" and content["owner"] == seat:
                if content["reason"] == "adopted" and result["first_adoption"] is None:
                    result["first_adoption"] = event["turn"]
            if event["kind"] == "military.bombard" and content["attacker_owner"] == seat:
                result["other_bombards" if content["city_id"] is None else "city_bombards"] += 1
            if event["kind"] in ("production.completed", "settlement.city_founded"):
                if not any(e["kind"] == "civilization" and e["id"] == seat for e in event["entities"]):
                    continue
                if event["kind"] == "settlement.city_founded":
                    founded += 1
                    if founded == 2:
                        result["second_founding"] = event["turn"]
                elif content["item"] == "Settler" and result["first_settler"] is None:
                    result["first_settler"] = event["turn"]
                elif content["item"] == "Courthouse":
                    result["courthouses"] += 1
                elif content["item"] == "Forbidden Palace":
                    result["forbidden_palaces"] += 1
    result.update(defence_metrics(losses, warnings))
    return result


def read_game(report, turns, job):
    (seed, seat, land), arm, path = job
    data = json.loads(report.read_text())
    run = data["run"]
    config = run["configuration"]
    classic = arm == "classic"
    agents = {} if classic else {str(seat): "sonata"}
    if (run["status"] != "completed" or run["scenario"].get("agents", {}) != agents
            or run["scenario"]["kind"] != "generated" or config["load_campaign"] is not None
            or config["seed"] != seed or config["requested_turns"] != turns
            or config["map_size"] != "tiny" or config["world_settings"]["landform"] != land
            or config.get("agent_profile_files", {}) != ({str(seat): str(path)} if path else {})
            or (run["turns_simulated"] != turns and not run["game_over"])):
        raise ValueError(f"incomplete or mismatched game in {report}")
    judged = json.loads(subprocess.check_output([
        "jq", "--arg", "format", "json", "--argjson", "seat", str(seat),
        "--argjson", "status", "0", "-f", str(report.parent / CHECKS.name), str(report)]))
    failed = judged["failed"]
    if {"events_complete", "traces_complete"} & set(failed) or (not classic and not judged["expansion_observed"]):
        raise ValueError(f"incomplete observations in {report}")
    metrics = data["analytics"]["metrics"]
    civs = metrics["seats.civilizations"]
    s = next(c for c in civs if c["id"] == seat)
    result = run.get("game_result")
    winner = result["winner"] if result else None
    if bool(run["game_over"]) != bool(result) or (result and not result["kind"]):
        raise ValueError(f"missing or inconsistent victory data in {report}")
    if winner is not None and winner not in {c["id"] for c in civs}:
        raise ValueError(f"unknown winning seat in {report}")
    profile = None if classic else run["scenario"]["agent_profiles"][str(seat)]
    with (report.parent / data["evidence"]["snapshots"]["path"]).open() as snapshots:
        start = json.loads(next(snapshots))
        last = deque(enumerate(snapshots, 2), maxlen=1)
        count, line = last[0] if last else (1, None)
        end = json.loads(line) if line else start
    units = [u["kind"] for u in end["units"] if u["owner"] == seat]
    if (count != data["evidence"]["snapshots"]["records"] or start["phase"] != "initial"
            or end["turn"] != run["final_turn"] or len(units) != s["units"]):
        raise ValueError(f"incomplete snapshot data in {report}")
    # Only the test seat changes controller. Classic publishes its own strategy
    # assessment here, while agent seats have none.
    next(c for c in start["civilizations"] if c["id"] == seat).pop("strategy", None)
    identity = (seed, seat, start["civilizations"], start["units"], start["cities"], start["research"],
                start["diplomacy"], config["map_size"], config["map_generator"],
                config["world_settings"], config.get("imagining", True))
    row = dict(seed=seed, seat=seat, landform=land, arm=arm, profile="classic" if classic else profile["settings"]["name"],
               turns=run["turns_simulated"], game_over=run["game_over"], seconds=run["elapsed_seconds"],
               victory=result["kind"] if result else None, winner=winner,
               won=winner == seat if winner is not None else None,
               rank=1 + sum(c["score"] > s["score"] for c in civs),
               government=next((g["current"] for g in metrics["government.nations"]
                                if g["owner"] == seat), "eliminated"),
               spearmen=units.count("Spearman"),
               workers=units.count("Worker"), settlers=units.count("Settler"),
               other_units=sum(u not in ("Worker", "Settler") for u in units),
               founded=s["expansion"]["cities_founded"],
               longest_expand_gap=s["expansion"]["longest_expand_gap"],
               stalled_reviews=s["expansion"]["stalled_reviews"],
               stalled_review_turns=s["expansion"].get("stalled_review_turns"),
               stalled_on_wonders=s["expansion"].get("stalled_on_wonders"),
               taken=sum(loss["new_owner"] == seat for c in civs if c["id"] != seat
                         for loss in c["city_losses"]), failed=None if classic else " ".join(failed))
    row.update(event_metrics(report, seat, data["coverage"], data["evidence"]["events"],
                             None if classic else s["city_losses"]))
    if not classic and row["warnings"] != s["agent_traces"].get("city_threat", 0):
        raise ValueError(f"missing city warnings in {report}")
    # Earlier versions only reported whether a research target was selected.
    science = s.get("science", {})
    row.update(science_turns=science.get("observed_turns"), science_total=science.get("total"),
               zero_science_turns=science.get("zero_turns"),
               longest_zero_science_streak=science.get("longest_zero_streak"),
               longest_zero_science_start=science.get("longest_zero_start"))
    for key in ("name", "score", "alive", "cities", "cities_lost", "units", "techs", "gold",
                "growth_cities", "growth_size_total", "growth_average_size", "research_stalled_turns",
                "forced_upkeep_losses", "longest_disorder_streak", "cities_lost_undefended"):
        row[key] = s[key]
    for key in CAMPAIGNS:
        row[key] = None if classic else s["campaigns"][key]
    for key in TRACES:
        row[key] = None if classic else s["agent_traces"].get(key, 0)
    if classic:
        # Missing agent-only telemetry cannot establish zero campaigns or stalls.
        for key in ("cities_lost_undefended", "longest_expand_gap", "stalled_reviews",
                    "stalled_review_turns", "stalled_on_wonders"):
            row[key] = None
    checks = "control" if classic else row["failed"] or "pass"
    print(f"{report.stem} score {s['score']} checks {checks}", flush=True)
    return row, identity, profile


def compare(base, candidate):
    a, start_a, policy_a = base
    b, start_b, policy_b = candidate
    classic = a["arm"] == "classic"
    if (start_a != start_b or a["name"] != b["name"]
            or (not classic and policy_a["budgets"] != policy_b["budgets"])):
        raise ValueError(f"starting state or budget differs at seed {a['seed']}")
    pair = {k: b[k] for k in ("seed", "seat", "landform", "name", "arm", "profile")}
    pair.update(reference_won=a["won"], candidate_won=b["won"])
    if not classic:
        failed_a, failed_b = (set(x["failed"].split()) for x in (a, b))
        pair.update(new_failures=" ".join(sorted(failed_b - failed_a)),
                    cleared=" ".join(sorted(failed_a - failed_b)))
    for key in ("score", "rank", "alive", "cities", "founded", "taken", "cities_lost", "units",
                "spearmen", "workers", "settlers", "other_units", "gold", "cities_lost_undefended",
                "first_adoption", "first_settler", "second_founding", "growth_average_size",
                "research_stalled_turns", *SCIENCE, "longest_zero_science_streak", "stalled_reviews",
                "stalled_review_turns", "stalled_on_wonders", "city_bombards", "other_bombards",
                "techs", *CAMPAIGNS, *DEFENCE, *RELIEF, *CIVIC_BUILDS, *TRACES,
                "forced_upkeep_losses", "longest_disorder_streak", "seconds"):
        pair[key + "_delta"] = b[key] - a[key] if None not in (a[key], b[key]) else None
    return pair


def write_csv(path, rows):
    with path.open("w", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0])
        writer.writeheader()
        writer.writerows(rows)


def changes(baseline, candidate):
    """Compare the resolved values. Names and derived ceilings are not knobs."""
    result = {}
    for section, settings in baseline["settings"].items():
        if isinstance(settings, dict):
            for key, before in settings.items():
                after = candidate["settings"][section][key]
                if before != after:
                    result[f"{section}.{key}"] = {"baseline": before, "candidate": after}
    return result


def summarize(reference, rows):
    """Keep the distribution of paired changes alongside each total."""
    delta = [p["score_delta"] for p in rows]
    decided = [p for p in rows if p["reference_won"] is not None and p["candidate_won"] is not None]
    result = dict(reference=reference, arm=rows[0]["arm"], profile=rows[0]["profile"],
                  games=len(rows), higher=sum(d > 0 for d in delta), tied=delta.count(0),
                  lower=sum(d < 0 for d in delta), min_delta=min(delta),
                  median_delta=statistics.median(delta), max_delta=max(delta),
                  decided_pairs=len(decided),
                  reference_wins=sum(p["reference_won"] for p in decided) if decided else None,
                  candidate_wins=sum(p["candidate_won"] for p in decided) if decided else None,
                  new_eliminations=sum(p["alive_delta"] < 0 for p in rows),
                  avoided_eliminations=sum(p["alive_delta"] > 0 for p in rows),
                  new_failed_games=None, cleared_games=None)
    if reference != "classic":
        result["new_failed_games"] = sum(bool(p["new_failures"]) for p in rows)
        result["cleared_games"] = sum(bool(p["cleared"]) for p in rows)
    for key in ("score", "techs", "rank", "alive", "cities", "founded", "taken", "cities_lost",
                "units", "other_units", "research_stalled_turns", "forced_upkeep_losses",
                "city_bombards", *CAMPAIGNS, *DEFENCE, *RELIEF, *CIVIC_BUILDS, *SCIENCE):
        values = [p[key + "_delta"] for p in rows]
        result[key + "_delta"] = None if None in values else sum(values)
    return result


def main():
    args = arguments()
    if not shutil.which("jq"):
        raise ValueError("jq is required to run the shared game checks")
    if args.out:
        out = args.out.resolve()
        out.mkdir(parents=True)
    else:
        out = Path(tempfile.mkdtemp(prefix="sonata-"))
    print(f"Reports in {out}", flush=True)
    files = {}
    for arm, path in enumerate([args.baseline] + args.profiles):
        files[arm] = out / f"{arm}.toml" if path else None
        if path:
            shutil.copyfile(path, files[arm])
    binary = args.binary
    if not binary:
        subprocess.run(["cargo", "build", "--offline", "--release", "--no-default-features",
                        "--features", "scenarios", "--bin", "headless_sim"], cwd=ROOT, check=True)
        binary = ROOT / "target/release/headless_sim"
    # Freeze the executable so another build cannot change the second half of a pair.
    executable = out / "headless_sim"
    shutil.copy(binary, executable)
    shutil.copyfile(CHECKS, out / CHECKS.name)
    manifest = dict(binary_sha256=hashlib.sha256(executable.read_bytes()).hexdigest(),
                    checks_sha256=hashlib.sha256((out / CHECKS.name).read_bytes()).hexdigest(),
                    arguments=sys.argv[1:], cases=args.cases, profiles={}, changes={}, classic_control=args.classic)
    jobs = [(case, arm, path) for case in args.cases for arm, path in files.items()]
    if args.classic:
        jobs.extend((case, "classic", None) for case in args.cases)
    results = {}
    with ThreadPoolExecutor(args.jobs) as pool:
        futures = [pool.submit(play, executable, out, args.turns, job) for job in jobs]
        try:
            for future in as_completed(futures):
                row, identity, profile = future.result()
                if profile is not None and manifest["profiles"].setdefault(row["arm"], profile) != profile:
                    raise ValueError(f"policy changed within arm {row['arm']}")
                results[row["seed"], row["arm"]] = (row, identity, profile)
        except Exception:
            for future in futures:
                future.cancel()
            raise
    pairs = [compare(results[seed, 0], results[seed, arm]) for arm in files if arm
             for seed, _, _ in args.cases]
    controls = [compare(results[seed, "classic"], results[seed, arm]) for arm in files
                for seed, _, _ in args.cases] if args.classic else []
    write_csv(out / "games.csv", [results[case[0], arm][0] for case, arm, _ in jobs if arm != "classic"])
    if pairs:
        write_csv(out / "pairs.csv", pairs)
    if controls:
        write_csv(out / "classic.csv", [results[seed, "classic"][0] for seed, _, _ in args.cases])
        write_csv(out / "vs-classic.csv", controls)
    profiles = manifest["profiles"]
    manifest["changes"] = {arm: changes(profiles[0], profiles[arm]) for arm in files if arm}
    summaries = [summarize(ref, [p for p in group if p["arm"] == arm])
                 for ref, group in [(0, pairs), ("classic", controls)]
                 for arm in files if group and arm != ref]
    write_csv(out / "summary.csv", summaries)
    for row in summaries:
        details = ""
        if row["reference"] == 0:
            diff = manifest["changes"][row["arm"]]
            details = (f"{', '.join(diff) or 'same settings'} | "
                       f"new failed checks in {row['new_failed_games']} games | ")
        if row["decided_pairs"]:
            details += ("wins {candidate_wins} vs {reference_wins} in {decided_pairs} decided pairs | "
                        .format(**row))
        if row["new_eliminations"] or row["avoided_eliminations"]:
            details += ("eliminations {new_eliminations} new, {avoided_eliminations} avoided | "
                        .format(**row))
        print(("{arm} {profile} vs {reference} | {details}score higher/tied/lower "
               "{higher}/{tied}/{lower} | median {median_delta:+g}, total {score_delta:+d} | "
               "techs {techs_delta:+d}, cities lost {cities_lost_delta:+d}").format(details=details, **row))
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
    return int(any(p["new_failures"] for p in pairs))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError, StopIteration, subprocess.CalledProcessError) as error:
        print(f"Comparison aborted ({type(error).__name__}) {error}", file=sys.stderr)
        sys.exit(2)
