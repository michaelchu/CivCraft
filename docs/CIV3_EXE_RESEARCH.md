# Reading Civ III rules from Civ3Conquests.exe

See [Explore movement, diplomatic refusals and peer timing](civ3-rules-audit/movement-refusals-and-sync.md)
for the latest paired traces and regression cases.

See [route costs, diplomatic valuation and Turnless deadlines](civ3-rules-audit/routes-prices-and-timers.md)
for search costs, price bands and timer formulas.

See [exploration targets, counteroffers and alternate turns](civ3-rules-audit/targets-counters-and-turns.md)
for the preceding review.

`conquests.biq` gives numbers. The program shows how they are combined. This
guide covers static, read-only analysis: never run, patch or commit the exe,
and do not commit disassembly. Keep the output in a scratch folder.

Follow [Gameplay authority](../AGENTS.md#gameplay-authority) for evidence
and approval. A program-only finding requires two independent readings
that agree. Record unresolved questions in the audit and leave the existing
rule in place.

See the [power, cargo, renewal and exploration traces](civ3-rules-audit/power-and-renewal.md)
for the earlier findings on ongoing agreements and Explore state.

## Setup

The file is `$CIVCRAFT_SOURCE_DIR/Conquests/Civ3Conquests.exe`. All addresses
below are for the copy with this SHA-256. Check it first.

`55a6efca2b51cad94a91fc1f67192742fcd35ad669204df54142781d2700aa4c`

Disassemble it once (about 31 MB of text) with the macOS tool, which is LLVM's:

```bash
/usr/bin/objdump -d --x86-asm-syntax=intel --no-show-raw-insn "$EXE" > "$SCRATCH/civ3.asm"
```

## C3X references

**Stock Civ III Conquests only.** Use C3X solely as a research reference.
Exclude its custom features, gameplay modifications, AI improvements, balance
changes and bug fixes unless the owner explicitly approves them. Preserve
original behavior, including its limitations, subject to the
[gameplay authority hierarchy](../AGENTS.md#gameplay-authority).

These links point to [C3X revision `52aaac6d`](https://github.com/maxpetul/C3X/tree/52aaac6da2129793cee2959cb187e8a8b326f0c4).
No C3X reference independently establishes a stock rule. Two readers citing
the same C3X observation still need to verify it independently.

| Reference | Use |
| --- | --- |
| [`civ_prog_objects.csv`](https://github.com/maxpetul/C3X/blob/52aaac6da2129793cee2959cb187e8a8b326f0c4/source/civ_prog_objects.csv) | Identify candidate function and object names. The local copy is `c3x.csv`. |
| [`Civ3Conquests.h`](https://github.com/maxpetul/C3X/blob/52aaac6da2129793cee2959cb187e8a8b326f0c4/source/Civ3Conquests.h) | Check proposed stock structure layouts and field names. The local copy is `Civ3.h`. |
| [`common.c`](https://github.com/maxpetul/C3X/blob/52aaac6da2129793cee2959cb187e8a8b326f0c4/source/common.c) | Interpret the catalogue’s `JOB` categories and release columns. |
| [`Notes/`](https://github.com/maxpetul/C3X/tree/52aaac6da2129793cee2959cb187e8a8b326f0c4/Notes) | Find community observations and hypotheses. Keep proposals and balance ideas out of the evidence. |
| [`changelog.txt`](https://github.com/maxpetul/C3X/blob/52aaac6da2129793cee2959cb187e8a8b326f0c4/changelog.txt) | Identify fixes and features introduced by C3X. |
| [`default.c3x_config.ini`](https://github.com/maxpetul/C3X/blob/52aaac6da2129793cee2959cb187e8a8b326f0c4/default.c3x_config.ini) | Identify optional changes to exclude, even when C3X enables them by default. |
| [`C3X.h`](https://github.com/maxpetul/C3X/blob/52aaac6da2129793cee2959cb187e8a8b326f0c4/source/C3X.h) | Distinguish mod-specific types and settings from stock structures. |
| [`injected_code.c`](https://github.com/maxpetul/C3X/blob/52aaac6da2129793cee2959cb187e8a8b326f0c4/source/injected_code.c) | Consult comments about original behavior only. Exclude the replacement logic. |

For the executable hash above, use the CSV’s `STEAM ADDR` column. Check
`JOB` first. A row can identify a data object, a call site or an ignored
entry. A preceding `ret` or `nop` alone cannot establish a function boundary.

## Local evidence

The [local inventory](../../civ3-evidence/README.md) lists the reference
files and audit reports. It lives outside the Git checkout and is available
only in workspaces with the sibling `civ3-evidence/` folder. Keep it local.
Use `cp.txt` for Civilopedia line references. Follow the inventory’s rules
for `FIELDS.md` because it includes earlier findings. When independently
rechecking a previously audited area, the second reader must skip that file
and prior conclusions until their own report is complete.

## Finding a routine

1. **By name.** Search the CSV, for example for `corrupt`.
2. **By text.** Find a file name or message key in the exe, convert its file
   offset to a virtual address, then search the assembly for that address. The
   code that loads an art sheet shows which table it fills.
3. **By table or field.** Search for the table's offset to find the code that
   reads it.
4. **By virtual call.** `call dword ptr [edx + 0xbc]` is slot `0xbc / 4` of some
   class. The map renderer's table is at `0x687614`. The same offset means
   something else on another class, so check what is in `ecx` and how many
   arguments are pushed.

## Helper

Save as `exe.py` in the scratch folder. Run `python3 -I exe.py EXE ASM ADDRESS`.

```python
import re, struct, sys
data = open(sys.argv[1], "rb").read()
pe = struct.unpack_from("<I", data, 60)[0]
count, opt = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
base = struct.unpack_from("<I", data, pe + 52)[0]
sections = [struct.unpack_from("<8sIIII", data, pe + 24 + opt + 40 * i) for i in range(count)]

def offset(address):
    """File offset of a virtual address, to read strings, floats and jump tables."""
    for _, _, start, size, raw in sections:
        if base + start <= address < base + start + size:
            return raw + address - base - start

def body(lines, start):
    """One function: up to the first ret that no earlier jump passes over."""
    far, inside = start, False
    for line in lines:
        m = re.match(r"\s+([0-9a-f]+):\s+(\S+)\s*(.*)", line)
        if not m:
            continue
        at = int(m[1], 16)
        inside = inside or at == start
        if not inside:
            continue
        yield line.rstrip()
        jump = re.match(r"0x([0-9a-f]+)", m[3]) if m[2].startswith("j") else None
        if jump:
            far = max(far, int(jump[1], 16))
        if m[2] == "ret" and at >= far:
            return

print("\n".join(body(open(sys.argv[2]), int(sys.argv[3], 16))))
```

`body` cannot see through a switch (`jmp [4*eax + TABLE]`), so a function can be
cut short. Read the table with `struct.unpack_from("<6I", data, offset(TABLE))`
and continue from the last line.

## Reading it

- `cdq; and edx, 3; add eax, edx; sar eax, 2` is integer division by 4. With
  `sub eax, edx; sar eax` it is division by 2.
- `imul` by `0x51eb851f` then `sar edx, 5` is division by 100. By `0x66666667`
  then `sar edx, 2` it is division by 10.
- `0x626440` returns a random integer from 0 to its argument minus 1, and
  `0x6263f0` a random fraction. Discarded calls just advance the seed.
- `0x439480` is map distance.
- Map width in the exe counts both staggered columns (100 for Standard).
  CivCraft stores half of that (50).

## Checking a result

- Match fields to `conquests.biq` with `scripts/civ3_biq_extract.py`. A field
  two places after a known one should hold the BIQ value two places later.
- For anything drawn, compare with the tiles stored in the scenario `.biq`
  files. They record the ground sprite, terrain and flags of every tile.
- Write down what is read directly, what is inferred and what was not checked.
  Nothing here observes the running game, and other versions may differ.

## Addresses already read

| Address | What it does |
| --- | --- |
| `0x4b8140` | Corruption or waste of one city |
| `0x573ab0` | A nation's optimal city number |
| `0x604540` | Map layers of one tile, in drawing order |
| `0x604a40` | Hills, mountains and volcanoes |
| `0x605230` | Rivers and floodplains |
| `0x605f50` | Irrigation |
| `0x606120` | Forest, jungle and marsh |
| `0x6068e0` | Buildings and villages |
| `0x606c10` | Craters, then pollution |
| `0x5fbb90` | Ground and water sprites |

## Coverage and repeat checks

See the [dated address inventory](civ3-rules-audit/exe-inventory.md)
for the reproducible scan and the [coverage review](civ3-rules-audit/coverage-review.md)
and [final routine readings](civ3-rules-audit/routine-review.md)
for the paired follow-ups. The address list above is a sample. The scanner
checks exact address mentions and resolves direct calls and pointer slots.
It cannot prove that a rule was researched or implemented.

For a new independent reading, assign the question, build and starting
addresses only. Skip both archive supplements, the coverage review, routine review, local
`round13-*.md`,
`*-a.md` and `*-b.md` reports and prior summaries until the reader has
recorded a conclusion. Then compare branch conditions, the actual caller
and the data written. Report agreement only for the part both traced.
