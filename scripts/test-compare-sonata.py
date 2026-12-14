#!/usr/bin/env python3
"""Run from the repo root after building release headless_sim with scenarios."""
import csv
import json
import runpy
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().with_name("compare-sonata.py")
RUNNER = runpy.run_path(str(SCRIPT))
ROOT = SCRIPT.parents[1]


def rows(path):
    with path.open(newline="") as stream:
        return list(csv.DictReader(stream))


class Comparison(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = tempfile.TemporaryDirectory()
        cls.addClassCleanup(directory.cleanup)
        cls.out = Path(directory.name) / "reports"
        subprocess.run([
            sys.executable, str(SCRIPT), "--binary", "target/release/headless_sim", "--classic",
            "--out", str(cls.out), "--jobs", "1", "--seeds", "9,10", "--seats", "0,2",
            "--landforms", "pangaea,archipelago", "--turns", "8",
            "data/agents/sonata/baseline.toml", "data/agents/sonata/science-50.toml",
        ], cwd=ROOT, check=True)
        cls.report = cls.out / "9-0-pangaea-0.json"
        cls.job = ((9, 0, "pangaea"), 0, None)

    def test_pairing_and_classic_controls(self):
        manifest = json.loads((self.out / "manifest.json").read_text())
        self.assertEqual(manifest["cases"], [[9, 0, "pangaea"], [10, 2, "archipelago"]])
        self.assertEqual(manifest["changes"]["1"], {})
        self.assertEqual(manifest["changes"]["2"],
                         {"economy.science_floor": {"baseline": 40, "candidate": 50}})
        pairs = rows(self.out / "pairs.csv")
        self.assertEqual(len(pairs), 4)
        self.assertEqual([r["score_delta"] for r in pairs if r["arm"] == "1"], ["0", "0"])
        self.assertEqual(len(rows(self.out / "vs-classic.csv")), 6)
        self.assertEqual(len(rows(self.out / "summary.csv")), 5)
        self.assertEqual([r["captured"] for r in rows(self.out / "classic.csv")], ["", ""])
        self.assertTrue(all(r["warned_losses_delta"] == "" for r in rows(self.out / "vs-classic.csv")))
        self.assertTrue(all(r["warned_losses_delta"] == "0" for r in pairs))
        self.assertEqual({r["won"] for r in rows(self.out / "games.csv")}, {""})
        for r in rows(self.out / "games.csv") + rows(self.out / "classic.csv"):
            self.assertGreater(int(r["science_turns"]), 0)
            self.assertLessEqual(int(r["longest_zero_science_streak"]), int(r["zero_science_turns"]))
        for r in pairs:
            if r["arm"] == "1":
                self.assertEqual(r["science_total_delta"], "0")
                self.assertEqual(r["zero_science_turns_delta"], "0")

    def test_unobserved_science_is_not_zero(self):
        original = self.report.read_text()
        self.addCleanup(self.report.write_text, original)
        fresh = RUNNER["read_game"](self.report, 8, self.job)
        old = json.loads(original)
        del old["analytics"]["metrics"]["seats.civilizations"][0]["science"]
        self.report.write_text(json.dumps(old))
        previous = RUNNER["read_game"](self.report, 8, self.job)
        self.assertIsNone(previous[0]["zero_science_turns"])
        pair = RUNNER["compare"](previous, fresh)
        self.assertIsNone(pair["science_total_delta"])
        self.assertIsNone(RUNNER["summarize"](0, [pair])["zero_science_turns_delta"])

    def test_garrison_at_last_warning_in_each_ownership_period(self):
        losses = [dict(city=3, turn=9, seen=True, warned_from=6),
                  dict(city=3, turn=20, seen=True, warned_from=19),
                  dict(city=5, turn=11, seen=True, warned_from=10),
                  dict(city=8, turn=10, seen=False, warned_from=None)]
        # Turn, requested, standing, assigned elsewhere for this garrison.
        warnings = {3: [(6, 2, 2, 0), (8, 3, 0, 3), (19, 2, 2, 0), (22, 3, 0, 0)],
                    5: [(10, 4, 1, 2)], 8: [(6, 3, 1, 0)]}
        judge = RUNNER["defence_metrics"]
        self.assertEqual(judge(losses, warnings), dict(
            warned_losses=3, losses_below_need=2, losses_no_standing=1, losses_relying_on_arrivals=1))
        with self.assertRaisesRegex(ValueError, "missing warning"):
            judge(losses, {**warnings, 5: [(9, 4, 1, 2), (12, 4, 1, 0)]})

    def test_victory_is_independent_of_rank_and_requires_both_outcomes(self):
        original = self.report.read_text()
        self.addCleanup(self.report.write_text, original)
        pending = RUNNER["read_game"](self.report, 8, self.job)
        data = json.loads(original)
        data["run"]["game_over"] = "The game ended."
        self.report.write_text(json.dumps(data))
        with self.assertRaises(ValueError):
            RUNNER["read_game"](self.report, 8, self.job)
        results = []
        for winner in (2, 0):
            data["run"]["game_result"] = {"kind": "Culture", "winner": winner}
            self.report.write_text(json.dumps(data))
            results.append(RUNNER["read_game"](self.report, 8, self.job))
        self.assertEqual(results[0][0]["rank"], results[1][0]["rank"])
        pairs = [RUNNER["compare"](*results), RUNNER["compare"](pending, results[1])]
        summary = RUNNER["summarize"](0, pairs)
        self.assertEqual(summary["decided_pairs"], 1)
        self.assertEqual((summary["candidate_wins"], summary["reference_wins"]), (1, 0))

    def test_distinguish_new_and_shared_failures(self):
        row, start, profile = RUNNER["read_game"](self.report, 8, self.job)
        a = dict(row, failed="shared old")
        b = dict(row, arm=1, score=row["score"] - 5, failed="shared new")
        pair = RUNNER["compare"]((a, start, profile), (b, start, profile))
        self.assertEqual((pair["new_failures"], pair["cleared"]), ("new", "old"))
        self.assertIsNone(pair["first_adoption_delta"])
        self.assertEqual(RUNNER["summarize"](0, [pair])["median_delta"], -5)
        for other in [(b, (), profile), (b, start, dict(profile, budgets={}))]:
            with self.assertRaises(ValueError):
                RUNNER["compare"]((a, start, profile), other)

    def test_report_both_sides_when_survival_changes_cancel_out(self):
        live = RUNNER["read_game"](self.report, 8, self.job)
        lost = (dict(live[0], alive=False), live[1], live[2])
        pairs = [RUNNER["compare"](live, lost), RUNNER["compare"](lost, live)]
        summary = RUNNER["summarize"](0, pairs)
        self.assertEqual(summary["alive_delta"], 0)
        self.assertEqual((summary["new_eliminations"], summary["avoided_eliminations"]), (1, 1))

    def test_reject_incomplete_observations(self):
        original = self.report.read_text()
        self.addCleanup(self.report.write_text, original)
        for section, field, bad in [
            ("run", "status", "running"),
            ("coverage", "analyzer_event_coverage_complete", False),
            ("coverage", "collector_dropped_events", 1),
            ("coverage", "events_compacted_by_kind", {"military.bombard": 1}),
            ("seat", "trace_limit_turns", 1),
            ("seat", "agent_traces", {}),
        ]:
            game = json.loads(original)
            seat = game["analytics"]["metrics"]["seats.civilizations"][0]
            (seat if section == "seat" else game[section])[field] = bad
            self.report.write_text(json.dumps(game))
            with self.subTest(field=field), self.assertRaises(ValueError):
                RUNNER["read_game"](self.report, 8, self.job)


if __name__ == "__main__":
    unittest.main()
