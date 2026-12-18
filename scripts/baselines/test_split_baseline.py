"""Run with python3 scripts/test_split_baseline.py, without building the game."""

import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("split-baseline.sh").resolve()


class BaselineTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name) / "base"
        self.new = Path(temp.name) / "new"
        self.base.mkdir()
        for seed in (42, 7, 99):
            self.report(f"seed{seed}", seed, 60, "tiny")
            self.report(f"long{seed}", seed, 540, "small")
        for name in ("army-combat", "air-warfare", "nuclear-warfare"):
            self.report(name, 42, 1, None)
        shutil.copytree(self.base, self.new)

    def report(self, name, seed, turns, size):
        config = dict(seed=seed, scenario=None if size else name, report_detail="lean",
                      map_generator="genesis", map_size=size, requested_turns=turns)
        run = dict(status="completed", stop_reason="turn_limit", turns_simulated=turns,
                   configuration=config, scenario={"checks": [{"passed": True}]})
        evidence = {"minimap": None}
        for stream in ("changes", "events", "shared_values", "snapshots"):
            file = self.base / f"{name}.{stream}.jsonl"
            file.write_bytes(b"{}\n")
            evidence[stream] = dict(path=file.name, records=1)
        summary = dict(scenario_checks_passed=1, scenario_checks_total=1)
        (self.base / f"{name}.json").write_text(json.dumps(
            dict(run=run, evidence=evidence, summary=summary)))

    def compare(self, success=False):
        result = subprocess.run(["sh", SCRIPT, "compare", self.base, self.new],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode == 0, success, result.stdout + result.stderr)

    def test_valid_and_changed_evidence(self):
        self.compare(success=True)
        (self.new / "seed42.events.jsonl").write_bytes(b'{"different":true}\n')
        self.compare()

    def test_missing_on_both_sides(self):
        for root in (self.base, self.new):
            (root / "long99.json").unlink()
        self.compare()

    def test_truncated_on_both_sides(self):
        for root in (self.base, self.new):
            (root / "seed7.snapshots.jsonl").write_bytes(b"")
        self.compare()

    def test_invalid_matching_reports(self):
        for field in ("status", "map_generator", "checks"):
            with self.subTest(field=field):
                name = "army-combat" if field == "checks" else "seed42"
                original = (self.base / f"{name}.json").read_text()
                data = json.loads(original)
                run = data["run"]
                if field == "status":
                    run["status"] = "running"
                elif field == "map_generator":
                    run["configuration"]["map_generator"] = "fractal"
                else:
                    run["scenario"]["checks"][0]["passed"] = False
                for root in (self.base, self.new):
                    (root / f"{name}.json").write_text(json.dumps(data))
                self.compare()
                for root in (self.base, self.new):
                    (root / f"{name}.json").write_text(original)


if __name__ == "__main__":
    unittest.main()
