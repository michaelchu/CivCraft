# Scenario architecture

## Ownership

- **`crates/civcraft-scenarios/src/scenarios`** owns registered gameplay scenarios. `catalog.rs` combines the
  always-available `generated-ai` entry with the optional `definitions.rs` table.
  Each definition owns its setup composition, actions, observations and named checks.
- **`crates/civcraft-headless/src/headless`** (the runner) owns tracing, analytics, turn advancement and report
  output. Scenario code never advances a full turn itself.
- **`crates/civcraft-sim/src/sim`** owns rules, state, typed fixtures and read-only queries. It does not
  import the catalog or any scenario definition.
- **`src/client`** owns rendering, input and screenshot capture. UI review's simulation
  setup lives in `crates/civcraft-sim/src/sim/ui_review`.

## Lifecycle and definitions

`ScenarioRun` is the common lifecycle for scripted actions and normal-turn
observations. A script may request preparatory turns; the runner executes them inside
the action boundary, which keeps each scenario's version, checks and report provenance
stable.

Paired runtimes lend their comparison campaign through
`ScenarioRun::comparison_game`. The headless runner advances the live
comparison once per primary turn, including requested preparatory turns, before
calling the observer. An ended comparison stays stopped. Observers collect evidence
and may drain trace events; they never advance a campaign clock. `trait-campaign`
uses this path for its matched Rome/Korea comparison.

Runtimes may inject changed conditions through `before_turn`, called by the runner
before each ordinary turn. This hook does not run during preparatory action turns.

Every definition uses `Scenario::new(id, version, kind)`. `ScenarioKind` selects one
generated run, a deferred action script, or a prepared runtime, so actions and runtime
setup cannot both be configured. `Control` and `RuntimeWorld` are explicit enum values.
Report versions are independent per-scenario contracts, not constructor defaults.
A definition whose checks need a fixed window chains `.turns(n)`, which sets
`Scenario::default_turns`: the runner uses it when the caller gives no `--turns`,
so a plain `--scenario NAME` run (and `scripts/run-scenarios.sh`) is the intended one.
Scenario IDs, registration order, check names and versions are stable CLI and report
contracts; change them deliberately.

All definitions share one gate, `cfg(any(test, feature = "scenarios"))`, on
`scenarios::definitions`. The catalog, lifecycle and `generated-ai` remain available
without the `scenarios` feature.

## Fixtures and driving the simulation

- **`crates/civcraft-sim/src/sim/fixtures`** holds typed state preparation, split by domain (`world`, `cities`,
  `units`, `diplomacy`, `economy`, `research`, `readiness`); `fixtures.rs` owns only the
  builder lifecycle. Blank terrain presets are reusable fixtures. Fixed rosters,
  coordinates, research weights and funding arrangements live with the scenario that
  chooses them.
- **`sim::drive::Drive`** is the only way scenarios call state-mutating rule steps
  (import it explicitly). Keep the underlying `Simulation` methods `pub(in crate::sim)`
  and add a wrapper in `crates/civcraft-sim/src/sim/drive.rs` rather than widening them to `pub(crate)`.
  Read-only queries may stay `pub(crate)`. Prefer `Command` or a normal turn when a
  scenario can use one.

## Tests

There are two Rust test boundaries. Source-adjacent `tests` modules own unit tests
with private access (compiled only under `cfg(test)`, no registry or runner); the root
`tests/` directory owns executable/CLI contract tests.

- Shared simulation checks enter through `sim::tests::gameplay` (`crates/civcraft-sim/src/sim/tests/gameplay`).
- Subsystem helpers live beside each module's tests, usually in
  `tests/helpers.rs`.
- Setup helpers use fixture names; other test helpers use test names.
- Private RNG vectors, arithmetic, caches and list-order assertions stay as unit tests
  rather than becoming public scenario API.
- A unit test that merely calls an already registered scenario is redundant: the
  catalog test (`scripted_scenarios_pass_on_the_reference_campaign`) already runs every
  scripted scenario.

