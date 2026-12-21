"""Focused fixtures for the offline strategic audit."""
import runpy
import unittest
from pathlib import Path

measure = runpy.run_path(str(Path(__file__).with_name("strategy-outcomes.py")))["measure"]


def snapshot(turn, techs):
    return {"turn": turn, "research": {"civilizations": [
        {"owner": 0, "known_technology_ids": techs}
    ]}}


def event(turn, category, **data):
    return {"turn": turn, "kind": category, "payload": data}


def trace(turn, name, detail):
    return event(turn, "agent.trace", kind=name, detail=detail, seat=0)


class Outcomes(unittest.TestCase):
    def test_trade_before_checkpoint_and_inference(self):
        events = [
            event(211, "research.technology_changed", action="acquired", owner=0, technology_id=11),
            trace(211, "strategic_capacity", "knight=1/2 cavalry=1/0"),
        ]
        result = measure([snapshot(1, []), snapshot(211, [11])], events, range(0, 6, 2), {})
        self.assertEqual(result["knight_available"], 1)
        self.assertEqual(result["cavalry_mid_false_positive"], 1)
        self.assertEqual(result["cavalry_unlocked"], 0)
        with self.assertRaises(ValueError):
            measure([snapshot(1, []), snapshot(211, [11])], [], range(0, 6, 2), {})

    def test_uninterrupted_retention_and_late_arrival(self):
        def conquest(turn, owner):
            return event(turn, "lifecycle.changed", event="city_transferred", reason="conquest",
                         city={"id": 17, "owner": owner}, new_owner=1-owner)

        events = [
            trace(200, "campaign_launched", "plan 4 target 17 of 1 eta 3"),
            trace(205, "campaign_phase", "plan 4 to siege"),
            conquest(206, 1), conquest(226, 0), conquest(229, 1),
        ]
        result = measure([snapshot(1, []), snapshot(250, [])], events, range(0, 6, 2), {})
        self.assertEqual(result["late"], 1)
        self.assertEqual(result["held10"], 2)
        self.assertEqual(result["held20"], 1)
        self.assertEqual(result["eligible40"], 1)
        self.assertEqual(result["held40"], 0)


if __name__ == "__main__":
    unittest.main()
