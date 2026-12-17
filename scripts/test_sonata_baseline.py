"""Automated positive and negative regression tests for scripts/sonata-baseline.sh.

Run with:
    python3 scripts/test_sonata_baseline.py

Uses synthetic fixtures in temporary directories without building the game.
"""

import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("sonata-baseline.sh").resolve()
VALIDATOR = Path(__file__).with_name("validate-sonata-baseline.py").resolve()
PNG_HEADER = b"\x89PNG\r\n\x1a\n" + b"\x00" * 16
VALID_SAVE = b"CIVCRAFT\x00\x4A" + b"\x01" * 128


def write_fake_simulator(
    path: Path,
    *,
    mode: str = "ok",
    executable: bool = True,
    seed_overrides: dict | None = None,
    final_turn_overrides: dict | None = None,
    agent_overrides: dict | None = None,
) -> Path:
    """Create a lightweight fake headless_sim for save-decode unit tests."""
    if mode == "bad_shebang":
        path.write_text("#!/nonexistent/interpreter\n")
        path.chmod(0o755)
        return path
    script = f"""#!{sys.executable}
import json, pathlib, sys
args = sys.argv[1:]
if "--list-scenarios" in args:
    print("\\n".join({SYNTH_SCENARIOS!r}))
    sys.exit(0)
save = pathlib.Path(args[args.index("--load-campaign") + 1])
report = pathlib.Path(args[args.index("--report") + 1])
mode = {mode!r}
seed_overrides = {seed_overrides or {}!r}
final_turn_overrides = {final_turn_overrides or {}!r}
agent_overrides = {agent_overrides or {}!r}

if mode == "nonzero":
    sys.stderr.write("decode failed\\n")
    sys.exit(1)
if mode == "no_report":
    sys.exit(0)
if mode == "malformed_json":
    report.write_text("{{not-json")
    sys.exit(0)

raw = save.read_bytes()
if b"TRUNCATED" in raw or len(raw) < 130:
    sys.stderr.write("truncated save payload\\n")
    sys.exit(1)

# Infer seed and final_turn from the synthetic save trailer (e.g. "seed42" / "seed42-resumed").
trailer = raw[138:].decode("utf-8", errors="ignore")
if trailer == "seed42-resumed":
    seed, base_turn = 42, 71
elif trailer.startswith("seed"):
    seed = int(trailer[4:])
    base_turn = 61
else:
    seed, base_turn = 42, 61

name = save.name
seed = seed_overrides.get(name, seed)
final_turn = final_turn_overrides.get(name, base_turn + 1)
agent = agent_overrides.get(name, "sonata")
status = "running" if mode == "nonterminal" else "completed"

cfg = {{}} if seed == "__MISSING__" else {{"seed": seed}}
doc = {{
    "run": {{
        "status": status,
        "turns_simulated": 1,
        "final_turn": final_turn,
        "configuration": cfg,
        "scenario": {{"agents": {{"1": agent}}}},
    }}
}}
report.write_text(json.dumps(doc))
"""
    path.write_text(script)
    path.chmod(0o755 if executable else 0o644)
    return path

# Representative synthetic scenario inventory (small enough for fast unit tests;
# passed via --expected-scenarios so the independent workload contract is exercised).
SYNTH_SCENARIOS = [
    "sonata-campaign",
    "sonata-economy",
    "sonata-naval",
    "sonata-outclassed",
]


def write_sidecars(parent: Path, prefix: str, *, include_minimap: bool = False) -> dict:
    run_dir = parent / f"{prefix}.json.run-1"
    run_dir.mkdir(parents=True, exist_ok=True)
    (run_dir / ".report-lock").write_bytes(b"")
    evidence = {}
    for key, filename, payload in (
        ("snapshots", "snapshots.jsonl", b'{"turn":1}\n'),
        ("events", "events.jsonl", b'{"turn":1,"kind":"tick"}\n'),
        ("changes", "changes.jsonl", b'{"turn":1,"changes":[]}\n'),
        ("shared_values", "shared.jsonl", b""),
    ):
        file = run_dir / filename
        file.write_bytes(payload)
        records = 0 if not payload else len(payload.splitlines())
        entry = {
            "format": "jsonl",
            "path": f"{run_dir.name}/{filename}",
            "records": records,
        }
        if key in ("events", "shared_values"):
            entry["bytes"] = len(payload)
        evidence[key] = entry
    if include_minimap:
        mm = run_dir / "minimap.png"
        mm.write_bytes(PNG_HEADER)
        evidence["minimap"] = {"format": "png", "path": f"{run_dir.name}/minimap.png"}
    else:
        evidence["minimap"] = None
    return evidence


