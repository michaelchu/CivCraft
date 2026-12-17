#!/bin/sh
# Reproducible cross-revision Sonata equivalence harness.
#
#   scripts/sonata-baseline.sh generate OUT_DIR
#       Build release headless_sim and capture Sonata-specific evidence into OUT_DIR:
#       - All registered sonata-* scenarios at seed 42 (settlement, economy,
#         government, defense, land campaigns, siege, buildup, diplomacy, air, naval)
#       - Three 60-turn mixed-seat tiny Genesis campaigns (--seat-agent 1=sonata)
#         at seeds 42, 7 and 99, including saved campaign bytes (with Sonata memory)
#       - One 10-turn save/load resume run from the seed-42 save
#       - A manifest recording git commit, dirty state, configurations and outcomes
#
#   scripts/sonata-baseline.sh compare BASELINE_DIR NEW_DIR
#       Validate both directories independently, then compare:
#       - Scenario/campaign pass/fail status
#       - All normalized JSON reports (excluding only elapsed_seconds, git_commit,
#         working_tree_dirty, and CLI output/input paths)
#       - All sidecars (changes.jsonl, events.jsonl, minimap.png, shared.jsonl,
#         snapshots.jsonl) and saved campaign files (.save) byte-for-byte
#       On sidecar divergence, report the earliest divergent turn.
set -eu

if ! command -v cargo >/dev/null 2>&1 && [ -f "$HOME/.cargo/env" ]; then
  . "$HOME/.cargo/env"
fi
cd "$(dirname "$0")/.."

usage() {
  sed -n '2,21p' "$0" | sed 's/^# \{0,1\}//' >&2
  exit 2
}

CAMPAIGN_SEEDS="42 7 99"
CAMPAIGN_TURNS=60
RESUME_SEED=42
RESUME_TURNS=10
SONATA_SEAT=1

generate() {
  out=$1
  mkdir -p "$out"
  if [ -n "$(find "$out" -mindepth 1 -maxdepth 1 2>/dev/null | head -n 1)" ]; then
    echo "error: $out is not empty" >&2
    exit 1
  fi

  mkdir -p "$out/scenarios" "$out/campaigns" "$out/logs"
  cargo build --offline --release --no-default-features --features scenarios --bin headless_sim
  bin=./target/release/headless_sim

  "$bin" --list-scenarios | grep '^sonata-' | sort >"$out/scenarios.txt"
  if [ ! -s "$out/scenarios.txt" ]; then
    echo "error: no sonata-* scenarios listed by headless_sim" >&2
    exit 1
  fi

  : >"$out/status.txt"
  while IFS= read -r name; do
    if "$bin" --scenario "$name" --seed 42 --report-detail lean \
      --report "$out/scenarios/$name.json" >"$out/logs/scenario-$name.log" 2>&1; then
      printf 'PASS scenario %s\n' "$name" >>"$out/status.txt"
    else
      printf 'FAIL scenario %s\n' "$name" >>"$out/status.txt"
    fi
  done <"$out/scenarios.txt"

  for seed in $CAMPAIGN_SEEDS; do
    if "$bin" --seed "$seed" --turns "$CAMPAIGN_TURNS" --map-size tiny --map-generator genesis \
      --seat-agent "${SONATA_SEAT}=sonata" --report-detail lean \
      --save-campaign "$out/campaigns/sonata-seed${seed}.save" \
      --report "$out/campaigns/sonata-seed${seed}.json" >"$out/logs/campaign-seed${seed}.log" 2>&1; then
      printf 'PASS campaign seed%s\n' "$seed" >>"$out/status.txt"
    else
      printf 'FAIL campaign seed%s\n' "$seed" >>"$out/status.txt"
    fi
  done

  if "$bin" --load-campaign "$out/campaigns/sonata-seed${RESUME_SEED}.save" \
    --turns "$RESUME_TURNS" --report-detail lean \
    --save-campaign "$out/campaigns/sonata-seed${RESUME_SEED}-resumed.save" \
    --report "$out/campaigns/sonata-seed${RESUME_SEED}-resumed.json" \
    >"$out/logs/campaign-seed${RESUME_SEED}-resumed.log" 2>&1; then
    printf 'PASS resume seed%s\n' "$RESUME_SEED" >>"$out/status.txt"
  else
    printf 'FAIL resume seed%s\n' "$RESUME_SEED" >>"$out/status.txt"
  fi

  git_commit=$(git rev-parse HEAD)
  if [ -z "$(git status --porcelain)" ]; then
    dirty=false
  else
    dirty=true
  fi

  python3 -I - "$out" "$git_commit" "$dirty" "$SONATA_SEAT" "$CAMPAIGN_TURNS" "$RESUME_SEED" "$RESUME_TURNS" <<'PY'
import json, pathlib, sys
out = pathlib.Path(sys.argv[1])
scenarios = [line.strip() for line in (out / "scenarios.txt").read_text().splitlines() if line.strip()]
manifest = {
    "git_commit": sys.argv[2],
    "working_tree_dirty": sys.argv[3] == "true",
    "profile": "release",
    "sonata_seat": int(sys.argv[4]),
    "campaign_seeds": [42, 7, 99],
    "campaign_turns": int(sys.argv[5]),
    "resume_seed": int(sys.argv[6]),
    "resume_turns": int(sys.argv[7]),
    "scenarios": scenarios,
}
(out / "manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n")
PY

  validate "$out"
  echo "Sonata baseline written to $out (commit $git_commit, dirty=$dirty)" >&2
}

