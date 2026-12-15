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
from types import SimpleNamespace
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().with_name("compare-sonata.py")
RUNNER = runpy.run_path(str(SCRIPT))
REPLAY = runpy.run_path(str(SCRIPT.with_name("replay-sonata.py")))
ROOT = SCRIPT.parents[1]


def rows(path):
    with path.open(newline="") as stream:
        return list(csv.DictReader(stream))


class ReplayLimit(unittest.TestCase):
    def test_candidate_gets_only_the_seconds_left_after_the_control(self):
        replay = REPLAY["replay"]
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            args = SimpleNamespace(binary=out / "sim", seat=1, save=out / "start.save",
                                   turns=3, control="control", candidate="candidate")
            # Model a control that used all but four seconds. Do not run a game.
            with patch("time.monotonic", side_effect=[0, 0, 86]), \
                    patch("subprocess.run", side_effect=[None, subprocess.TimeoutExpired("sim", 4)]) as run, \
                    patch.dict(replay.__globals__, read_result=lambda *_: None):
                with self.assertRaises(subprocess.TimeoutExpired):
                    replay(args, out)
                self.assertEqual([call.kwargs["timeout"] for call in run.call_args_list], [90, 4])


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
        self.assertTrue(all(r["profile_science_delta"] == "0" for r in pairs))
        self.assertTrue(all(r["profile_science"] == "" for r in rows(self.out / "classic.csv")))
        self.assertEqual({r["won"] for r in rows(self.out / "games.csv")}, {""})
        for r in rows(self.out / "games.csv") + rows(self.out / "classic.csv"):
            self.assertGreater(int(r["science_turns"]), 0)
            self.assertLessEqual(int(r["longest_zero_science_streak"]), int(r["zero_science_turns"]))
        for r in pairs:
            if r["arm"] == "1":
                self.assertEqual(r["science_total_delta"], "0")
                self.assertEqual(r["zero_science_turns_delta"], "0")

    def test_short_replay_checks_same_start_and_only_settled_turns(self):
        save = self.out / "start.save"
        reports = self.out / "short-replay"
        subprocess.run(["target/release/headless_sim", "--seed", "42", "--seat-agent", "1=sonata",
                        "--turns", "3", "--save-campaign", str(save), "--report", str(self.out / "start.json")],
                       cwd=ROOT, check=True, timeout=20, capture_output=True)
        subprocess.run([sys.executable, str(SCRIPT.with_name("replay-sonata.py")), str(save),
                        "data/agents/sonata/forecast.toml", "data/agents/sonata/science-recovery.toml",
                        "--seat", "1", "--out", str(reports)], cwd=ROOT, check=True, timeout=20)
        a, b = [REPLAY["read_result"](reports / name, 1, 3) for name in ("control.json", "candidate.json")]
        self.assertEqual(a[0], b[0])
        self.assertEqual([row[0] for row in a[2]], [4, 5, 6])
        self.assertFalse(a[1]["settings"]["planning"]["flexible_science"])
        self.assertTrue(b[1]["settings"]["planning"]["flexible_science"])
        self.assertEqual(b[3]["science"], sum(row[1] for row in b[2]))
        with self.assertRaises(ValueError):
            REPLAY["read_result"](reports / "candidate.json", 1, 4)
        # Checking just the total could mistake a missing zero for an observation.
        report = reports / "candidate.json"
        data = json.loads(report.read_text())
        seat = next(c for c in data["analytics"]["metrics"]["seats.civilizations"] if c["id"] == 1)
        seat["science"]["observed_turns"] -= 1
        report.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, "science observations disagree"):
            REPLAY["read_result"](report, 1, 3)

    def test_planning_sends_a_nearby_defender_during_the_warning(self):
        report = self.out / "planning-defend.json"
        subprocess.run([
            "target/release/headless_sim", "--scenario", "sonata-defend", "--seed", "42",
            "--agent-profile", "1=data/agents/sonata/planning.toml",
            "--report-detail", "lean", "--report", str(report),
        ], cwd=ROOT, check=True)
        data = json.loads(report.read_text())
        checks = data["run"]["scenario"]["checks"]
        self.assertTrue(checks and all(check["passed"] for check in checks), checks)
        metrics = RUNNER["event_metrics"](report, 1, data["coverage"],
                                          data["evidence"]["events"], [])
        self.assertGreater(metrics["warnings"], 0)
        self.assertGreater(metrics["relief_arrived"], 0)
        self.assertEqual(metrics["relief_refused"], 0)
        self.assertLessEqual(metrics["relief_arrived"], metrics["relief_sent"])

    def test_relief_and_builds_count_without_any_city_loss(self):
        report = self.out / "relief-test.json"
        events = report.parent / "relief-test.json.run-2" / "events.jsonl"
        events.parent.mkdir()

        def trace(kind, detail, seat=0):
            return dict(kind="agent.trace", turn=42, payload=dict(kind=kind, seat=seat, detail=detail))

        def completed(item, seat=0):
            return dict(kind="production.completed", turn=42, payload=dict(item=item),
                        entities=[dict(kind="civilization", id=seat)])

        def grade(records, losses):
            events.write_text("".join(json.dumps(record) + "\n" for record in records))
            coverage = dict(collector_dropped_events=0, events_compacted_by_kind={}, events_not_retained=0)
            evidence = dict(path=str(events.relative_to(report.parent)), bytes=events.stat().st_size)
            return RUNNER["event_metrics"](report, 0, coverage, evidence, losses)

        rows = [trace("city_threat", "city 3 arrival 1 need 3 standing 1 coming 2 building other defended 1"),
                trace("profile_relief", "sent 3 arrived 2 refused 1"),
                trace("profile_relief", "sent 8 arrived 4 refused 1", 1),
                completed("Courthouse"), completed("Forbidden Palace"), completed("Courthouse", 1)]
        stats = grade(rows, [])
        self.assertEqual([stats[k] for k in RUNNER["RELIEF"]], [1, 1, 0, 1, 3, 2, 1])
        self.assertEqual([stats[k] for k in RUNNER["CIVIC_BUILDS"]], [1, 1])
        classic = grade(rows, None)
        self.assertTrue(all(classic[k] is None for k in RUNNER["RELIEF"]))
        self.assertEqual(classic["courthouses"], 1)
        with self.assertRaises(ValueError):
            grade([trace("profile_relief", "sent 1 arrived 2 refused 0")], [])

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
            warned_losses=3, losses_below_need=2, losses_no_standing=1, losses_relying_on_arrivals=1,
            losses_without_timely_response=0, losses_readiness_unknown=3))
        for loss, present, timely, production in zip(losses, [0, 1, 0], [0, 0, 1], [False] * 3):
            loss.update(defenders_present=present, timely_relief=timely, production_in_time=production)
        self.assertEqual(judge(losses, warnings)["losses_without_timely_response"], 1)
        losses[0]["production_in_time"] = True
        self.assertEqual(judge(losses, warnings)["losses_without_timely_response"], 0)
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
            ("coverage", "events_compacted_by_kind", {"agent.trace": 1}),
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
