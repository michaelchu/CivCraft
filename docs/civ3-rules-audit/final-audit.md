# Civ III conversion audit, 2026-12-17

**Historical snapshot.** See the [follow-up](follow-up.md) for subsequent
implementation, resolved branches and remaining questions.

Reviewed `1f9e8e1a` against the [rules inventory](../CIV3_RULES_AUDIT.md),
topic notes, installed data and selected implementation paths. Three parallel
reviews covered AI and maps, combat and the world, and economy and politics.
This is a static review of existing evidence. No new executable readings,
campaign comparisons or visual tests were performed.

**The review labels are complete. Gameplay still differs.** All 354 IDs
are unique. 319 are built and 35 closed. Checked has 351 yes and three BIQ.
Confidence has 346 high and eight medium. The sole pending decision is
COM-17. GOV-09 is closed with an estimated threshold. The CivCraft column
often describes the starting point before a change. Use the code at the
reviewed revision to determine current behavior.

## Findings to address first

**Follow-up.** All four rows below describe the baseline. The implementation
now uses the actual resister count, the inclusive tourism chart, one
work-area multiplier before resource bonuses and the prior disorder flag.
Regression tests cover all four.

Paths below are relative to `crates/civcraft-sim/src/sim/` unless otherwise
specified. Examples are predictions from the code and evidence. Each can
serve as a regression test.

