"""Contract tests for the offline Sonata decision viewer. No campaign required."""
import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


SCRIPT = Path(__file__).with_name("director-dashboard.py")


class Dashboard(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.folder = Path(directory.name)
        self.report = self.folder / "report.json"
        self.stream = self.folder / "events.jsonl"
        self.output = self.folder / "page.html"
        self.rows = [
            self.trace(1, 3, "director", "focus=Science"),
            self.trace(0, 2, "support_budget", "private legacy seat"),
            self.trace(1, 2, "director", "focus=Expansion"),
            self.trace(1, 3, "other", "unselected record"),
            self.trace(2, 2, "director", "focus=Culture </script><script>"),
        ]
        self.metadata = {
            "run": {"status": "completed", "configuration": {"seed": 50, "report_detail": "lean"}},
            "coverage": {"collector_dropped_events": 0},
        }

    @staticmethod
    def trace(seat, turn, kind, detail):
        return {"turn": turn, "kind": "agent.trace",
                "payload": {"seat": seat, "kind": kind, "detail": detail}}

    def generate(self, truncate=False):
        self.stream.write_text("".join(json.dumps(row) + "\n" for row in self.rows))
        self.metadata["evidence"] = {"events": {
            "path": self.stream.name, "bytes": self.stream.stat().st_size,
            "records": len(self.rows),
        }}
        self.report.write_text(json.dumps(self.metadata))
        if truncate:
            self.stream.write_text("")
        return subprocess.run([sys.executable, str(SCRIPT), str(self.report),
                               "--out", str(self.output)], capture_output=True, text=True)

    def test_orders_turns_separates_seats_and_escapes_embedded_html(self):
        result = self.generate()
        self.assertEqual(result.returncode, 0, result.stderr)
        page = self.output.read_text()
        self.assertNotIn("private legacy seat", page)
        self.assertNotIn("unselected record", page)
        self.assertNotIn("Culture </script>", page)
        data = json.loads(re.search(r'id="data">(.*?)</script>', page).group(1))
        self.assertEqual(len(data), 2)
        self.assertEqual([t[0] for t in data[0]["turns"]], [2, 3])
        self.assertEqual(data[1]["turns"][0][1][0][1], "focus=Culture </script><script>")

    def test_only_own_activity_is_attached_to_each_seat(self):
        self.rows.extend([
            {"turn": 2, "kind": "production.completed",
             "entities": [{"kind": "civilization", "id": 1}], "payload": {"item": "Library"}},
            {"turn": 2, "kind": "military.combat",
             "payload": {"attacker_owner": 1, "attacker_kind": "Bowman",
                         "defender_owner": 2, "defender_kind": "Legionary"}},
            {"turn": 2, "kind": "lifecycle.changed",
             "payload": {"event": "city_transferred", "reason": "conquest", "new_owner": 1,
                         "city": {"owner": 2, "name": "Ravenna"}}},
        ])
        result = self.generate()
        self.assertEqual(result.returncode, 0, result.stderr)
        data = json.loads(re.search(r'id="data">(.*?)</script>', self.output.read_text()).group(1))
        self.assertEqual(data[0]["activity"]["2"], {
            "Produced": {"Library": 1}, "Attacked with": {"Bowman": 1}, "Took": {"Ravenna": 1},
        })
        self.assertEqual(data[1]["activity"]["2"], {
            "Defended with": {"Legionary": 1}, "Lost": {"Ravenna": 1},
        })

    def test_preserves_previous_file(self):
        self.output.write_text("previous")
        self.assertNotEqual(self.generate().returncode, 0)
        self.assertEqual(self.output.read_text(), "previous")

    def test_rejects_incomplete_evidence(self):
        self.assertIn("differs", self.generate(truncate=True).stderr)
        self.metadata["coverage"]["collector_dropped_events"] = 1
        self.assertIn("Incomplete", self.generate().stderr)
        self.metadata["coverage"]["collector_dropped_events"] = 0
        self.rows.append({"kind": "agent.trace_limit"})
        self.assertIn("limit", self.generate().stderr)
        self.assertFalse(self.output.exists())

    def test_requires_lean_completed_director_report(self):
        self.rows.clear()
        self.assertIn("No director", self.generate().stderr)
        self.metadata["run"]["configuration"]["report_detail"] = "verbose"
        self.assertIn("--report-detail lean", self.generate().stderr)
        self.metadata["run"]["status"] = "running"
        self.assertIn("Finish", self.generate().stderr)
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
