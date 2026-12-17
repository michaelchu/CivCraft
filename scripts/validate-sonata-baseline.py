"""Independent validator and comparator for Sonata cross-revision baselines."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from baseline_validation import (
    require,
    validate_save_header,
    validate_scenario_checks,
    validate_sidecars,
    validate_turn_window,
)

EXPECTED_CAMPAIGN_SEEDS = [42, 7, 99]
EXPECTED_CAMPAIGN_TURNS = 60
EXPECTED_RESUME_SEED = 42
EXPECTED_RESUME_TURNS = 10
EXPECTED_SONATA_SEAT = 1

# Independent workload contract for the 36 registered sonata-* scenarios.
# Used when neither --expected-scenarios nor a built headless_sim binary is supplied.
DEFAULT_SONATA_SCENARIOS = sorted([
    "sonata-air-cover",
    "sonata-air-recon",
    "sonata-air-strike",
    "sonata-anarchy-taxmen",
    "sonata-buildup",
    "sonata-buildup-siege",
    "sonata-campaign",
    "sonata-deal",
    "sonata-defend",
    "sonata-disorder",
    "sonata-expiry",
    "sonata-explore",
    "sonata-food-floor",
    "sonata-government",
    "sonata-grudge",
    "sonata-heal",
    "sonata-hold",
    "sonata-home-guard",
    "sonata-leave-despotism",
    "sonata-outclassed",
    "sonata-peace",
    "sonata-provoked",
    "sonata-recover",
    "sonata-sea-abort",
    "sonata-sea-escort",
    "sonata-sea-invasion",
    "sonata-settle",
    "sonata-settler-war",
    "sonata-siege",
    "sonata-siege-control",
    "sonata-site-choice",
    "sonata-strike-force",
    "sonata-sue-for-peace",
    "sonata-thin-gain",
    "sonata-trade",
    "sonata-withdraw",
])


def resolve_expected_scenarios(args) -> list[str]:
    if args.expected_scenarios:
        lines = [
            line.strip()
            for line in Path(args.expected_scenarios).read_text().splitlines()
            if line.strip()
        ]
        require(bool(lines), "expected-scenarios file is empty")
        require(len(lines) == len(set(lines)), "duplicate entries in expected-scenarios file")
        return sorted(lines)
    headless = Path(args.headless_bin) if args.headless_bin else None
    if headless and headless.is_file():
        res = subprocess.run(
            [str(headless), "--list-scenarios"],
            capture_output=True,
            text=True,
            check=False,
        )
        if res.returncode == 0:
            listed = sorted(
                line.strip()
                for line in res.stdout.splitlines()
                if line.strip().startswith("sonata-")
            )
            if listed:
                return listed
    return list(DEFAULT_SONATA_SCENARIOS)


def require_authoritative_simulator(headless_bin: Path | None) -> Path:
    require(
        headless_bin is not None
        and headless_bin.is_file()
        and os.access(headless_bin, os.X_OK),
        "an executable headless_sim is required for authoritative campaign save validation "
        "(build with: cargo build --offline --release --no-default-features --features scenarios --bin headless_sim; "
        "or pass --skip-save-decode for explicit reduced validation)",
    )
    return headless_bin


def decode_save_with_headless(
    headless_bin: Path,
    save_path: Path,
    expected_final_turn: int,
    sonata_seat: int,
    expected_seed: int,
):
    headless_bin = require_authoritative_simulator(headless_bin)
    with tempfile.TemporaryDirectory() as td:
        report_path = Path(td) / "save-verify.json"
        try:
            res = subprocess.run(
                [
                    str(headless_bin),
                    "--load-campaign",
                    str(save_path),
                    "--turns",
                    "1",
                    "--report-detail",
                    "lean",
                    "--report",
                    str(report_path),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
        except OSError as exc:
            raise ValueError(f"failed to execute simulator {headless_bin}: {exc}") from exc
        require(
            res.returncode == 0 and report_path.is_file(),
            f"authoritative save decode failed for {save_path.name}: {res.stderr.strip() or res.stdout.strip()}",
        )
        doc = json.loads(report_path.read_bytes())
        require(isinstance(doc, dict) and isinstance(doc.get("run"), dict), f"malformed decode report for {save_path.name}")
        run = doc["run"]
        require(run.get("status") == "completed", f"decoded save {save_path.name} did not complete 1 turn (status={run.get('status')!r})")
        require(run.get("turns_simulated") == 1, f"decoded save {save_path.name} simulated {run.get('turns_simulated')!r} turns (expected 1)")
        config = run.get("configuration")
        require(isinstance(config, dict), f"missing decoded campaign configuration for {save_path.name}")
        actual_seed = config.get("seed")
        require(
            isinstance(actual_seed, int) and not isinstance(actual_seed, bool) and actual_seed == expected_seed,
            f"decoded save {save_path.name} seed mismatch: expected {expected_seed}, got {actual_seed!r}",
        )
        agents = run.get("scenario", {}).get("agents", {})
        require(
            isinstance(agents, dict) and agents.get(str(sonata_seat)) == "sonata",
            f"decoded save {save_path.name} missing sonata on seat {sonata_seat}: {agents}",
        )
        require(
            run.get("final_turn") == expected_final_turn + 1,
            f"decoded save {save_path.name} final_turn mismatch: expected {expected_final_turn + 1}, got {run.get('final_turn')}",
        )


def parse_status_file(path: Path) -> dict[tuple[str, str], str]:
    require(path.is_file(), f"missing status file {path.name}")
    entries = {}
    for line_no, raw in enumerate(path.read_text().splitlines(), 1):
        line = raw.strip()
        if not line:
            continue
        parts = line.split()
        require(len(parts) == 3, f"malformed status.txt line {line_no}: {line!r}")
        token, kind, name = parts
        require(token in ("PASS", "FAIL"), f"invalid status token {token!r} on line {line_no}")
        require(kind in ("scenario", "campaign", "resume"), f"invalid run kind {kind!r} on line {line_no}")
        key = (kind, name)
        require(key not in entries, f"duplicate status.txt entry for {kind} {name}")
        entries[key] = token
    return entries


def validate_directory(
    root: Path,
    expected_scenarios: list[str],
    *,
    headless_bin: Path | None = None,
    skip_save_decode: bool = False,
) -> dict:
    root = root.resolve()
    require(root.is_dir(), f"not a directory: {root}")
    if not skip_save_decode:
        require_authoritative_simulator(headless_bin)

    manifest_path = root / "manifest.json"
    require(manifest_path.is_file(), "missing manifest.json")
    manifest = json.loads(manifest_path.read_bytes())
    require(isinstance(manifest, dict), "manifest.json must be a JSON object")

    git_commit = manifest.get("git_commit")
    require(isinstance(git_commit, str) and len(git_commit) >= 7, "invalid manifest git_commit")
    require(isinstance(manifest.get("working_tree_dirty"), bool), "invalid manifest working_tree_dirty")
    require(manifest.get("profile") == "release", f"unexpected profile {manifest.get('profile')!r}")
    sonata_seat = manifest.get("sonata_seat")
    require(
        isinstance(sonata_seat, int) and sonata_seat == EXPECTED_SONATA_SEAT,
        f"unexpected sonata_seat {sonata_seat!r}",
    )

    campaign_seeds = manifest.get("campaign_seeds")
    require(
        isinstance(campaign_seeds, list)
        and all(isinstance(s, int) and not isinstance(s, bool) for s in campaign_seeds)
        and len(campaign_seeds) == len(set(campaign_seeds))
        and campaign_seeds == EXPECTED_CAMPAIGN_SEEDS,
        f"unexpected campaign_seeds {campaign_seeds!r} (expected {EXPECTED_CAMPAIGN_SEEDS})",
    )
    require(
        manifest.get("campaign_turns") == EXPECTED_CAMPAIGN_TURNS,
        f"unexpected campaign_turns {manifest.get('campaign_turns')!r}",
    )
    require(
        manifest.get("resume_seed") == EXPECTED_RESUME_SEED,
        f"unexpected resume_seed {manifest.get('resume_seed')!r}",
    )
    require(
        manifest.get("resume_turns") == EXPECTED_RESUME_TURNS,
        f"unexpected resume_turns {manifest.get('resume_turns')!r}",
    )

    scenarios = manifest.get("scenarios")
    require(
        isinstance(scenarios, list)
        and len(scenarios) > 0
        and all(isinstance(s, str) and bool(s) for s in scenarios),
        "manifest scenarios must be a non-empty list of strings",
    )
    require(len(scenarios) == len(set(scenarios)), "duplicate scenario names in manifest.json")
    require(
        sorted(scenarios) == sorted(expected_scenarios),
        f"manifest scenario inventory ({len(scenarios)}) does not match expected workload ({len(expected_scenarios)})",
    )

    status_entries = parse_status_file(root / "status.txt")
    expected_status_keys = (
        {("scenario", name) for name in expected_scenarios}
        | {("campaign", f"seed{seed}") for seed in EXPECTED_CAMPAIGN_SEEDS}
        | {("resume", f"seed{EXPECTED_RESUME_SEED}")}
    )
    require(
        set(status_entries.keys()) == expected_status_keys,
        f"status.txt keys mismatch: missing={sorted(expected_status_keys - set(status_entries))}, extra={sorted(set(status_entries) - expected_status_keys)}",
    )

    seen_sidecars = set()
    scenario_outcomes = {}
    seat_key = str(sonata_seat)

    # Validate scenarios
    for name in expected_scenarios:
        report_path = root / "scenarios" / f"{name}.json"
        require(report_path.is_file(), f"missing scenario report {report_path.name}")
        report = json.loads(report_path.read_bytes())
        require(isinstance(report, dict) and isinstance(report.get("run"), dict), f"malformed report {name}")
        run = report["run"]
        config = run.get("configuration")
        require(isinstance(config, dict), f"missing configuration in {name}")
        require(run.get("git_commit") == git_commit, f"git_commit mismatch in scenario {name}")
        require(config.get("report_detail") == "lean", f"expected lean report_detail in {name}")
        require(config.get("seed") == 42, f"unexpected seed in scenario {name}")
        require(config.get("scenario") == name, f"unexpected scenario field in {name}")
        scenario_meta = run.get("scenario")
        require(isinstance(scenario_meta, dict), f"missing run.scenario in {name}")
        require(scenario_meta.get("name") == name, f"run.scenario.name mismatch in {name}")
        agents = scenario_meta.get("agents")
        require(isinstance(agents, dict) and agents.get(seat_key) == "sonata", f"missing sonata agent in {name}")
        validate_turn_window(run, config)
        passed, total, failed = validate_scenario_checks(report, allow_failures=True)
        expected_token = "FAIL" if failed else "PASS"
        require(
            status_entries[("scenario", name)] == expected_token,
            f"status.txt says {status_entries[('scenario', name)]} for {name}, but report says {expected_token}",
        )
        validate_sidecars(report_path, report, seen_sidecars)
        scenario_outcomes[name] = {
            "passed": not failed,
            "checks_passed": passed,
            "checks_total": total,
            "failed_checks": failed,
        }

    # Validate ordinary campaigns
    seed_final_turns = {}
    for seed in EXPECTED_CAMPAIGN_SEEDS:
        prefix = f"sonata-seed{seed}"
        report_path = root / "campaigns" / f"{prefix}.json"
        require(report_path.is_file(), f"missing campaign report {report_path.name}")
        report = json.loads(report_path.read_bytes())
        require(isinstance(report, dict) and isinstance(report.get("run"), dict), f"malformed report {prefix}")
        run = report["run"]
        config = run.get("configuration")
        require(isinstance(config, dict), f"missing configuration in {prefix}")
        require(run.get("status") == "completed", f"campaign {prefix} did not complete (status={run.get('status')!r})")
        require(status_entries[("campaign", f"seed{seed}")] == "PASS", f"status.txt did not record PASS for {prefix}")
        require(run.get("git_commit") == git_commit, f"git_commit mismatch in {prefix}")
        require(config.get("report_detail") == "lean", f"expected lean report_detail in {prefix}")
        require(config.get("seed") == seed, f"unexpected seed in {prefix}")
        require(config.get("scenario") is None, f"unexpected scenario in campaign {prefix}")
        require(config.get("map_generator") == "genesis", f"unexpected map_generator in {prefix}")
        require(config.get("map_size") == "tiny", f"unexpected map_size in {prefix}")
        require(config.get("requested_turns") == EXPECTED_CAMPAIGN_TURNS, f"wrong requested_turns in {prefix}")
        scenario_meta = run.get("scenario")
        require(isinstance(scenario_meta, dict), f"missing run.scenario in {prefix}")
        agents = scenario_meta.get("agents")
        require(isinstance(agents, dict) and agents.get(seat_key) == "sonata", f"missing sonata agent in {prefix}")
        validate_turn_window(run, config)
        final_turn = run.get("final_turn")
        require(isinstance(final_turn, int) and final_turn >= 1, f"invalid final_turn in {prefix}")
        seed_final_turns[seed] = final_turn
        validate_sidecars(report_path, report, seen_sidecars)

        save_path = root / "campaigns" / f"{prefix}.save"
        validate_save_header(save_path)
        if not skip_save_decode:
            decode_save_with_headless(headless_bin, save_path, final_turn, sonata_seat, seed)

    # Validate resumed campaign
    resumed_prefix = f"sonata-seed{EXPECTED_RESUME_SEED}-resumed"
    resumed_path = root / "campaigns" / f"{resumed_prefix}.json"
    require(resumed_path.is_file(), f"missing resumed report {resumed_path.name}")
    report = json.loads(resumed_path.read_bytes())
    require(isinstance(report, dict) and isinstance(report.get("run"), dict), f"malformed report {resumed_prefix}")
    run = report["run"]
    config = run.get("configuration")
    require(isinstance(config, dict), f"missing configuration in {resumed_prefix}")
    require(run.get("status") == "completed", f"resumed campaign did not complete (status={run.get('status')!r})")
    require(status_entries[("resume", f"seed{EXPECTED_RESUME_SEED}")] == "PASS", "status.txt did not record PASS for resume")
    require(run.get("git_commit") == git_commit, f"git_commit mismatch in {resumed_prefix}")
    require(config.get("report_detail") == "lean", f"expected lean report_detail in {resumed_prefix}")
    resumed_seed = config.get("seed")
    require(
        isinstance(resumed_seed, int) and not isinstance(resumed_seed, bool) and resumed_seed == EXPECTED_RESUME_SEED,
        f"unexpected seed in {resumed_prefix}: {resumed_seed!r}",
    )
    require(config.get("requested_turns") == EXPECTED_RESUME_TURNS, f"wrong requested_turns in {resumed_prefix}")
    expected_base_save = f"sonata-seed{EXPECTED_RESUME_SEED}.save"
    load_cfg = config.get("load_campaign")
    require(
        isinstance(load_cfg, str) and Path(load_cfg).name == expected_base_save,
        f"resumed campaign did not load {expected_base_save}: {load_cfg!r}",
    )
    scenario_meta = run.get("scenario")
    require(isinstance(scenario_meta, dict), f"missing run.scenario in {resumed_prefix}")
    require(scenario_meta.get("kind") == "saved_campaign", f"expected saved_campaign kind in {resumed_prefix}")
    require(
        isinstance(scenario_meta.get("name"), str) and Path(scenario_meta["name"]).name == expected_base_save,
        f"resumed scenario.name mismatch: {scenario_meta.get('name')!r}",
    )
    agents = scenario_meta.get("agents")
    require(isinstance(agents, dict) and agents.get(seat_key) == "sonata", f"missing sonata agent in {resumed_prefix}")
    validate_turn_window(run, config)
    resumed_final_turn = run.get("final_turn")
    expected_resumed_final = seed_final_turns[EXPECTED_RESUME_SEED] + run["turns_simulated"]
    require(
        resumed_final_turn == expected_resumed_final,
        f"resumed final_turn {resumed_final_turn} != expected {expected_resumed_final}",
    )
    validate_sidecars(resumed_path, report, seen_sidecars)

    resumed_save = root / "campaigns" / f"{resumed_prefix}.save"
    validate_save_header(resumed_save)
    if not skip_save_decode:
        decode_save_with_headless(headless_bin, resumed_save, resumed_final_turn, sonata_seat, EXPECTED_RESUME_SEED)

    return {
        "manifest": manifest,
        "scenario_outcomes": scenario_outcomes,
        "campaign_runs": len(EXPECTED_CAMPAIGN_SEEDS) + 1,
    }


def normalize_report(path: Path) -> dict:
    doc = json.loads(path.read_bytes())
    run = doc.get("run", {})
    for key in ("elapsed_seconds", "git_commit", "working_tree_dirty", "report_path"):
        run.pop(key, None)
    cfg = run.get("configuration", {})
    if isinstance(cfg, dict):
        for key in ("save_campaign", "load_campaign", "report"):
            if key in cfg and isinstance(cfg[key], str):
                cfg[key] = Path(cfg[key]).name
    scenario = run.get("scenario", {})
    if isinstance(scenario, dict) and isinstance(scenario.get("name"), str) and scenario["name"].endswith(".save"):
        scenario["name"] = Path(scenario["name"]).name
    for ev in doc.get("evidence", {}).values():
        if isinstance(ev, dict) and "path" in ev:
            ev["path"] = Path(ev["path"]).name
    return doc


def earliest_jsonl_turn(path_a: Path, path_b: Path):
    lines_a = path_a.read_text().splitlines()
    lines_b = path_b.read_text().splitlines()
    for idx, (la, lb) in enumerate(zip(lines_a, lines_b)):
        if la != lb:
            turn = None
            for line in (la, lb):
                try:
                    obj = json.loads(line)
                    if isinstance(obj, dict) and "turn" in obj:
                        turn = obj["turn"]
                        break
                except Exception:
                    pass
            return idx + 1, turn
    if len(lines_a) != len(lines_b):
        return min(len(lines_a), len(lines_b)) + 1, None
    return None, None


def list_substantive_files(root: Path) -> tuple[set[Path], set[Path]]:
    substantive = set()
    bookkeeping = set()
    for p in root.rglob("*"):
        if not p.is_file():
            continue
        rel = p.relative_to(root)
        if rel.parts[0] == "logs" or rel.name in ("manifest.json", "scenarios.txt"):
            continue
        if rel.name == ".report-lock":
            bookkeeping.add(rel)
            continue
        substantive.add(rel)
    return substantive, bookkeeping


def cmd_validate(args) -> int:
    expected_scenarios = resolve_expected_scenarios(args)
    headless = Path(args.headless_bin) if args.headless_bin else None
    try:
        info = validate_directory(
            Path(args.directory),
            expected_scenarios,
            headless_bin=headless,
            skip_save_decode=args.skip_save_decode,
        )
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print(f"Evidence integrity: FAIL ({args.directory}: {error})", file=sys.stderr)
        return 1

    failed = [name for name, out in sorted(info["scenario_outcomes"].items()) if not out["passed"]]
    total = len(info["scenario_outcomes"])
    if args.skip_save_decode:
        print("WARNING: --skip-save-decode enabled; authoritative campaign save decoding was skipped (reduced validation only).")
        print(f"Evidence integrity: PASS (reduced: save decode skipped) ({args.directory})")
    else:
        print(f"Evidence integrity: PASS ({args.directory})")
    print(f"Revision: {info['manifest']['git_commit'][:8]}")
    print(f"Registered scenarios: {total}")
    print(f"Campaign runs: {info['campaign_runs']}")
    print(f"Scenario correctness: {total - len(failed)}/{total} passed")
    if failed:
        print(f"Failed scenarios ({len(failed)}): {', '.join(failed)}")
        if args.strict:
            return 2
    return 0


def cmd_compare(args) -> int:
    expected_scenarios = resolve_expected_scenarios(args)
    headless = Path(args.headless_bin) if args.headless_bin else None
    base_dir = Path(args.baseline).resolve()
    new_dir = Path(args.candidate).resolve()

    try:
        base_info = validate_directory(
            base_dir,
            expected_scenarios,
            headless_bin=headless,
            skip_save_decode=args.skip_save_decode,
        )
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print("Evidence integrity: FAIL")
        print(f"Reference validation error ({base_dir}): {error}", file=sys.stderr)
        return 1

    try:
        new_info = validate_directory(
            new_dir,
            expected_scenarios,
            headless_bin=headless,
            skip_save_decode=args.skip_save_decode,
        )
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as error:
        print("Evidence integrity: FAIL")
        print(f"Candidate validation error ({new_dir}): {error}", file=sys.stderr)
        return 1

    expected_failures_allowlist = None
    if args.expected_failures:
        expected_failures_allowlist = {
            line.strip()
            for line in Path(args.expected_failures).read_text().splitlines()
            if line.strip() and not line.strip().startswith("#")
        }

    base_files, base_locks = list_substantive_files(base_dir)
    new_files, new_locks = list_substantive_files(new_dir)
    mismatches = []

    for missing in sorted(base_files - new_files):
        mismatches.append(f"missing in candidate: {missing}")
    for extra in sorted(new_files - base_files):
        mismatches.append(f"extra in candidate: {extra}")

    checked_reports = 0
    checked_evidence = 0
    for rel in sorted(base_files & new_files):
        pa = base_dir / rel
        pb = new_dir / rel
        if rel.name == "status.txt":
            if pa.read_text() != pb.read_text():
                mismatches.append("status.txt differs")
            continue
        if rel.suffix == ".json" and len(rel.parts) == 2 and rel.parts[0] in ("scenarios", "campaigns"):
            if normalize_report(pa) != normalize_report(pb):
                mismatches.append(f"report differs: {rel}")
            checked_reports += 1
        else:
            if pa.read_bytes() != pb.read_bytes():
                if rel.suffix == ".jsonl":
                    line_no, turn = earliest_jsonl_turn(pa, pb)
                    mismatches.append(f"sidecar differs: {rel} (line {line_no}, turn={turn})")
                else:
                    mismatches.append(f"binary differs: {rel}")
            checked_evidence += 1

    # Compare scenario outcomes explicitly
    preexisting_failures = []
    new_failures = []
    changed_outcomes = []
    passed_scenarios = 0
    for name in expected_scenarios:
        bo = base_info["scenario_outcomes"][name]
        no = new_info["scenario_outcomes"][name]
        if bo["passed"] and no["passed"]:
            passed_scenarios += 1
        elif bo["passed"] and not no["passed"]:
            new_failures.append((name, no["failed_checks"]))
        elif not bo["passed"] and no["passed"]:
            changed_outcomes.append((name, bo["failed_checks"], no["failed_checks"]))
        else:
            if bo["failed_checks"] == no["failed_checks"]:
                preexisting_failures.append((name, no["failed_checks"]))
            else:
                changed_outcomes.append((name, bo["failed_checks"], no["failed_checks"]))

    equivalent = not mismatches and not new_failures and not changed_outcomes
    unacknowledged = []
    if expected_failures_allowlist is not None:
        for name, _ in preexisting_failures:
            if name not in expected_failures_allowlist:
                unacknowledged.append(name)

    total_scenarios = len(expected_scenarios)
    if args.skip_save_decode:
        print("WARNING: --skip-save-decode enabled; authoritative campaign save decoding was skipped (reduced validation only).")
        print("Evidence integrity: PASS (reduced: save decode skipped)")
    else:
        print("Evidence integrity: PASS")
    print(f"Reference revision: {base_info['manifest']['git_commit'][:8]}")
    print(f"Candidate revision: {new_info['manifest']['git_commit'][:8]}")
    print(f"Registered scenarios: {total_scenarios}")
    print(f"Campaign runs: {new_info['campaign_runs']}")
    print(f"Substantive files compared: {checked_reports} reports, {checked_evidence} sidecars/saves (bookkeeping locks: {len(base_locks)}/{len(new_locks)})")
    print(f"Behavioral equivalence: {'PASS' if equivalent else 'FAIL'}")
    print(f"Scenario correctness: {passed_scenarios}/{total_scenarios} passed")
    print(f"Pre-existing scenario failures: {len(preexisting_failures)}")
    print(f"New scenario failures: {len(new_failures)}")
    print(f"Changed scenario outcomes: {len(changed_outcomes)}")
    print(f"Deterministic evidence mismatches: {len(mismatches)}")

    if mismatches:
        print("\nDeterministic mismatches:")
        for item in mismatches:
            print(f"  FAIL  {item}")

    if new_failures:
        print("\nNew scenario failures:")
        for name, checks in new_failures:
            names = ", ".join(c[0] for c in checks)
            print(f"  FAIL  {name}: {names}")

    if changed_outcomes:
        print("\nChanged scenario outcomes:")
        for name, bchecks, nchecks in changed_outcomes:
            print(f"  FAIL  {name}: baseline={[c[0] for c in bchecks]} candidate={[c[0] for c in nchecks]}")

    if preexisting_failures:
        print("\nWARNING: Identical pre-existing baseline scenario failures:")
        for name, checks in preexisting_failures:
            detail_str = "; ".join(f"{cname} ({detail})" if detail else cname for cname, detail in checks)
            print(f"  WARN  {name}: {detail_str}")

    if not equivalent:
        print("\nOverall: FAIL (behavioral divergence)")
        return 1
    if unacknowledged:
        print(f"\nOverall: FAIL (unacknowledged scenario failures: {', '.join(unacknowledged)})")
        return 1
    if preexisting_failures:
        if args.strict:
            print("\nOverall: FAIL (strict validation rejected failed scenarios)")
            return 2
        if expected_failures_allowlist is not None:
            print("\nOverall: Equivalent with acknowledged baseline failures")
        else:
            print("\nOverall: Equivalent with pre-existing scenario failures")
        return 0
    print("\nOverall: Equivalent and all scenarios passed")
    return 0


def main():
    parser = argparse.ArgumentParser(description="Validate and compare Sonata baseline evidence.")
    sub = parser.add_subparsers(dest="command", required=True)

    for name in ("validate", "compare"):
        p = sub.add_parser(name)
        p.add_argument("--strict", action="store_true", help="Exit 2 if any scenario fails even when equivalent.")
        p.add_argument("--expected-scenarios", help="Path to file listing required scenario names.")
        p.add_argument("--headless-bin", help="Path to headless_sim for listing scenarios and decoding saves.")
        p.add_argument("--skip-save-decode", action="store_true", help="Skip authoritative headless_sim save decode (synthetic tests only).")
        if name == "validate":
            p.add_argument("directory")
        else:
            p.add_argument("--expected-failures", help="Optional allowlist of acknowledged failing scenario names.")
            p.add_argument("baseline")
            p.add_argument("candidate")

    args = parser.parse_args()
    if args.command == "validate":
        sys.exit(cmd_validate(args))
    sys.exit(cmd_compare(args))


if __name__ == "__main__":
    main()