See [`HEADLESS_ANALYTICS.md`](HEADLESS_ANALYTICS.md) for running scenarios and reading
reports.

`settlement-ferry` is a normal-turn example: version 4 watches AI-selected ferry
and founder production, the crossing of that exact founder, and island founding
within 80 turns. Use `--scenario settlement-ferry --seed 42 --turns 80`.

CI builds `civcraft` with `--no-default-features --features desktop-audio` to keep
the desktop build working without the scenario catalog, fixtures or `Drive`.
Default feature selection is unchanged.

`ai-paradrops` version 3 is another normal-turn workflow: run it for two turns.
It checks that Paratroopers come down on the enemy's road and irrigation, on
land they have never explored, and that the home guard stays, with no
combat-dependent outcome. The broad `Drive::run_ai_player` wrapper is removed;
focused landing-rule checks retain private access in the aviation and airdrop
unit tests.

## Scripted-rule audit

Full workflows use normal turns, including `ai-paradrops` and the paired
`trait-campaign`. The remaining seventeen `Actions` definitions control individual
rule inputs or transitions. They retain `Drive` where they need a rule result or
an explicit phase boundary, rather than scheduling an AI player's activities.

| Definitions | Controlled contract |
| --- | --- |
| `combat-matrix` | Movement-triggered combat results under terrain and city-defense variants. |
| `city-healing` | Unit restoration with and without the relevant healing improvement. |
| `culture-history`, `lifecycle-history`, `research-history` | History/provenance for explicit production, capture, loss, research, treaty and upkeep operations. |
| `culture-borders`, `culture-wonder-capture`, `culture-empire-victory` | Culture milestones claim territory; wonder sources age and follow their original builder through capture and recapture; distributed empire culture wins at the normal turn boundary. |
| `culture-border-growth` | Nine normal turns of culture-only borders: a lone capital grows 9, 21, 45, 77 and 117 tiles at the 10/100/1,000/10,000 thresholds (staged culture, one Palace point from each), while two borders meet under the Civ III contest: the nearer city owns a tile, and culture decides only the equidistant one. Run with `--turns 9`; seeds 42, 7 and 99. |
| `border-contests` | Six normal turns of border contests, each a separate case: the nearer city owns a tile whatever the sizes (size 12 against size 1); culture decides an equidistant tile and flips it as culture is staged (turns 3 and 5); equal culture goes to the older city (human-founded and AI-founded); three civilizations meet at one junction; two cities two steps apart keep their own tiles. Every turn it re-derives the whole map's ownership from the rule and compares. Run with `--turns 6`; seeds 42, 7 and 99. |
| `border-land-claims` | Two turns of what a border may claim: a coastal city holds land and sea, an island city's fat X is all ocean, tiles the owner has not seen are claimed and revealed, a border wraps across the map seam, and a polar border is clipped. Run with `--turns 2`. |
| `border-city-loss` | Seven turns: on turn 3 one city of a shared-border pair is destroyed (its tiles are released and the other city inherits the middle tile) and another is captured (it falls back to its nine-tile square under fresh culture, and its tiles change owner). Run with `--turns 7`. |
| `lost-cities` | A rival marches into three of our cities out of sight: the one it keeps is drawn as the rival's, the ones it burns or destroys leave only ruins. |
| `great-leader` | Leader consumption and completion of a selected city improvement. |
| `shared-strategy`, `wartime-funding` | Shared policy weights and upkeep/reserve constraints under changed inputs. |
| `proactive-trade`, `peaceful-first-contact` | Atomic diplomatic choices, valuation and first-contact rules. |

`government-review` (`--turns 80`, seeds 42, 7 and 99) starts India at peace in
Monarchy with The Republic known. It checks that one revolution takes it through
anarchy to the Republic, which scores higher, and that it stays there.

`diplomacy-parity` is a runtime with focused actions for troops sent home by
peace and atomic technology transfer. It requests a preparatory turn from the runner to check a
real begin-phase war declaration. It does not sequence internal AI activities.
The changing-condition runtimes below use narrow `Drive` steps to inject city
loss or move fixture defenders before a normal turn. Every remaining `Drive`
method has a scenario caller; the whole-player AI convenience wrapper is compiled
only for private unit tests.

