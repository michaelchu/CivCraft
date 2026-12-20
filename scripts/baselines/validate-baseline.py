"""Validate a split-baseline directory against the run list supplied on stdin."""

import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from baseline_validation import (
    require,
    validate_scenario_checks,
    validate_sidecars,
    validate_turn_window,
)


def validate_report(path, options, seen):
    report = json.loads(path.read_bytes())
    run = report["run"]
    config = run["configuration"]
    require(run["status"] == "completed", "run did not complete")
    require(config["report_detail"] == "lean", "expected lean evidence")
    require(config["seed"] == int(options["--seed"]), "unexpected seed")
    require(config["scenario"] == options.get("--scenario"), "unexpected scenario")
    if "--scenario" in options:
        validate_scenario_checks(report, allow_failures=False)
    else:
        for key in ("map_generator", "map_size"):
            require(config[key] == options["--" + key.replace("_", "-")], f"unexpected {key}")
        require(config["requested_turns"] == int(options["--turns"]), "wrong turn limit")

    # A campaign can end legitimately before the requested number of turns.
    validate_turn_window(run, config)
    validate_sidecars(path, report, seen)


def main():
    directory = Path(sys.argv[1]).resolve()
    seen = set()
    for line in sys.stdin:
        name, args = line.strip().split(":", 1)
        words = args.split()
        path = directory / f"{name}.json"
        try:
            validate_report(path, dict(zip(words[::2], words[1::2], strict=True)), seen)
        except (OSError, ValueError, KeyError, TypeError) as error:
            sys.exit(f"FAIL {path}: {error}")
    if not seen:
        sys.exit("FAIL empty baseline run list")


if __name__ == "__main__":
    main()