def build_sonata_fixture(
    root: Path,
    *,
    git_commit: str = "536ce2af1fb536845aabf2c13bc97df8f71610d6",
    elapsed: float = 0.25,
    scenarios: list[str] | None = None,
    failed_scenarios: dict[str, list[str]] | None = None,
    game_over_seed: int | None = None,
    include_minimap: bool = False,
) -> Path:
    scenarios = list(SYNTH_SCENARIOS if scenarios is None else scenarios)
    failed_scenarios = dict(failed_scenarios or {})
    (root / "scenarios").mkdir(parents=True, exist_ok=True)
    (root / "campaigns").mkdir(parents=True, exist_ok=True)
    (root / "logs").mkdir(parents=True, exist_ok=True)

    status_lines = []
    for name in scenarios:
        failed_checks = failed_scenarios.get(name, [])
        checks = [{"name": f"{name}_ok", "passed": True, "detail": "ok"}]
        for chk in failed_checks:
            checks.append({"name": chk, "passed": False, "detail": f"{chk} failed"})
        passed_count = sum(1 for c in checks if c["passed"])
        is_failed = bool(failed_checks)
        evidence = write_sidecars(root / "scenarios", name, include_minimap=include_minimap)
        report = {
            "run": {
                "status": "failed" if is_failed else "completed",
                "stop_reason": "scenario_check" if is_failed else "turn_limit",
                "turns_simulated": 10,
                "final_turn": 11,
                "elapsed_seconds": elapsed,
                "git_commit": git_commit,
                "working_tree_dirty": False,
                "game_over": None,
                "configuration": {
                    "seed": 42,
                    "scenario": name,
                    "report_detail": "lean",
                    "map_generator": None,
                    "map_size": "36x48",
                    "requested_turns": 10,
                    "save_campaign": None,
                    "load_campaign": None,
                },
                "scenario": {
                    "kind": "named",
                    "name": name,
                    "agents": {"1": "sonata"},
                    "checks": checks,
                },
            },
            "summary": {
                "scenario_checks_passed": passed_count,
                "scenario_checks_total": len(checks),
            },
            "evidence": evidence,
        }
        (root / "scenarios" / f"{name}.json").write_text(json.dumps(report, indent=2))
        status_lines.append(f"{'FAIL' if is_failed else 'PASS'} scenario {name}")

    seed_final_turns = {}
    for seed in (42, 7, 99):
        prefix = f"sonata-seed{seed}"
        save_path = root / "campaigns" / f"{prefix}.save"
        save_path.write_bytes(VALID_SAVE + f"seed{seed}".encode())
        evidence = write_sidecars(root / "campaigns", prefix, include_minimap=include_minimap)
        early = seed == game_over_seed
        turns_sim = 25 if early else 60
        final_turn = 1 + turns_sim
        seed_final_turns[seed] = final_turn
        report = {
            "run": {
                "status": "completed",
                "stop_reason": "game_over" if early else "turn_limit",
                "turns_simulated": turns_sim,
                "final_turn": final_turn,
                "elapsed_seconds": elapsed,
                "git_commit": git_commit,
                "working_tree_dirty": False,
                "game_over": {"winner": 1, "victory": "conquest"} if early else None,
                "configuration": {
                    "seed": seed,
                    "scenario": None,
                    "report_detail": "lean",
                    "map_generator": "genesis",
                    "map_size": "tiny",
                    "requested_turns": 60,
                    "save_campaign": str(save_path),
                    "load_campaign": None,
                },
                "scenario": {
                    "kind": "generated",
                    "name": "default",
                    "agents": {"1": "sonata"},
                    "checks": [],
                },
            },
            "summary": {
                "scenario_checks_passed": 0,
                "scenario_checks_total": 0,
            },
            "evidence": evidence,
        }
        (root / "campaigns" / f"{prefix}.json").write_text(json.dumps(report, indent=2))
        status_lines.append(f"PASS campaign seed{seed}")

    # Resumed seed-42 campaign
    resumed_prefix = "sonata-seed42-resumed"
    resumed_save = root / "campaigns" / f"{resumed_prefix}.save"
    resumed_save.write_bytes(VALID_SAVE + b"seed42-resumed")
    base_save = root / "campaigns" / "sonata-seed42.save"
    evidence = write_sidecars(root / "campaigns", resumed_prefix, include_minimap=include_minimap)
    resumed_report = {
        "run": {
            "status": "completed",
            "stop_reason": "turn_limit",
            "turns_simulated": 10,
            "final_turn": seed_final_turns[42] + 10,
            "elapsed_seconds": elapsed,
            "git_commit": git_commit,
            "working_tree_dirty": False,
            "game_over": None,
            "configuration": {
                "seed": 42,
                "scenario": None,
                "report_detail": "lean",
                "map_generator": None,
                "map_size": "tiny",
                "requested_turns": 10,
                "save_campaign": str(resumed_save),
                "load_campaign": str(base_save),
            },
            "scenario": {
                "kind": "saved_campaign",
                "name": str(base_save),
                "agents": {"1": "sonata"},
                "checks": [],
            },
        },
        "summary": {
            "scenario_checks_passed": 0,
            "scenario_checks_total": 0,
        },
        "evidence": evidence,
    }
    (root / "campaigns" / f"{resumed_prefix}.json").write_text(json.dumps(resumed_report, indent=2))
    status_lines.append("PASS resume seed42")

    (root / "scenarios.txt").write_text("\n".join(scenarios) + "\n")
    (root / "status.txt").write_text("\n".join(status_lines) + "\n")
    manifest = {
        "harness_version": 2,
        "git_commit": git_commit,
        "working_tree_dirty": False,
        "profile": "release",
        "sonata_seat": 1,
        "campaign_seeds": [42, 7, 99],
        "campaign_turns": 60,
        "resume_seed": 42,
        "resume_turns": 10,
        "scenarios": scenarios,
    }
    (root / "manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
    return root


class SonataBaselineTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.tmp = Path(self.temp.name)
        self.expected_scenarios_file = self.tmp / "expected-scenarios.txt"
        self.expected_scenarios_file.write_text("\n".join(SYNTH_SCENARIOS) + "\n")
        self.base = build_sonata_fixture(self.tmp / "base", git_commit="1111111111111111111111111111111111111111", elapsed=0.10)
        self.new = build_sonata_fixture(self.tmp / "new", git_commit="2222222222222222222222222222222222222222", elapsed=0.95)

    def run_compare(self, *extra_args, base=None, new=None, expected_scenarios=True):
        cmd = ["sh", str(SCRIPT), "compare", "--skip-save-decode"]
        if expected_scenarios:
            cmd.extend(["--expected-scenarios", str(self.expected_scenarios_file)])
        cmd.extend(extra_args)
        cmd.extend([str(base or self.base), str(new or self.new)])
        return subprocess.run(cmd, capture_output=True, text=True)

    def apply_side_modes(self, mutator):
        """Run a corruption mutator on reference-only, candidate-only, and both identically."""
        for mode in ("base", "new", "both"):
            with self.subTest(mode=mode):
                work = self.tmp / f"work-{mode}-{id(mutator)}"
                if work.exists():
                    shutil.rmtree(work)
                b = work / "base"
                n = work / "new"
                shutil.copytree(self.base, b)
                shutil.copytree(self.new, n)
                targets = [b] if mode == "base" else [n] if mode == "new" else [b, n]
                for target in targets:
                    mutator(target)
                result = self.run_compare(base=b, new=n)
                self.assertNotEqual(
                    result.returncode,
                    0,
                    f"expected failure for mode={mode}, got rc=0:\n{result.stdout}\n{result.stderr}",
                )

    # --- Confirmed review reproductions (Section 2) ---

    def test_reproduction_a_identically_incomplete_reports_and_placeholder_saves_fail(self):
        """Reproduction A: running status, missing streams, placeholder saves on both sides."""
        for root in (self.base, self.new):
            p = root / "campaigns" / "sonata-seed42.json"
            doc = json.loads(p.read_text())
            doc["run"]["status"] = "running"
            doc["evidence"] = {}
            p.write_text(json.dumps(doc))
            (root / "campaigns" / "sonata-seed42.save").write_bytes(b"placeholder")
        result = self.run_compare()
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_reproduction_b_identically_truncated_snapshots_fail(self):
        """Reproduction B: seed-42 snapshots.jsonl truncated to empty on both sides."""
        for root in (self.base, self.new):
            (root / "campaigns" / "sonata-seed42.json.run-1" / "snapshots.jsonl").write_bytes(b"")
        result = self.run_compare()
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)

    # --- Positive tests ---

    def test_valid_identical_evidence_with_different_revisions_and_timings_passes(self):
        result = self.run_compare()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("WARNING: --skip-save-decode enabled", result.stdout)
        self.assertIn("Evidence integrity: PASS (reduced: save decode skipped)", result.stdout)
        self.assertIn("Behavioral equivalence: PASS", result.stdout)

    def test_authoritative_save_decoding_is_required_by_default(self):
        # 1. Working fake simulator succeeds for both validate and compare without --skip-save-decode.
        good_sim = write_fake_simulator(self.tmp / "good_sim.py")
        val_ok = subprocess.run(
            [sys.executable, "-I", str(VALIDATOR), "validate", "--expected-scenarios", str(self.expected_scenarios_file), "--headless-bin", str(good_sim), str(self.base)],
            capture_output=True, text=True,
        )
        self.assertEqual(val_ok.returncode, 0, val_ok.stdout + val_ok.stderr)
        self.assertIn("Evidence integrity: PASS (", val_ok.stdout)
        self.assertNotIn("reduced", val_ok.stdout)

        cmp_ok = subprocess.run(
            [sys.executable, "-I", str(VALIDATOR), "compare", "--expected-scenarios", str(self.expected_scenarios_file), "--headless-bin", str(good_sim), str(self.base), str(self.new)],
            capture_output=True, text=True,
        )
        self.assertEqual(cmp_ok.returncode, 0, cmp_ok.stdout + cmp_ok.stderr)
        self.assertIn("Evidence integrity: PASS\n", cmp_ok.stdout)

        # 2. Invalid simulator configurations must fail for both validate and compare.
        non_exec = write_fake_simulator(self.tmp / "non_exec.py", executable=False)
        bad_shebang = write_fake_simulator(self.tmp / "bad_shebang.py", mode="bad_shebang")
        nonzero = write_fake_simulator(self.tmp / "nonzero.py", mode="nonzero")
        no_report = write_fake_simulator(self.tmp / "no_report.py", mode="no_report")
        malformed = write_fake_simulator(self.tmp / "malformed.py", mode="malformed_json")
        nonterminal = write_fake_simulator(self.tmp / "nonterminal.py", mode="nonterminal")
        dir_path = self.tmp / "sim_dir"
        dir_path.mkdir()

        bad_cases = [
            ("missing_flag", []),
            ("nonexistent", ["--headless-bin", str(self.tmp / "does-not-exist")]),
            ("directory", ["--headless-bin", str(dir_path)]),
            ("non_executable", ["--headless-bin", str(non_exec)]),
            ("bad_shebang", ["--headless-bin", str(bad_shebang)]),
            ("nonzero_exit", ["--headless-bin", str(nonzero)]),
            ("no_report", ["--headless-bin", str(no_report)]),
            ("malformed_json", ["--headless-bin", str(malformed)]),
            ("nonterminal_report", ["--headless-bin", str(nonterminal)]),
        ]
        for label, sim_args in bad_cases:
            for subcmd, dirs in [("validate", [str(self.base)]), ("compare", [str(self.base), str(self.new)])]:
                with self.subTest(case=label, subcmd=subcmd):
                    res = subprocess.run(
                        [sys.executable, "-I", str(VALIDATOR), subcmd, "--expected-scenarios", str(self.expected_scenarios_file), *sim_args, *dirs],
                        capture_output=True, text=True,
                    )
                    self.assertNotEqual(res.returncode, 0, f"{label}/{subcmd} unexpectedly passed:\n{res.stdout}\n{res.stderr}")

        # 3. Identically truncated saves with valid headers fail with both missing and available simulator.
        for root in (self.base, self.new):
            (root / "campaigns" / "sonata-seed7.save").write_bytes(b"CIVCRAFT\x00\x4A" + b"TRUNCATED" + b"\x00" * 100)
        for label, sim_args in [
            ("missing_sim", ["--headless-bin", str(self.tmp / "missing")]),
            ("available_sim", ["--headless-bin", str(good_sim)]),
        ]:
            with self.subTest(truncated=label):
                res = subprocess.run(
                    [sys.executable, "-I", str(VALIDATOR), "compare", "--expected-scenarios", str(self.expected_scenarios_file), *sim_args, str(self.base), str(self.new)],
                    capture_output=True, text=True,
                )
                self.assertNotEqual(res.returncode, 0, res.stdout + res.stderr)

    def test_legitimate_early_game_over_and_minimap_pass(self):
        b = build_sonata_fixture(self.tmp / "go-base", game_over_seed=7, include_minimap=True)
        n = build_sonata_fixture(self.tmp / "go-new", game_over_seed=7, include_minimap=True)
        result = self.run_compare(base=b, new=n)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_identical_acknowledged_scenario_failures_warn_in_default_and_fail_in_strict(self):
        fails = {"sonata-outclassed": ["sonata_outclassed_researches_defence"]}
        b = build_sonata_fixture(self.tmp / "fail-base", failed_scenarios=fails)
        n = build_sonata_fixture(self.tmp / "fail-new", failed_scenarios=fails)

        normal = self.run_compare(base=b, new=n)
        self.assertEqual(normal.returncode, 0, normal.stdout + normal.stderr)
        self.assertIn("Behavioral equivalence: PASS", normal.stdout)
        self.assertIn("Pre-existing scenario failures: 1", normal.stdout)
        self.assertIn("sonata_outclassed_researches_defence", normal.stdout)
        self.assertIn("Equivalent with pre-existing scenario failures", normal.stdout)

        strict = self.run_compare("--strict", base=b, new=n)
        self.assertEqual(strict.returncode, 2, strict.stdout + strict.stderr)
        self.assertIn("strict validation rejected failed scenarios", strict.stdout)

        allow_ok = self.tmp / "allow-ok.txt"
        allow_ok.write_text("sonata-outclassed\n")
        res_allow = self.run_compare("--expected-failures", str(allow_ok), base=b, new=n)
        self.assertEqual(res_allow.returncode, 0, res_allow.stdout + res_allow.stderr)
        self.assertIn("Equivalent with acknowledged baseline failures", res_allow.stdout)

        allow_empty = self.tmp / "allow-empty.txt"
        allow_empty.write_text("# none\n")
        res_unack = self.run_compare("--expected-failures", str(allow_empty), base=b, new=n)
        self.assertEqual(res_unack.returncode, 1, res_unack.stdout + res_unack.stderr)
        self.assertIn("unacknowledged scenario failures", res_unack.stdout)

    # --- Negative tests: manifest & workload ---

    def test_missing_or_malformed_manifest_fails(self):
        self.apply_side_modes(lambda r: (r / "manifest.json").unlink())
        self.apply_side_modes(lambda r: (r / "manifest.json").write_text("{not-json"))

    def test_reduced_manifest_on_both_sides_fails(self):
        def reduce_manifest(r: Path):
            m = json.loads((r / "manifest.json").read_text())
            m["scenarios"] = ["sonata-campaign"]
            (r / "manifest.json").write_text(json.dumps(m))
        self.apply_side_modes(reduce_manifest)

    def test_duplicate_scenarios_or_seeds_fail(self):
        def dup_scenario(r: Path):
            m = json.loads((r / "manifest.json").read_text())
            m["scenarios"].append("sonata-campaign")
            (r / "manifest.json").write_text(json.dumps(m))
        def dup_seed(r: Path):
            m = json.loads((r / "manifest.json").read_text())
            m["campaign_seeds"] = [42, 42, 99]
            (r / "manifest.json").write_text(json.dumps(m))
        self.apply_side_modes(dup_scenario)
        self.apply_side_modes(dup_seed)

    def test_wrong_agent_or_revision_mismatch_fails(self):
        def wrong_agent(r: Path):
            p = r / "campaigns" / "sonata-seed42.json"
            doc = json.loads(p.read_text())
            doc["run"]["scenario"]["agents"] = {"1": "scripted"}
            p.write_text(json.dumps(doc))
        def wrong_commit(r: Path):
            p = r / "campaigns" / "sonata-seed42.json"
            doc = json.loads(p.read_text())
            doc["run"]["git_commit"] = "deadbeef" * 5
            p.write_text(json.dumps(doc))
        self.apply_side_modes(wrong_agent)
        self.apply_side_modes(wrong_commit)

    # --- Negative tests: reports & status ---

    def test_incomplete_turn_window_and_invalid_status_fail(self):
        def short_turns(r: Path):
            p = r / "campaigns" / "sonata-seed7.json"
            doc = json.loads(p.read_text())
            doc["run"]["turns_simulated"] = 50
            p.write_text(json.dumps(doc))
        def bad_game_over(r: Path):
            p = r / "campaigns" / "sonata-seed7.json"
            doc = json.loads(p.read_text())
            doc["run"]["stop_reason"] = "game_over"
            doc["run"]["game_over"] = None
            p.write_text(json.dumps(doc))
        def status_disagrees(r: Path):
            txt = (r / "status.txt").read_text().replace("PASS scenario sonata-campaign", "FAIL scenario sonata-campaign")
            (r / "status.txt").write_text(txt)
        def process_crash_as_scenario_fail(r: Path):
            p = r / "scenarios" / "sonata-outclassed.json"
            doc = json.loads(p.read_text())
            doc["run"]["status"] = "failed"
            doc["run"]["stop_reason"] = "error"
            p.write_text(json.dumps(doc))
            txt = (r / "status.txt").read_text().replace("PASS scenario sonata-outclassed", "FAIL scenario sonata-outclassed")
            (r / "status.txt").write_text(txt)
        self.apply_side_modes(short_turns)
        self.apply_side_modes(bad_game_over)
        self.apply_side_modes(status_disagrees)
        self.apply_side_modes(process_crash_as_scenario_fail)

    def test_missing_or_mismatched_scenario_checks_fail(self):
        def empty_checks(r: Path):
            p = r / "scenarios" / "sonata-campaign.json"
            doc = json.loads(p.read_text())
            doc["run"]["scenario"]["checks"] = []
            doc["summary"]["scenario_checks_passed"] = 0
            doc["summary"]["scenario_checks_total"] = 0
            p.write_text(json.dumps(doc))
        def bad_summary_count(r: Path):
            p = r / "scenarios" / "sonata-campaign.json"
            doc = json.loads(p.read_text())
            doc["summary"]["scenario_checks_passed"] = 0
            p.write_text(json.dumps(doc))
        self.apply_side_modes(empty_checks)
        self.apply_side_modes(bad_summary_count)

    # --- Negative tests: sidecars ---

    def test_sidecar_corruption_traversal_and_reuse_fail(self):
        def bad_jsonl(r: Path):
            (r / "campaigns" / "sonata-seed42.json.run-1" / "events.jsonl").write_bytes(b"not-json\n")
        def wrong_record_count(r: Path):
            p = r / "campaigns" / "sonata-seed42.json"
            doc = json.loads(p.read_text())
            doc["evidence"]["events"]["records"] = 99
            p.write_text(json.dumps(doc))
        def wrong_byte_count(r: Path):
            p = r / "campaigns" / "sonata-seed42.json"
            doc = json.loads(p.read_text())
            doc["evidence"]["events"]["bytes"] = 9999
            p.write_text(json.dumps(doc))
        def traversal(r: Path):
            p = r / "campaigns" / "sonata-seed42.json"
            doc = json.loads(p.read_text())
            doc["evidence"]["events"]["path"] = "../manifest.json"
            p.write_text(json.dumps(doc))
        def reuse(r: Path):
            p = r / "campaigns" / "sonata-seed7.json"
            doc = json.loads(p.read_text())
            doc["evidence"]["events"]["path"] = "sonata-seed42.json.run-1/events.jsonl"
            p.write_text(json.dumps(doc))
        def bad_minimap(r: Path):
            p = r / "campaigns" / "sonata-seed42.json"
            doc = json.loads(p.read_text())
            mm = r / "campaigns" / "sonata-seed42.json.run-1" / "minimap.png"
            mm.write_bytes(b"NOTPNG")
            doc["evidence"]["minimap"] = {"format": "png", "path": "sonata-seed42.json.run-1/minimap.png"}
            p.write_text(json.dumps(doc))
        self.apply_side_modes(bad_jsonl)
        self.apply_side_modes(wrong_record_count)
        self.apply_side_modes(wrong_byte_count)
        self.apply_side_modes(traversal)
        self.apply_side_modes(reuse)
        self.apply_side_modes(bad_minimap)

    # --- Negative tests: saves ---

    def test_missing_empty_placeholder_and_corrupt_saves_fail(self):
        self.apply_side_modes(lambda r: (r / "campaigns" / "sonata-seed42.save").unlink())
        self.apply_side_modes(lambda r: (r / "campaigns" / "sonata-seed42.save").write_bytes(b""))
        self.apply_side_modes(lambda r: (r / "campaigns" / "sonata-seed42.save").write_bytes(b"arbitrary-bytes" * 20))
        self.apply_side_modes(lambda r: (r / "campaigns" / "sonata-seed42.save").write_bytes(b"CIVCRAFT\x00\x01" + b"\x00" * 100))
        self.apply_side_modes(lambda r: (r / "campaigns" / "sonata-seed42-resumed.save").unlink())

    def test_mismatched_save_bytes_and_changed_scenario_outcomes_fail(self):
        # Mismatched deterministic save bytes
        (self.new / "campaigns" / "sonata-seed99.save").write_bytes(VALID_SAVE + b"seed99-changed")
        res = self.run_compare()
        self.assertNotEqual(res.returncode, 0, res.stdout + res.stderr)

        # New scenario failure in candidate
        b = build_sonata_fixture(self.tmp / "newfail-base")
        n = build_sonata_fixture(self.tmp / "newfail-new", failed_scenarios={"sonata-economy": ["economy_check"]})
        res2 = self.run_compare(base=b, new=n)
        self.assertNotEqual(res2.returncode, 0, res2.stdout + res2.stderr)

        # Changed failed check between baseline and candidate
        b2 = build_sonata_fixture(self.tmp / "chgfail-base", failed_scenarios={"sonata-outclassed": ["check_a"]})
        n2 = build_sonata_fixture(self.tmp / "chgfail-new", failed_scenarios={"sonata-outclassed": ["check_b"]})
        res3 = self.run_compare(base=b2, new=n2)
        self.assertNotEqual(res3.returncode, 0, res3.stdout + res3.stderr)

    def test_decoded_save_seed_substitution_and_identity_checks(self):
        good_sim = write_fake_simulator(self.tmp / "seed_sim.py")

        def run_with_sim(sim: Path, b: Path, n: Path):
            return subprocess.run(
                [sys.executable, "-I", str(VALIDATOR), "compare", "--expected-scenarios", str(self.expected_scenarios_file), "--headless-bin", str(sim), str(b), str(n)],
                capture_output=True, text=True,
            )

        # Baseline sanity: valid seeds, seats, and final turns pass.
        ok = run_with_sim(good_sim, self.base, self.new)
        self.assertEqual(ok.returncode, 0, ok.stdout + ok.stderr)

        # 1. Seed-99 save substituted for seed-7 (base-only, new-only, and both identically).
        for mode in ("base", "new", "both"):
            with self.subTest(sub_seed99_for_7=mode):
                work = self.tmp / f"sub7-{mode}"
                b, n = work / "b", work / "n"
                shutil.copytree(self.base, b)
                shutil.copytree(self.new, n)
                for target in ([b] if mode == "base" else [n] if mode == "new" else [b, n]):
                    shutil.copyfile(target / "campaigns" / "sonata-seed99.save", target / "campaigns" / "sonata-seed7.save")
                res = run_with_sim(good_sim, b, n)
                self.assertNotEqual(res.returncode, 0, res.stdout + res.stderr)
                self.assertIn("seed mismatch", res.stderr)

        # 2. Seed-7 save substituted for seed-42 on both sides.
        work42 = self.tmp / "sub42"
        b42, n42 = work42 / "b", work42 / "n"
        shutil.copytree(self.base, b42)
        shutil.copytree(self.new, n42)
        for target in (b42, n42):
            shutil.copyfile(target / "campaigns" / "sonata-seed7.save", target / "campaigns" / "sonata-seed42.save")
        res42 = run_with_sim(good_sim, b42, n42)
        self.assertNotEqual(res42.returncode, 0, res42.stdout + res42.stderr)

        # 3. Wrong-seed resumed save & wrong resumed report seed.
        bad_resumed_sim = write_fake_simulator(self.tmp / "bad_resumed_seed.py", seed_overrides={"sonata-seed42-resumed.save": 99})
        res_rs = run_with_sim(bad_resumed_sim, self.base, self.new)
        self.assertNotEqual(res_rs.returncode, 0, res_rs.stdout + res_rs.stderr)

        work_rr = self.tmp / "bad_resumed_report"
        brr, nrr = work_rr / "b", work_rr / "n"
        shutil.copytree(self.base, brr)
        shutil.copytree(self.new, nrr)
        for target in (brr, nrr):
            p = target / "campaigns" / "sonata-seed42-resumed.json"
            doc = json.loads(p.read_text())
            doc["run"]["configuration"]["seed"] = 99
            p.write_text(json.dumps(doc))
        res_rr = run_with_sim(good_sim, brr, nrr)
        self.assertNotEqual(res_rr.returncode, 0, res_rr.stdout + res_rr.stderr)

        # 4. Malformed decoded seeds (missing, null, string, bool), wrong final turn, wrong seat.
        for label, kwargs in [
            ("missing_seed", {"seed_overrides": {"sonata-seed7.save": "__MISSING__"}}),
            ("null_seed", {"seed_overrides": {"sonata-seed7.save": None}}),
            ("string_seed", {"seed_overrides": {"sonata-seed7.save": "7"}}),
            ("bool_seed", {"seed_overrides": {"sonata-seed7.save": True}}),
            ("wrong_final_turn", {"final_turn_overrides": {"sonata-seed7.save": 99}}),
            ("wrong_seat_agent", {"agent_overrides": {"sonata-seed7.save": "scripted"}}),
        ]:
            with self.subTest(decoded_case=label):
                sim = write_fake_simulator(self.tmp / f"sim_{label}.py", **kwargs)
                res = run_with_sim(sim, self.base, self.new)
                self.assertNotEqual(res.returncode, 0, f"{label} unexpectedly passed:\n{res.stdout}\n{res.stderr}")


if __name__ == "__main__":
    unittest.main()
