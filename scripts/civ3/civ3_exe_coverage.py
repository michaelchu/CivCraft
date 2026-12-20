"""Index explicit Conquests addresses. Keep the detailed TSV outside Git."""
import argparse
import csv
import hashlib
import re
import struct
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EXE_HASH = "55a6efca2b51cad94a91fc1f67192742fcd35ad669204df54142781d2700aa4c"
CSV_HASH = "4ea4ed2e524296fa6557414ba7ed59e3c30848bb80885a9d18c3e379561a89df"
ADDRESS = re.compile(r"\b(?:0x)?0*([4-9a-f][0-9a-f]{5})\b", re.I)
DISPLAY = re.compile(
    r"sprite|draw|screen|^main_gui|^city_form_|^espionage_form_|^map_renderer|_hud_|^open_tile_info|"
    r"^pcx|popup|animat|sound|music|button|"
    r"font|menu|text|^opengl|^civilopedia|mouse|cursor|dialog|^advisor|_pedia_|"
    r"^addr_addr_|save_game|load_game|mappedfile|^print_|^timer_|_hover", re.I)
GAME = re.compile(
    r"^(unit|city|leader|map|fighter|tile|trade|despawn|game_|match_ai|espionage|"
    r"improvement|buildings|diploform_assemble)|"
    r"\bai_|_ai_|combat|defen[cs]e|attack|movement|move_points|worker|anarchy|_city|_unit|"
    r"_tile|_war|wonder|corruption|_bombard|_resource|_tech|pollution|"
    r"work_area|science_age|autoraze|_export|pop_capped|enslave|steal_plans|_nuke|_trade_|"
    r"growth|improv|barb|_zoc|_culture|_turn|production|gold_|interturn", re.I)


def verified(path, expected):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != expected:
        raise SystemExit(f"Unexpected SHA-256 for {path}. Check release and catalogue.")
    return data


def pe_reader(data):
    pe = struct.unpack_from("<I", data, 60)[0]
    count, opt = struct.unpack_from("<H12xH", data, pe + 6)
    base = struct.unpack_from("<I", data, pe + 52)[0]
    sections = [struct.unpack_from("<8sIIII", data, pe + 24 + opt + 40 * i)
                for i in range(count)]

    def locate(address):
        for name, length, rva, size, raw in sections:
            delta = address - base - rva
            if 0 <= delta < max(size, length):
                return name.rstrip(b"\0").decode(), raw + delta if delta < size else None
        return "constant" if address < base else "unmapped", None

    return locate


def index(sources):
    mentions = defaultdict(list)
    for path, content in sources:
        for n, line in enumerate(content.splitlines(), 1):
            for addr in sorted({int(m[1], 16) for m in ADDRESS.finditer(line)}):
                mentions[addr].append(f"{path}:{n}")
    return {addr: ";".join(locations) for addr, locations in mentions.items()}


def reports(folder):
    for n in range(1, 43):
        batch = folder / ("audit" if n == 1 else f"audit{n}")
        paths = sorted(p for p in batch.rglob("*.md")
                       if p.name not in {"BRIEF.md", "BUILD.md", "SPEC.md"})
        if not paths:
            raise SystemExit(f"No reports in {batch}")
        for path in paths:
            yield path.relative_to(folder), path.read_text(encoding="utf-8")


def docs(rev):
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=ROOT, encoding="utf-8")

    folder = "docs/civ3-rules-audit"
    paths = (git("ls-tree", "-r", "--name-only", rev, "--", folder).splitlines()
             if rev else sorted(str(p.relative_to(ROOT)) for p in (ROOT / folder).glob("*.md")))
    for path in ["docs/CIV3_RULES_AUDIT.md", *paths]:
        if path.endswith(".md") and not Path(path).name.startswith(("archive-", "exe-")):
            yield path, (git("show", f"{rev}:{path}") if rev else
                         (ROOT / path).read_text(encoding="utf-8"))


def relevance(job, section, name):
    if job == "ignore":
        return "ignored"
    if section == "constant":
        return "constant"
    if DISPLAY.search(name):
        return "presentation/io"
    return "gameplay?" if GAME.search(name) else "review"


def scan(args):
    data = verified(args.exe, EXE_HASH)
    locate = pe_reader(data)
    source = verified(args.evidence / "c3x.csv", CSV_HASH).decode().expandtabs()
    rows = csv.DictReader(source.splitlines(), skipinitialspace=True)
    archive, audit = index(reports(args.evidence)), index(docs(args.rev))
    for row in rows:
        job, name = row["JOB"], row["NAME"]
        addr = int(row["STEAM ADDR"], 0)
        section, offset = locate(addr)
        category = relevance(job, section, name)
        target = None
        if job == "repl call" and offset is not None and data[offset] == 0xe8:
            target = addr + 5 + struct.unpack_from("<i", data, offset + 1)[0]
        if job == "repl vptr" and offset is not None:
            target = struct.unpack_from("<I", data, offset)[0]
        active = category not in {"ignored", "constant"}
        yield dict(line=rows.line_num, job=job, steam=hex(addr), section=section,
                   name=name, relevance=category,
                   reports=archive.get(addr, "") if active else "",
                   docs=audit.get(addr, "") if active else "",
                   target=hex(target) if target is not None else "",
                   target_reports=archive.get(target, ""), target_docs=audit.get(target, ""))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence", type=Path, default=ROOT.parent / "civ3-evidence")
    parser.add_argument("--exe", type=Path, default=ROOT.parent / "source/Conquests/Civ3Conquests.exe")
    parser.add_argument("--rev", help="Git revision for docs, defaults to working tree")
    parser.add_argument("--summary", action="store_true")
    args = parser.parse_args()
    rows = list(scan(args))
    if not args.summary:
        writer = csv.DictWriter(sys.stdout, rows[0].keys(), delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
        return
    for key in ("job", "relevance"):
        print(key, "rows", "reports", "docs", "both", "targets", "target mentioned", sep="\t")
        for label, count in sorted(Counter(r[key] for r in rows).items()):
            group = [r for r in rows if r[key] == label]
            print(label, count, sum(bool(r["reports"]) for r in group),
                  sum(bool(r["docs"]) for r in group),
                  sum(bool(r["reports"] and r["docs"]) for r in group),
                  sum(bool(r["target"]) for r in group),
                  sum(bool(r["target_reports"] or r["target_docs"]) for r in group), sep="\t")


if __name__ == "__main__":
    main()