| Rule | Difference and evidence | Test to add |
| --- | --- | --- |
| [VIC-02 score](victory.md#score) | `finance/economy/city_mood.rs:32,119–123` takes resisters out of the labor force but returns zero angry citizens. `politics/score.rs:13–18,85–101` interprets that zero as the resister count and awards each one a content point. The helper test at line 357 supplies the missing count directly. | Exercise the city through `turn_score_parts`. Six people, two happy, one unhappy, one resisting, 12 territory and one future tech give 60 on Regent instead of 57. Deduct actual resisters in scoring and keep specialists worth one. |
| [WON-04 tourism](wonders.md#city-effects-won-01-to-04) | `finance/economy/ruleset.rs:740–749` follows the executable. Installed `Conquests/Text/Civilopedia.txt`, GCON_Tourist_Attraction lines 2170–76, takes precedence under the project policy. All seven exact boundary years differ. | At ages 1000, 1500, 1750, 1875, 2000, 2250 and 2500 the chart gives 2, 2, 4, 6, 8, 10, 12. Code gives 0, 4, 6, 8, 10, 12, 14. Test either side too. Changing these would follow the chart while departing from the executable. |
| [LAT-36 landing score](three-passes.md#strategy-and-diplomacy) | The [production readings](production-and-academy.md#demand-and-city-surroundings) identify bit 17 as coverage by any city's work area. `agents/airdrops.rs:55–89` omits doubling before adding resources. Helicopters share the scorer at `agents/helicopters.rs:42`. | Without a target city, an enemy road alone scores 9 outside and should score 18 inside a work area. Test overlapping areas once. Keep the separate empty-tile strategic resource question open. |
| [ENV-03 meltdown](environment.md#nuclear-plant-meltdown-env-03) | The original checks disorder before recalculating mood. `urban/cities/production.rs:575–576` and `military/nuclear.rs:332–338` check the new forecast. The risk is 10% in both. | Force a successful roll on entry to and exit from disorder. The old flag should expose the city on exit only. A continuously disordered city remains eligible. |

## Differences that need more evidence or design work

- **LAT-19 production.** Scoring separates primary and alternate records.
  Counts already merge some roles while orders are pending. A Rifleman
  contributes both offense and defense. See `agents/ships.rs:29–39,96–127`,
  `agents/city_choice/facts.rs:21–24,216–231,255–267` and
  `data/rulesets/civcraft/content/units.toml:241–250`. Only alternate ship
  roles have dedicated memory. Compare both orders through completion,
  upgrade and reload before changing saved identities. Automated non-workers
  stand in for active exploration. Multiple plant sales, income, site
  inputs and exact random order still need comparison. See the
  [production limits](production-and-academy.md#limits-of-the-check).
- **Deal expiry and blame.** `politics/diplomacy/deals.rs:475–480,542–549`
  cancels due payment bundles for classic AI and takes the first failed
  exporter for blame. [Stock renewal](three-passes.md#strategy-and-diplomacy) can
  retain an AI deal or rebuild peace without payments. Check one-way
  and two-way failures on turns 19 and 20, mixed peace, acceptance and
  who takes the reputation loss. Also trace treaty mask 4, protector
  exemptions, passage and relocation outside the declaration scan.
- **ENV-08 construction.** [Airfields and Outposts](environment.md#env-08-airfields-and-outposts)
  specify terrain scaling. `military/bases.rs:21` reaches
  `unit/action_rules.rs:684–707,766–768`. Only Fortress and Barricade
  get explicit scaling among bases. The other two use a fixed baseline
  of one in `crates/civcraft-rules/src/rules/engine_rules/extras.rs:120–123`.
  Compare a normal Worker building an Outpost on Hills (one versus two
  baseline turns) with flat land. Verify [special dispatch and first work tick](workers.md#work-costs-and-rates-wrk-01-and-wrk-02)
  before deciding actual completion turns.
- **ECO-50 and ECO-57 transfers.** `urban/cities.rs:287–294,503,755`
  can clear rail when a recipient lacks Steam Power. The observed stock
  setter only adds flags. Check other cleanup paths. Propaganda in
  `politics/diplomacy/espionage.rs:914` lacks the resentment reduction of
  capture and conversion. Verify the involuntary transfer flag before
  touching custom espionage. See [transfer evidence](coverage-review.md).
- **ENV-06 contact.** [First contact](environment.md#first-contact-env-06)
  deliberately runs on sight refresh and allows either side's view to
  prevent attacks before contact. Stock checks at turn opening and uses
  the human view in human–AI encounters. Test a passenger and an undetected
  submarine beside borders separately from ordinary visibility in
  `politics/diplomacy/contact.rs:80–107`.

## Estimates and unresolved branches

| Area | What remains uncertain or differs |
| --- | --- |
| [COM-17](production-and-academy.md#com-17-military-academy) and [GOV-09](governments.md) | Stock direct combat uses one sixth with or without the Academy. CivCraft uses one fourth with it (+4 instead of +3 at 18). The third consecutive turn of local disorder in Republic or Democracy triggers overthrow here. Neither number is specified by the Civilopedia. No matching local counter was found in the program. |
| [Economy and culture](three-passes.md#economy-units-and-map) | ECO-39 insolvency uses different draw timing. Unit selection, cyclic slot choice and sale divisor need checking. Zero national culture uses a floor of one pending confirmation of floating-point behavior. Anarchy output follows the Civilopedia, but human rate controls remain uncertain. |
| [Trade](trade.md), [diplomacy](diplomacy.md) and [wonders](wonders.md) | Blockades update immediately. Barbarian and Privateer handling, income used to price promises, city demands, random pricing and refusal triggers need checking. Iron Works also requires connections here. Free units wait for foreign occupants to leave. Great Wall citizen protection depends on its Walls effect. |
| [Combat and units](units.md) | LEA-04 leader placement at sea and defender counts, COM-55 interception order in alternate turn modes, nuclear cargo and Airfield exceptions, upgrade successor choice, cargo eligibility and retention of ship role need checks. CivCraft preserves upgraded unit identity and rejects incompatible cargo. |
| [Environment](environment.md) and [Workers](workers.md) | Confirm neutral territory cleanup, colony survival under lava, city immunity to unit disease, first work tick, specialized automation and interruption. Resource replacement sampling uses local deterministic hashes. |
| [Camps](camps.md) and [villages](villages.md) | Activity label mapping, blocked spawns, naval direction, timing and inferred exclusion of start sites remain uncertain. CivCraft excludes impassable land, uses city buildability for a leader check and picks tribe names locally. |
| [AI strategy](later-readings.md) | LAT-27 cautious Settler paths lack the step-away exception. LAT-38 omits a doubling flag whose relationship to LAT-36 is unknown. LAT-42 uses local power and snapshot timing. Check released defenders, individual structure guards, Worker tile valuation, ship landings, attacks at peace and AI nuclear use. Existing exploration reset checks do not validate destination weights in `agents/exploration.rs`. |
| [MAP-02 and MAP-03](later-readings.md) | Civ III generation omits hidden shields under hills and forests, distinct pines, snowcaps and river corner markers. Precision, polar reads, linked-start defaults and overlays need checking. `crates/civcraft-sim/src/sim.rs:798–817` supplies Warriors for defense and Warriors or Archers for attack at the first city. The exact unit types are provisional. |
| [Victory](victory.md) and [scenario settings](three-passes.md#installed-scenario-settings) | Starting seats approximate participant eligibility. Check simultaneous victories, score averaging precision, teams, multiplayer and scenario overrides separately. Base plague is off. Six of 29 installed scenarios enable it. |

The eight **medium-confidence** entries are ECO-26 rush price, ECO-39
insolvency, ECO-41 specialists and wonders, CUL-09 resistance after peace,
LEA-04 leader placement, LEA-22 Golden Age city tile, DIP-05 contact value
and LAT-20 spaceship launch. A medium rating alone does not establish a bug.

## Deliberate differences and validation limits

- Preserve the owner's custom espionage and vassals, Genesis default,
  optional `--map-generator civ3` and WrapX ocean rule. Compare the
  Conquests option when assessing map parity.
- [Source priority](../../AGENTS.md#gameplay-authority) explains choices
  including disorder revenue, pollution, Barricades, peace ending resistance,
  border thresholds, Age of Science, leader rushing, Golden Age city tiles,
  disease terrain and Sanitation, Outpost sight, Tundra planting, Anarchy,
  domination and explicit spaceship launch. Compare the source of each
  rule before reversing an intentional override.
- The [handoff](../CIV3_MATCH_HANDOFF.md#known-problems) lists prior failures
  in naval combat, air defense, siege, wartime upkeep and spaceship scenarios.
  They were not rerun here. They do not by themselves show a stock mismatch.
- Both installed BIQ fixture checks passed. The Rust suite passed 2,956
  tests with nine skipped. [Address coverage](exe-inventory.md) accounts
  for all 159 likely gameplay entry hooks in reports or docs. The scanner
  tags 636 catalogue rows as possible gameplay across all job types.
  Neither figure measures the number of gameplay rules in Conquests.
  [Early](archive-01-29.md) and [later](archive-30-42.md) archives retain
  historical questions. Prefer later paired results when they overlap.
