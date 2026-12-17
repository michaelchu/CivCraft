# Conquests address inventory, 2026-12-17

This measures **address citations**, not how much of Civ III has been converted.
The catalogue is a selection of sites useful to C3X. A rule may span many sites
or none in this catalogue. A mention may be incidental, and two mentions do
not establish independent readings. Use the [research guide](../CIV3_EXE_RESEARCH.md)
before promoting a lead to a rule.

## Baseline

The [scanner](../../scripts/civ3_exe_coverage.py) checks the guide's executable
hash and the local C3X catalogue hash. From the app checkout, run

```sh
python3 scripts/civ3_exe_coverage.py --rev f1a9a331 --summary
python3 scripts/civ3_exe_coverage.py --rev f1a9a331 > ../civ3-evidence/coverage.tsv
```

Keep the TSV local. It contains every CSV row with its line number, job,
Steam value, PE section, name, suggested relevance, matching paths and line
numbers, and separate target references where resolvable. Omit `--rev` to
read the working tree. The revision selects docs only. The 111 local Markdown
reports in `audit` through `audit42` exclude BRIEF, BUILD and SPEC files.
The baseline docs comprise the rules audit and 17 topic files. New
`archive-*` and `exe-*` supplements are excluded to avoid counting the
inventory itself. Neither the handoff nor AGENTS.md is in these counts.

Each cell counts CSV rows once per column. Matching accepts a complete
hex address with or without `0x`, case-insensitively, including leading zeros.
It does not infer range interiors, abbreviated endpoints, aliases, or names.
A six-digit number can also match by coincidence.

| Job | Rows | Report cites site | Doc cites site | Both | Target resolved | Target cited in either |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| define | 363 | 118 | 49 | 45 | — | — |
| inlead | 225 | 140 | 75 | 75 | — | — |
| repl call | 311 | 40 | 1 | 1 | 298 | 178 |
| repl vptr | 47 | 1 | 0 | 0 | 47 | 7 |
| repl vis | 31 | 0 | 0 | 0 | — | — |
| ext walup | 25 | 1 | 0 | 0 | — | — |
| ignore | 22 | — | — | — | — | — |
| Total | 1,024 | 300 | 125 | 121 | 345 | 185 |

The 22 ignored rows and 15 constants are excluded from citation matching.
The remaining 987 rows name 985 distinct addresses. Of these rows, 893 fall
in `.text`, 53 in `.rdata` and 41 in `.data`. A `define` can point inside
code or at a global. The scanner reads direct relative calls and 32-bit
virtual table entries from the original file. Their 345 targets collapse
to 150 distinct code addresses. Thirteen call sites lack the expected direct
call encoding and stay unresolved. A cited callee does not establish that
the calling condition was read.

Name filters suggest 636 gameplay candidates, 229 presentation or I/O sites
and 122 for manual review, including unnamed rows. UI routines can still
gate actions. Of the 636 candidates, 293 have an exact site citation in at
least one corpus. Counting a cited target as an additional lead raises this
to 438. For example, `audit10/report.md:12` names loading and transport
selection at `0x5d3df0` and `0x5d4d50`. That says little about unloading.

## Follow-up by entry point

Of 159 likely gameplay `inlead` entries, 139 have a baseline citation.
The other 20 are grouped below by research priority. The [first seven](coverage-review.md)
and [final thirteen](routine-review.md) now have independent readings.
Running the scanner without `--rev` leaves zero of these 159 without
an exact citation across the two corpora. The questions below reflect
the original triage. The example callers locate paths, without proving
behavior.

| Priority and question | Candidate entries | Example caller → entry |
| --- | --- | --- |
| 1. LAT-45. Which automated Worker orders use the simple job path, and how do they check water? | `0x4638c0`, `0x5fa040` | `0x464457` → `0x4638c0`. No direct call found to the second entry. |
| 1. LAT-53. What can a passenger do when the ship cannot enter land? | `0x5d4120` | `0x45c33e` → `0x5d4120` |
| 1. Diplomacy. Which offers appear and when are exports recorded or removed? | `0x518f00`, `0x56ad30`, `0x56ae10` | `0x50fd18` → `0x518f00`, `0x50cf72` → `0x56ad30`, `0x50d45b` → `0x56ae10` |
| 1. LAT-19. Does the wonder lookup distinguish work in progress from completion? | `0x543650` | `0x4b83e3` → `0x543650` |
| 2. When do trade connections and city yields refresh? | `0x5e13f0`, `0x58abd0`, `0x4b7e30` | `0x59f164` → `0x5e13f0` |
| 2. Which units go to the capital, accept mass upgrades or permit precision strikes? | `0x4510e0`, `0x576f90`, `0x5d23f0` | `0x4528e5` → `0x4510e0` |
| 2. How are worked tiles and improvement flags checked or set? | `0x4c2b20`, `0x5ef120`, `0x5ef0e0` | `0x4225cd` → `0x4c2b20` |
| 3. Separate scenario placement, telepads and selection from ordinary rules. | `0x5e2330`, `0x5e1140`, `0x5d28b0`, `0x5d50e0` | `0x499a76` → `0x5e2330` |

## Follow-up observations

These are static observations from the same build. Treat the individual
control-flow notes here as one reading. For paired checks of the first
seven entries see the [coverage review](coverage-review.md).

### The thirteen indirect calls

All thirteen remaining `repl call` addresses do contain calls. Two
(`0x5a63f8`, `0x5a686d`) read the pointer at `0x6821a8`. The other eleven
dispatch through a register. The table installed at `0x5e7fad` is
`0x68d274`. Reading its 32-bit entries gives the following *conditional*
destinations. Confirm the object's actual table at each call before
attributing the result to it. These targets are excluded from the direct
call totals above.

| Slot | Sites | Destination if this table is active |
| --- | --- | --- |
| +0x8c | `0x4ae509`, `0x4ae8aa`, `0x4ba00b`, `0x585df3`, `0x5c4ea9`, `0x5c7c32`, `0x5ce79a` | `0x5fa280` |
| +0xac | `0x4443d2`, `0x444585` | `0x5fa300` |
| +0xe0 | `0x4fd448` | `0x5e9810` |
| +0x128 | `0x5fd7be` | `0x5e9270` |

### Additional entry points

The paired results replace the initial observations in this inventory.

| Routines | Results |
| --- | --- |
| Six trade and city entries | [Network refresh, output, control and improvement sets](routine-review.md#trade-and-cities) |
| Three unit entries | [Princess transport, Upgrade All and precision strike](routine-review.md#unit-commands) |
| Four setup and selection entries | [Placement, reveal, telepads and selection](routine-review.md#setup-and-selection) |