validate() {
  dir=$1
  python3 -I - "$dir" <<'PY'
import json, pathlib, sys
root = pathlib.Path(sys.argv[1])
manifest_path = root / "manifest.json"
if not manifest_path.is_file():
    sys.exit(f"validation failed: missing {manifest_path}")
manifest = json.loads(manifest_path.read_text())
scenarios = manifest.get("scenarios", [])
if not scenarios:
    sys.exit(f"validation failed: empty scenarios list in {manifest_path}")
expected_reports = [root / "scenarios" / f"{name}.json" for name in scenarios]
for seed in manifest["campaign_seeds"]:
    expected_reports.append(root / "campaigns" / f"sonata-seed{seed}.json")
    save = root / "campaigns" / f"sonata-seed{seed}.save"
    if not save.is_file() or save.stat().st_size == 0:
        sys.exit(f"validation failed: missing or empty save {save}")
resume_seed = manifest["resume_seed"]
expected_reports.append(root / "campaigns" / f"sonata-seed{resume_seed}-resumed.json")
resume_save = root / "campaigns" / f"sonata-seed{resume_seed}-resumed.save"
if not resume_save.is_file() or resume_save.stat().st_size == 0:
    sys.exit(f"validation failed: missing or empty resumed save {resume_save}")
for report in expected_reports:
    if not report.is_file():
        sys.exit(f"validation failed: missing report {report}")
    doc = json.loads(report.read_text())
    if "run" not in doc:
        sys.exit(f"validation failed: malformed report {report}")
    for key, ev in doc.get("evidence", {}).items():
        if isinstance(ev, dict) and "path" in ev:
            sidecar = report.parent / pathlib.Path(ev["path"]).parent.name / pathlib.Path(ev["path"]).name
            if not sidecar.is_file():
                sys.exit(f"validation failed: missing sidecar {sidecar} referenced by {report}")
PY
}

compare() {
  base=$1
  new=$2
  for dir in "$base" "$new"; do
    [ -d "$dir" ] || { echo "error: $dir is not a directory" >&2; exit 2; }
    validate "$dir"
  done

  python3 -I - "$base" "$new" <<'PY'
import json, pathlib, sys

base = pathlib.Path(sys.argv[1])
new = pathlib.Path(sys.argv[2])

def normalize_report(path):
    doc = json.loads(path.read_text())
    run = doc.get("run", {})
    for key in ("elapsed_seconds", "git_commit", "working_tree_dirty", "report_path"):
        run.pop(key, None)
    cfg = run.get("configuration", {})
    if isinstance(cfg, dict):
        for key in ("save_campaign", "load_campaign", "report"):
            if key in cfg and isinstance(cfg[key], str):
                cfg[key] = pathlib.Path(cfg[key]).name
    scenario = run.get("scenario", {})
    if isinstance(scenario, dict) and isinstance(scenario.get("name"), str) and scenario["name"].endswith(".save"):
        scenario["name"] = pathlib.Path(scenario["name"]).name
    for ev in doc.get("evidence", {}).values():
        if isinstance(ev, dict) and "path" in ev:
            ev["path"] = pathlib.Path(ev["path"]).name
    return doc

def earliest_jsonl_turn(path_a, path_b):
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

def list_evidence(root):
    files = set()
    for p in root.rglob("*"):
        if not p.is_file():
            continue
        rel = p.relative_to(root)
        if rel.parts[0] == "logs" or rel.name in ("manifest.json", "scenarios.txt"):
            continue
        files.add(rel)
    return files

base_files = list_evidence(base)
new_files = list_evidence(new)
mismatches = 0

for missing in sorted(base_files - new_files):
    print(f"FAIL  missing in candidate: {missing}")
    mismatches += 1
for extra in sorted(new_files - base_files):
    print(f"FAIL  extra in candidate: {extra}")
    mismatches += 1

checked_json = 0
checked_bin = 0
for rel in sorted(base_files & new_files):
    pa = base / rel
    pb = new / rel
    if rel.name == "status.txt":
        if pa.read_text() != pb.read_text():
            print("FAIL  status.txt differs")
            mismatches += 1
        continue
    if rel.suffix == ".json" and len(rel.parts) == 2 and rel.parts[0] in ("scenarios", "campaigns"):
        if normalize_report(pa) != normalize_report(pb):
            print(f"FAIL  report differs: {rel}")
            mismatches += 1
        checked_json += 1
    else:
        if pa.read_bytes() != pb.read_bytes():
            if rel.suffix == ".jsonl":
                line_no, turn = earliest_jsonl_turn(pa, pb)
                print(f"FAIL  sidecar differs: {rel} (line {line_no}, turn={turn})")
            else:
                print(f"FAIL  binary differs: {rel}")
            mismatches += 1
        checked_bin += 1

bm = json.loads((base / "manifest.json").read_text())
nm = json.loads((new / "manifest.json").read_text())
print(
    f"Sonata comparison ({bm['git_commit'][:8]} vs {nm['git_commit'][:8]}): "
    f"{checked_json} reports, {checked_bin} sidecars/saves checked, {mismatches} mismatches"
)
sys.exit(1 if mismatches else 0)
PY
}

[ $# -ge 1 ] || usage
case "$1" in
  generate)
    [ $# -eq 2 ] || usage
    generate "$2"
    ;;
  compare)
    [ $# -eq 3 ] || usage
    compare "$2" "$3"
    ;;
  *)
    usage
    ;;
esac