## AI response to changing conditions

| Scenario | Seed | Turns | What it checks |
| --- | --- | --- | --- |
| `wartime-upkeep-shock` | 42 | 25 | Removes a revenue city on turn 5 while war is active. Checks the income drop and ensuing deficit, the frontier garrison, and that the science rate falls to the floor for one enemy (30%, LAT-25) and stays there while the nation runs a loss. Forced upkeep losses are reported, not required to be absent. |
| `space-industrial-loss` | 83 | 150 | Removes the highest-output eligible non-capital city building a spaceship part once at least five of the ten parts exist. Checks a surviving city takes on the interrupted part and that the contender itself wins the space race with the frontier still guarded (war at victory is recorded, not required). Both nations start without Space Flight and Superconductor. |
| `naval-second-wave` | 42 | 50 | After the first capture, leaves one unit in the captured port and adds reserves on the home shore and an enemy counterattack on the far shore. Tracks the original reserves across the water and checks that the counterattack is beaten. |

The runtime scenarios apply fixture changes before the next full turn. In a
paired run the runner advances both campaigns. Read the comparison under
`run.scenario.observations` and individual results under `run.scenario.checks`.

## Sonata Director at sea

These normal-turn cases seat `sonata-director` as Rome, a non-Seafaring
civilization, except for the Portuguese Carrack test. Egypt stays passive.
Each run uses a prepared map and checks actual units and cities.
Use seed 42 with the registered turn count. The existing invasion, convoy
and withdrawal cases also accept Director through a seat override.

```sh
cargo run --offline --release --bin headless_sim -- \
  --scenario director-colony --seed 42 --report /tmp/director-colony.json
cargo run --offline --release --bin headless_sim -- \
  --scenario sonata-sea-escort --seat-agent 1=sonata-director \
  --seed 42 --report /tmp/director-escort.json
```

| Scenario | Turns | What must happen |
| --- | ---: | --- |
| `director-colony` | 35 | Starting without a ship or Settler, Rome sends a founder with a guard, keeps the port defended and holds a new city on the fertile, empty island. The same guard reaches that city. |
| `director-colony-divert` | 15 | Egypt claims the island while the party is at sea. The original founder and guard return to safety without trespassing, starting a war or boarding again. |
| `director-colony-escape` | 10 | A hostile Frigate appears near a loaded Galley. Rome retreats on the first response and unloads the original Settler and guard at home. |
| `director-colony-lost-port` | 12 | Egypt claims the destination and Rome loses its only port while the expedition is at sea. The same founder and guard return to the home island while its sole remaining city is inland. |
| `director-colony-retarget` | 18 | Given a second viable island after the claim, the same expedition changes course and founds a guarded city there without first going home. |
| `director-colony-poor` | 10 | Given a Galley, a Settler and a choice between domestic land and a desert islet, Rome uses that founder at home. |
| `director-sea-explore` | 6 | An isolated Rome sails its Galley to chart unknown tiles while staying on safe water. |
| `director-intercept` | 1 | A Frigate in port damages or sinks a hostile Galley on the adjacent Coast and survives. |
| `director-overseas-build` | 20 | Rome completes a transport at peace when it has a strong land force and a known rival port across a charted channel. |
| `director-first-transport` | 45 | With ready troops and limited free support, Director must build the first transport, sail, land and take the target in the original `sonata-sea-invasion` setup. |
| `director-second-wave` | 25 | Rome captures the rival port and holds it as two Egyptian Swordsmen appear nearby. A reserve still at home at capture crosses later and reinforces that city while the home port stays defended. |
| `director-siege-relief` | 20 | Egypt reinforces the port after the initial landing. A fresh reserve from a third Galley must reach the landing party before capture while the original fleet stays offshore and the home port remains guarded. |
| `director-mixed-muster` | 8 | With Astronomy and no ocean safety for its Curragh, Portugal brings a Carrack across deep water alone. Both ships then sail together and deliver a Swordsman along the coast. |
| `director-foothold` | 12 | Rome already has a friendly port on the enemy island. At least two original home reserves must cross as cargo, disembark there and leave the embarkation port defended. |
| `director-ferry-recall` | 8 | The receiving port disappears while the ferry is at sea. All the original passengers must reach friendly home cities and disembark. |
| `director-isolated-front` | 4 | Ocean blocks the crossing. A viable local workshop must start an attacker for the front while the three unreachable home cities avoid offensive orders. |

