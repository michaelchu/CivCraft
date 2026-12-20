"""Shared evidence validation helpers for CivCraft baseline harnesses.

Used by both scripts/validate-baseline.py (standard split-baseline suite) and
scripts/validate-sonata-baseline.py (Sonata equivalence suite).
"""

import json
from pathlib import Path

REQUIRED_EVIDENCE_KEYS = ("snapshots", "events", "changes", "shared_values", "minimap")
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
SAVE_MAGIC = b"CIVCRAFT\x00"
MIN_SUPPORTED_SAVE_VERSION = 0x3E
MAX_SUPPORTED_SAVE_VERSION = 0x4A
MIN_VALID_SAVE_BYTES = 64


def require(condition, message):
    if not condition:
        raise ValueError(message)


def validate_turn_window(run, config):
    """Require either a legitimate game_over or completion of requested_turns."""
    requested = config.get("requested_turns")
    require(isinstance(requested, int) and requested > 0, "invalid requested_turns")
    turns_simulated = run.get("turns_simulated")
    require(isinstance(turns_simulated, int) and turns_simulated >= 0, "invalid turns_simulated")
    stop_reason = run.get("stop_reason")
    if stop_reason == "game_over":
        require(bool(run.get("game_over")), "stop_reason game_over without game_over payload")
    elif stop_reason == "turn_limit":
        require(turns_simulated == requested, f"incomplete turn window ({turns_simulated}/{requested})")
    elif stop_reason == "scenario_check":
        require(
            turns_simulated == requested or bool(run.get("game_over")),
            f"scenario_check stop before requested turns ({turns_simulated}/{requested})",
        )
    else:
        raise ValueError(f"unsupported stop_reason {stop_reason!r}")


def validate_scenario_checks(report, *, allow_failures=False):
    """Validate scenario check list and summary counts.

    Returns (passed_count, total_count, failed_checks) where failed_checks is a
    list of (check_name, detail) pairs.
    """
    run = report["run"]
    scenario = run.get("scenario")
    require(isinstance(scenario, dict), "missing run.scenario object")
    checks = scenario.get("checks")
    require(isinstance(checks, list) and len(checks) > 0, "missing scenario checks")

    failed = []
    passed_count = 0
    seen_names = set()
    for idx, check in enumerate(checks):
        require(isinstance(check, dict), f"scenario check {idx} is not an object")
        passed = check.get("passed")
        require(isinstance(passed, bool), f"scenario check {idx} missing boolean passed")
        name = check.get("name")
        if name is not None:
            require(isinstance(name, str) and bool(name), f"scenario check {idx} has invalid name")
            require(name not in seen_names, f"duplicate scenario check name {name!r}")
            seen_names.add(name)
        if passed:
            passed_count += 1
        else:
            failed.append((name or f"check_{idx}", str(check.get("detail", ""))))

    summary = report.get("summary")
    require(isinstance(summary, dict), "missing summary object")
    require(
        summary.get("scenario_checks_passed") == passed_count
        and summary.get("scenario_checks_total") == len(checks),
        "scenario summary counts disagree with checks",
    )

    status = run.get("status")
    if failed:
        require(allow_failures, "failed scenario checks")
        require(status == "failed", f"failed scenario checks but run.status is {status!r}")
        require(
            run.get("stop_reason") == "scenario_check",
            f"failed scenario has non-assertion stop_reason {run.get('stop_reason')!r}",
        )
    else:
        require(status == "completed", f"all scenario checks passed but run.status is {status!r}")

    return passed_count, len(checks), failed


def validate_sidecars(report_path: Path, report: dict, seen: set):
    """Validate every required evidence stream referenced by report."""
    evidence = report.get("evidence")
    require(isinstance(evidence, dict), "missing evidence object")
    parent = report_path.parent.resolve()

    for key in REQUIRED_EVIDENCE_KEYS:
        require(key in evidence, f"missing evidence entry {key!r}")
        entry = evidence[key]
        if key == "minimap" and entry is None:
            continue
        require(isinstance(entry, dict), f"evidence entry {key!r} must be an object")
        raw_path = entry.get("path")
        require(isinstance(raw_path, str) and bool(raw_path), f"missing path for {key!r}")
        relative = Path(raw_path)
        require(not relative.is_absolute(), f"absolute evidence path {raw_path!r}")
        require(".." not in relative.parts, f"directory traversal in evidence path {raw_path!r}")
        file = (parent / relative).resolve()
        require(file.is_relative_to(parent), f"evidence path escapes directory: {raw_path!r}")
        require(file.is_file(), f"missing {key} file {relative}")
        require(file not in seen, f"reused {key} file {relative}")
        seen.add(file)

        with file.open("rb") as stream:
            if key == "minimap":
                require(stream.read(8) == PNG_SIGNATURE, f"invalid minimap PNG signature: {relative}")
                continue
            if "format" in entry:
                require(entry["format"] == "jsonl", f"unexpected format {entry['format']!r} for {key}")
            count = 0
            for count, line in enumerate(stream, 1):
                require(
                    line.endswith(b"\n") and isinstance(json.loads(line), dict),
                    f"invalid {relative} record {count}",
                )
            records = entry.get("records")
            require(isinstance(records, int) and count == records, f"wrong record count for {relative}")
            if key == "snapshots":
                require(count > 0, f"missing snapshots in {relative}")
            if "bytes" in entry:
                require(
                    isinstance(entry["bytes"], int) and stream.tell() == entry["bytes"],
                    f"wrong byte count for {relative}",
                )


def validate_save_header(save_path: Path):
    """Validate campaign save existence, magic header, supported version, and minimum size."""
    require(save_path.is_file(), f"missing save file {save_path.name}")
    data = save_path.read_bytes()
    require(len(data) >= MIN_VALID_SAVE_BYTES, f"save file too small ({len(data)} bytes): {save_path.name}")
    require(data[: len(SAVE_MAGIC)] == SAVE_MAGIC, f"invalid save magic header: {save_path.name}")
    version = data[len(SAVE_MAGIC)]
    require(
        MIN_SUPPORTED_SAVE_VERSION <= version <= MAX_SUPPORTED_SAVE_VERSION,
        f"unsupported save format version 0x{version:02X}: {save_path.name}",
    )
