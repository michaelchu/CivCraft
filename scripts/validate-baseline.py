"""Validate a split-baseline directory against the run list supplied on stdin."""

import json
from pathlib import Path
import sys


def require(condition, message):
    if not condition:
        raise ValueError(message)


def validate_report(path, options, seen):
    report = json.loads(path.read_bytes())
    run = report["run"]
    config = run["configuration"]
    require(run["status"] == "completed", "run did not complete")
    require(config["report_detail"] == "lean", "expected lean evidence")
    require(config["seed"] == int(options["--seed"]), "unexpected seed")
    require(config["scenario"] == options.get("--scenario"), "unexpected scenario")
    if "--scenario" in options:
        checks = run["scenario"]["checks"]
        summary = report["summary"]
        require(checks and all(c["passed"] is True for c in checks)
                and summary["scenario_checks_passed"] == len(checks)
                and summary["scenario_checks_total"] == len(checks),
                "missing or failed scenario checks")
    else:
        for key in ("map_generator", "map_size"):
            require(config[key] == options["--" + key.replace("_", "-")], f"unexpected {key}")
        require(config["requested_turns"] == int(options["--turns"]), "wrong turn limit")

    # A campaign can end legitimately before the requested number of turns.
    require((run["stop_reason"] == "game_over" and run.get("game_over")) or
            (run["stop_reason"] == "turn_limit" and
             run["turns_simulated"] == config["requested_turns"]), "incomplete turn window")

    evidence = report["evidence"]
    for key in ("snapshots", "events", "changes", "shared_values", "minimap"):
        entry = evidence[key]
        if key == "minimap" and entry is None:
            continue
        relative = Path(entry["path"])
        file = (path.parent / relative).resolve()
        require(not relative.is_absolute() and file.is_relative_to(path.parent)
                and file.is_file() and file not in seen, f"invalid or reused {key} file {relative}")
        seen.add(file)
        with file.open("rb") as stream:
            if key == "minimap":
                require(stream.read(8) == b"\x89PNG\r\n\x1a\n", "invalid minimap")
                continue
            count = 0
            for count, line in enumerate(stream, 1):
                require(line.endswith(b"\n") and isinstance(json.loads(line), dict),
                        f"invalid {relative} record {count}")
            require(count == entry["records"], f"wrong record count for {relative}")
            if key == "snapshots":
                require(count > 0, "missing snapshots")
            if "bytes" in entry:
                require(stream.tell() == entry["bytes"], f"wrong byte count for {relative}")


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