The observations report the party's positions, ship and city identifiers or
discoveries as applicable. These fixtures measure specific decisions under
controlled conditions. They cannot estimate how frequently an opportunity
arises on a generated archipelago.

## Desktop release feature footprint

Measured at commit `227332b84e946f8bc58fd9159c9d8413b530c51c` on Linux x86_64
(glibc 2.41), using `rustc 1.100.0 (0ef1bc386 2026-11-09)`. Both builds use the
repository's release profile: optimization level 3, ThinLTO and one codegen unit.
The only feature difference is `scenarios`.

| Measurement | `desktop-audio` | `desktop-audio,scenarios` | Difference |
| --- | ---: | ---: | ---: |
| Unstripped ELF bytes | 10,370,104 | 10,363,696 | -6,408 |
| Stripped ELF bytes | 9,012,800 | 9,005,952 | -6,848 |
| `.text` bytes | 6,717,800 | 6,710,968 | -6,832 |
| `.rodata` bytes | 1,203,982 | 1,203,982 | 0 |
| Defined scenario symbols | 0 | 0 | 0 |
| Defined `Drive` symbols | 0 | 0 | 0 |

The scenario-enabled binary is 0.062% smaller before stripping and 0.076% smaller
after stripping. Neither binary retains symbols under `civcraft::scenarios::` or
`civcraft::sim::drive::`. This measured difference does not justify changing the
default features. Keep the desktop-only CI build to verify the feature boundary;
these size results describe this revision, platform and toolchain.

To reproduce with GNU binutils installed, build both variants from the same clean
revision and preserve each executable before building the next:

```sh
cargo build --locked --offline --release --no-default-features \
  --features desktop-audio --bin civcraft
cp target/release/civcraft /tmp/civcraft-desktop-only
cargo build --locked --offline --release --no-default-features \
  --features desktop-audio,scenarios --bin civcraft
cp target/release/civcraft /tmp/civcraft-with-scenarios

for binary in /tmp/civcraft-desktop-only /tmp/civcraft-with-scenarios; do
  cp "$binary" "$binary.stripped"
  strip --strip-unneeded "$binary.stripped"
  wc -c "$binary" "$binary.stripped"
  size -A "$binary"
  nm --defined-only --demangle "$binary" \
    | rg 'civcraft::(scenarios|sim::drive)::' || true
done
```

### Vassal states

`vassal-capitulation` and `vassal-voluntary` prepare a threatened AI, its
prospective protector and an independent third nation through `WorldBuilder`.
Traced actions run the existing AI proposal and player acceptance command
paths; a normal turn then checks that AI planning and treaty expiry preserve
the agreement. Run each for one turn.


The all-AI vassal runtimes start with independent nations in slots 1 and 2.
They form agreements entirely through ordinary turns; slot 0 is a separate AI.
Run `ai-vassal-capitulation` and `ai-vassal-voluntary` for two turns each,
`ai-vassal-war-peace` for 60, and `ai-vassal-independence` for three.
The latter two inject a prepared war plan or the loss of two remote cities
through `before_turn`, then observe the AI's response. They never invoke
submission, acceptance, war declaration, peace negotiation or independence rule
steps directly. Inspect their scenario observations and `diplomacy.transition`
events for the matching AI participants, actual acceptance, group pact changes
and `protection_failed` departure. These controlled island fixtures establish
behavior under explicit conditions, rather than campaign-wide frequency or balance.
