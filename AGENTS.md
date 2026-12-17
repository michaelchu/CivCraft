# CivCraft agent guidance

See [Architecture](docs/ARCHITECTURE.md) for entry points, crate ownership,
allowed simulation interfaces and focused layering tests.

## Gameplay authority

Use this order when evaluating gameplay evidence, following the
[owner's handoff](docs/CIV3_MATCH_HANDOFF.md).

1. **Current owner decisions.** Preserve explicitly retained custom systems
   such as espionage and vassals. The standing decision to follow
   definite Conquests evidence supersedes older conflicting gameplay choices.
   Identify any decision a change replaces.
2. **Conquests Civilopedia.** An explicit rule takes precedence over observed
   program behavior. The approved CivFanatics Civilopedia mirror has the
   same weight for values it states. Cite the entry or mirror page.
3. **Installed BIQ data.** Use `conquests.biq` for stock values, flags and
   records, or the applicable scenario BIQ for scenario overrides. Verify
   extracted fixtures against the source. Cite the file, record and field.
4. **Original executable.** For a rule supported only by the program, two
   agents must independently reach the same conclusion without seeing each
   other's findings. Record the version, relevant locations and a worked
   example. Follow the [research guide](docs/CIV3_EXE_RESEARCH.md).
5. **Official manuals and patch notes.** Check the edition and release.
6. **C3X.** Treat function names and field labels as clues to verify.
   Two readers relying on the same annotation alone do not confirm a rule.
7. **CivFanatics experiments, forum posts and community wikis.** Distinguish
   community interpretations from the approved Civilopedia mirror.
8. **OpenCiv3.** Use as a comparison implementation.
9. **Freeciv.** Use the pinned `reference/freeciv` and its `civ2civ3` ruleset
   to explain inherited behavior.
10. **Project assumptions.** Label estimates as provisional.

Sources 5–10 can guide investigation. They cannot establish a definite
Conquests rule on their own. Apply the highest-ranked evidence that
explicitly answers the question. If the evidence is ambiguous or an
unresolved conflict remains, preserve current behavior and record why in
the [rules audit](docs/CIV3_RULES_AUDIT.md). Follow its independent review
and test requirements. The standing decision covers definite matches
without another approval request for each rule.

Civ III content (identities, catalogs) and artwork remain Civ III-sourced.
Use [`docs/FREECIV_GAMEPLAY_PORT_PLAN.md`](docs/FREECIV_GAMEPLAY_PORT_PLAN.md)
and the pinned checkout under `reference/freeciv` for Freeciv comparisons.
`conquests.biq` is PKWare DCL-compressed; decompress it (the `blast`/explode
algorithm) before reading its sections.

### Recorded exception: Great Leaders (Civ III)

Leader creation and use follow Civ III, as an explicit project-owner decision:
an elite land unit's kill can create a Great Leader, which can then complete a
city's current improvement or Small Wonder (or form an Army). This is not a
Freeciv mechanic, and the Leader is not a `GameLoss` unit. The design is in
[`docs/superpowers/specs/2026-11-17-great-leader-design.md`](docs/superpowers/specs/2026-11-17-great-leader-design.md);
the odds are community-documented for Civ III patch 1.29f and live in
`settlements()` in `crates/civcraft-rules/src/rules/native/settlements.rs`. On 2026-11-20 the owner also
authorized consuming a Great Leader in an owned city to form an Army, with one
Army per four owned cities. On 2026-12-12 the owner reversed the earlier
preference that cities cannot produce Armies: a city with the Military Academy
small wonder (BIQ flag `buildArmiesWithoutLeader`) can build and queue an empty
Army without a Leader (`army_city_access` in `urban/buildings.rs`). No other
city can, and the same one-Army-per-four-owned-cities cap (`army_cap_open`)
limits Leader formation and production, rechecked when the build completes.
The AI does not queue Armies (it never builds one on its own).
The Pentagon requires three living owned Armies; it has no artificial era gate.
Army combat uses loaded land combat troops, a combined hitpoint pool, and
member-specific attack/defense through the existing combat modifiers. Loaded
members stay in formation; defeat destroys the whole Army. The Pentagon adds
a fourth slot to its owner's Armies. The slowest member plus one sets movement;
healing, bombardment, presentation and saves preserve the member health pool.
Combat playback shows each selected member's own sprite, health and ordinary
battle clips/sounds. The carrier remains the map anchor; victory plays only
when the complete battle ends.
A Scientific Leader is the same `Leader` unit with `Unit::scientific` set. He
cannot form an Army, and only he finishes a Great Wonder.

On 2026-12-15 the owner chose to match Civ III (LEA-02 to LEA-19 in
[`docs/CIV3_RULES_AUDIT.md`](docs/CIV3_RULES_AUDIT.md)). This replaces three
earlier decisions: the rule that the loser needs half the winner's strength, the
separate limit of one Scientific Leader, and his birth in another city when the
nation has no capital.

- **Military Leader.** The loser's strength does not matter. A living Leader of
  either kind stops a new one. After an attack he appears on the loser's tile if
  the loser was the last unit there able to defend it, otherwise on the winner's
  tile. If enemies still hold that tile after the battle he joins the winner, and
  none appears at sea; those two rules are ours.
- **Scientific Leader.** A nation's research of a technology first in the world
  (trade, theft and free advances never count) gives 3%, or 5% with the
  Scientific trait. He appears in the capital, and without one there is none.
  There is no limit.
- **Names** come from the nation's own lists in `civilizations.toml` (from the
  BIQ), in order, starting again at the end (`next_leader_name`). A blank entry
  leaves him "Leader".
- **Rushing.** Either Leader finishes an improvement, Small Wonder or spaceship
  part. A Military Leader is refused a Great Wonder for everyone: the Civilopedia
  outranks the program, whose computer players ignore it.
- **Age of Science** (`science/age_of_science.rs`). A Scientific Leader in the
  capital is spent for 20 turns in which the nation's research is 25% higher,
  rounded down once on the total. A city shows its own science with the same
  bonus. Only one runs at a time, and a later Leader can start another. The
  capital and the 20 turns follow the Civilopedia over the program. A computer
  starts one only when no city has an order for him (LAT-35). Agents use
  `Command::StartAgeOfScience` and `SeatView::can_start_age_of_science`.
- **Heroic Epic and Military Academy** need the nation to have won a battle with
  an Army, attacking or defending, barbarians included (`OwnerArmyVictory`).
- **Army on a ship.** It takes one slot and one more for each member, all of
  which must be free. Nothing joins an Army aboard. `cargo_count` is the one
  count of slots. A ship overfull in an older save still unloads.

What a nation's Leaders and Armies have done is `Player::leadership`.

Keep the existing AI preference for rushing buildings. Validate with
`leader-army`, `army-combat`, `great-leader`, and the source-adjacent Army tests. Keep other
mechanics on the authority order above.

### Recorded exception: core culture (Civ III Conquests)

The owner authorized a Civ III Conquests culture model on 2026-11-19. Culture
is a core CivCraft strategy and victory path, not a selectable victory flag.
Use cumulative city culture, the audited `culture_per_turn` values in native
building data, a per-building age bonus after 1,000 campaign years, threshold-
based city border growth, and both single-city and empire-wide cultural
victories. Captured buildings produce no culture for an occupier. There are no
C2C3 `Tile_Claimable` restrictions and no `[borders]` ruleset settings, and city
size, Freeciv border strength and incumbent retention do not apply. CivCraft
topology remains the adapter. The design is in
`docs/superpowers/specs/2026-11-19-culture-core-design.md`; the next entry
replaces it where they differ.

On 2026-12-15 the owner chose to match what the Conquests program does with
culture, borders, captured cities and resistance
(`docs/civ3-rules-audit/culture.md`, rows CUL-01 to CUL-28). This replaces the
earlier border sizes of 45, 77 and 117 tiles, contests by exact distance, borders
over any sea, the age bonus lost on recapture, the 10% building loss, deferred
flipping, and the line that asked for a warning before a flip: the original gives
none, so do not add one.

- Borders (`environment/borders.rs`, `MapWrap::border_band`): levels hold 9, 21,
  37, 61, 89 and 137 tiles, the last from 20,000 culture (the Civilopedia's
  number; the program has 100,000). A tile goes to the city that reaches it in
  the lowest level, then by more city culture, the older city, more national
  culture, and the lower nation number. Ocean is claimed only within the first 21
  tiles. An unclaimed tile other than Ocean between two tiles of one nation on
  opposite edges joins it.
- Culture (`urban/culture.rs`): a building keeps its age through capture and
  doubles for its builder after 1,000 years. An obsolete building gives none,
  except a great wonder. No culture in Anarchy, nor under Fascism in a city with
  fewer than 51% of its own people; mobilization halves each building, rounded
  up. A city that changes hands remembers what each nation earned in it.
- Flipping (`urban/conversion.rs`): a city's turn starts with a roll for each
  other nation, from its citizens, resisters and tiles there, the two cultures,
  disorder, celebration, the garrison and the distance to both capitals. A
  capital never flips. A new or traded city is safe for 10 turns, a conquered one
  for 1. The garrison is lost, and the new owner gets one defender. The person at
  the screen is asked; every other seat follows the original's rule.
  `GameRules::cultural_conversions` (a new-game checkbox) turns it off; imagined
  games and staged scenarios play without it.
- Opinion (`rules/native/culture.rs`): the `CULT` rows give resistance and
  propaganda chances by culture ratio. A culture of 0 counts as 1.
- Resistance (`military/resistance.rs`): only citizens of a nation at war with
  the captor, and with a city left, resist. Every land unit that can fight has one
  try a turn at one resister, whatever its strength; peace ends it.
- Assimilation (`urban/citizens.rs`): foreign citizens taken with a city may
  change nationality once they have lived longer under the new owner than before,
  if it has more culture. This replaces the flat 5% roll.
- Capture: see "City capture" and "Barbarians sack cities" below.

The `culture-wide-vs-tall` release scenario (run with `--turns 40`, seeds 42, 7
and 99; a shorter run fails) guards against city-spam snowballing: a 12-city and
a 4-city nation with identical Temple and Library per city must not diverge
superlinearly, stay orderly, and take no forced upkeep losses (sold buildings or
disbanded units). A heavier set with Colosseums and Cathedrals is not affordable
in the early economy: both nations sell buildings from about turn 12, so building
upkeep is the practical limit on wide culture play. Headless reports include per-civilization `culture` and
`culture_per_turn`.

### Recorded exception: custom espionage

The owner confirmed on 2026-11-18 that the existing custom espionage system is
intentional and must be preserved. Its player-to-player embassy/Spy assets,
who may run a mission, what it needs and does, and AI use remain in
`crates/civcraft-sim/src/sim/politics/diplomacy/espionage.rs`.
The owner chose on 2026-12-16 to take mission prices and success odds from Civ III
(LAT-44, `docs/civ3-rules-audit/later-readings.md`). This replaces our risk prices
on every mission and the 2026-11-18 charge for a city's buildings in the price of
propaganda. The propaganda chance was already Civ III's (2026-12-15), the veteran
Spy, Courthouse and Palace terms included.
Other diplomatic treaties, map/city clauses and war mechanics still follow
Freeciv, except for first contact, the treaty ladder and AI policy below. Do not replace custom espionage with
Freeciv Diplomat/Spy units as part of diplomacy parity work.

### Recorded exception: peaceful first contact (Civ III-style)

The owner requested on 2026-11-18 that regular civilizations meet at Peace,
rather than automatic War. Apply this equally to human
and AI nations; a common ally is not required. First contact does not grant an
alliance, embassy or shared vision. Barbarians and other `No_Diplomacy` players remain
hostile. Preserve established relationships when contact is refreshed or a
campaign is loaded; do not reset an existing war to peace.

First contact follows the Civ III program (ENV-06, 2026-12-16). A nation meets
another as soon as it sees one of its units, or has a unit in or beside its
territory (`make_contact_on_sight`, run by each visibility refresh). Seeing a city
alone is not enough, which replaces that part of the owner's 2026-12-09 decision.
Units aboard a transport, units that hide their nationality and undetected
submarines do not count. Without contact a nation counts as at war, so Artillery,
Bombers and the Bombard command could strike a nation they had not met without a
declaration. Covered by `seeing_a_unit_two_tiles_away_makes_first_contact_at_peace`,
`a_unit_beside_foreign_land_makes_contact_and_a_city_in_sight_does_not` and
`ranged_units_cannot_strike_a_nation_they_could_not_have_met`.

### Recorded exception: Civ III treaty ladder

The owner decided on 2026-12-09 to remove Freeciv's Ceasefire and Armistice
states, which Civ III does not have (Conquests `diplomacy.txt` `#AGREEMENTS`
lists a Peace Treaty and no ceasefire). Pacts are War and Peace, and neither
runs out: there is no treaty timer.

The owner decided on 2026-12-09 to remove Freeciv's standing Alliance pact as
well. Civ III's Military Alliance is an agreement to "declare war on a
despised third party" (Conquests Civilopedia `GCON_Agreements`), not a state
between two civilizations. `allied(a, b)` means a running alliance deal
between them; it grants no shared vision, stacking, city entry, refuelling or
transport. Only a civilization's own units share its tiles and cities (and a
vassal group's, through `military_access`).

- A Peace Treaty ends a war at once and moves nobody (LAT-08). Any unit may enter
  foreign land in peace (LAT-07); only foreign units and cities block it.
- **Border demands** (`politics/diplomacy/borders.rs`). A person and a computer
  count each other's visible units on their land without Right of Passage. From
  512 points the owner may demand that they leave or it is war. Units that leave
  go to the best free tile. Two computers never do this. Worked examples are in
  `docs/civ3-rules-audit/later-readings.md`. War, peace and a signed Right of
  Passage clear the count.
- Restarting a war is always a declaration, and the attacked nation remembers it.
- There is no Senate (owner-confirmed 2026-12-09; the Conquests Civilopedia
  has none). Any government may declare war or cancel a treaty; Republic and
  Democracy pay for it in war weariness and reputation instead. Freeciv's
  `Has_Senate` effect and its AI revolution past the Senate are removed.
- The `Armistice` and `Cease-fire` diplomatic relations and their
  treaty-length effects are removed from the engine rules.

### Recorded exception: proactive diplomacy policy

The owner authorized diplomacy AI to depart from Freeciv policy on 2026-11-18.
Economic trade may consider peaceful nonallies and must not filter out an ally
as a potential war target. Technology purchases, sales and swaps use a shared
valuation for proposing and accepting offers, incorporating verified Conquests
traits, research priorities, treasury reserves and military/victory export risk.
Policy parameters and trait interests live in
`default_diplomacy()` in `crates/civcraft-rules/src/rules/policies.rs`. Treaty legality, atomic execution,
technology prerequisites/transfer and the custom espionage system remain under
their existing rules. Preserve deterministic decisions, bounded searches and
human approval of incoming offers. Do not infer missing civ traits from names.

The same owner-authorized AI policy now includes shared strategic priorities
across trade and tax reserves.
Weights live in `default_strategy()` in `crates/civcraft-rules/src/rules/policies.rs`; technology interests remain shared in
`default_diplomacy()` in `crates/civcraft-rules/src/rules/policies.rs`. Preserve advisor legality,
emergency defense and ally obligations. Economic recovery may postpone optional
wars, and an actual space program can favor science; traits are preferences,
not guaranteed victory routes or mechanical bonuses. Read each civilization's
`strategy` observation and lean posture changes before escalating to verbose
financial inputs. Validate policy changes with `shared-strategy` and
`proactive-trade` release scenarios.

Computer nations set their rates as Conquests does (LAT-25); neither `StrategyCatalog`
nor a wanted purchase enters. `StrategyCatalog` still owns the upkeep buffer that trade
protects. City orders, hurrying and unit upgrades do not read it: they follow Conquests
(LAT-19, LAT-23). Validate with the `wartime-funding` release scenario. Inspect
`economy.funding_decision` and `economy.upkeep_shortfall` evidence: a nonnegative
treasury alone does not prove that no forced sale, disband or debt writeoff occurred.
Lean output retains rate and target changes and every actual upkeep loss; use verbose
mode when exact per-turn inputs are needed.

As in Civ III (`script.txt` `#CONFIRMDIPLOMACY`), an AI proposal first asks the
human whether to grant an audience. Turning it away drops the proposal and costs
nothing.
After a leader has raised anything with a person it stays silent for 32 turns, however
the person answered (DIP-06, replacing the 12 turns of 2026-12-11).
Needs-based negotiation extends that AI policy to bounded allied gold assistance,
and useful map exchanges/purchases. Aid uses the recipient AI's own
verified operating/urgent-defense shortfall, preserves the donor's reserves and
does not fund speculative preparation. Maps are valued for newly revealed area;
shared vision retains alliance and leakage safeguards. Proposals and acceptance share values;
incoming human offers still require approval. There is no open-borders clause.
Validate with the `diplomatic-aid` and `diplomatic-maps`
release scenarios (one normal turn each). Inspect `diplomacy.negotiation_decisions`
and `diplomacy.recent_negotiation_decisions`, then actual acceptance events.
Repeated unmet decisions compact in lean mode and remain complete in verbose.

### Attitude and reputation (DIP-06, 2026-12-16)

A nation keeps 19 counts of what each other nation did to it
(`politics/diplomacy/record.rs`, types in `state/deeds.rs`), which fade each turn.
`politics/diplomacy/attitude.rs` turns them and the present state into a score when
asked, lower being friendlier, and into Gracious, Polite, Cautious, Annoyed or Furious.
Rules and examples are in `docs/civ3-rules-audit/diplomacy.md`.

- People's records are kept and fade too. Agent seats read the word through their API.
- Only the wronged nation holds a broken deal; others hear of it from it while in contact.
- `worth.rs` holds the price of goods, the values of pacts, passage, alliances, embargoes
  and war targets, and what a bad name costs. Computers offer those who broke such a
  treaty none.
- `agreements.rs`: computers settle peace, passage, pacts, alliances and embargoes among
  themselves by chance. `demands.rs`: demands of people, giving in, and war for an
  affront. Neither peace nor war comes within 8 turns of the last change, or more after
  repeated declarations.
- Computers use nuclear weapons only on those they hate most or who have used them.
- Espionage and vassals use the nearest word: Polite or better is friendly,
  Annoyed or worse hostile.

This replaces trust and its drift, the memory of commerce, loyalty and grievance
(2026-11-18), the grievance for a refused audience (2026-12-10) and Freeciv's
incidents and provocations. Kept as ours: trade in goods and aid between computers,
and when they spy.

### How computers start wars and make peace (LAT-42, LAT-43, 2026-12-16)

Rules and examples are in `docs/civ3-rules-audit/later-readings.md`.

- `agents/war_planning.rs`: once a turn a row of rolls decides whether a nation plans a war,
  on the nation worth most (`AiMemory::war_plans`). Nobody is told, and only war between the
  two ends a plan. Its land units then treat that nation as an enemy; the first to attack
  or enter a city there declares war (`open_planned_war`). So does a nuclear strike.
- `politics/diplomacy/worth.rs` doubles the war score before discounts for
  a human leader strictly above twice the runner-up's power (0x43b211).
  Use the [interturn power snapshot](docs/civ3-rules-audit/power-and-renewal.md#lat-42-power)
  for rankings, with lower slots ahead on ties.
- `politics/diplomacy/peace.rs`: what peace is worth to each side. A computer asks a person who
  wants it more for the difference in Workers, an advance and gold, and never pays for peace.
  Early in a war it refuses to talk unless badly hurt (`willing_to_talk`).
- Vassals are ours: they plan no wars.

This replaces our warning and countdown, the muster before a war, the limit on wars and
our own price of peace.

### Recorded exception: Civ III treaty clauses and espionage unlock

The owner asked on 2026-12-07 for the Civ III clauses the diplomacy screen
lacked. They live in `crates/civcraft-sim/src/sim/politics/diplomacy/clauses.rs` (validation,
execution; values are in `worth.rs`) and `crates/civcraft-sim/src/sim/politics/diplomacy/deals.rs`.
[Counteroffers](docs/civ3-rules-audit/targets-counters-and-turns.md#counteroffers)
work in both directions. Use the [negotiation table](docs/civ3-rules-audit/routes-prices-and-timers.md#diplomatic-valuations)
for human proposals and keep proactive computer policy separate.
Preserve the victim in [reputation refusals](docs/civ3-rules-audit/movement-refusals-and-sync.md#diplomatic-refusals). Recheck an unchanged quote against current terms
before accepting it. Editing requires an ordinary proposal. Peace-only
renewal offers accept or reject. Computer pairs review trades during the
interturn before the power snapshot.
Right of Passage, Mutual Protection and Trade Embargo are ongoing: they ride
the per-turn `Deal` record, so they last at least `DEAL_TURNS`, end in war and
are cancelled on the Active list.

- **Who may agree** (owner-confirmed 2026-12-09, Conquests Civilopedia
  `GCON_Agreements` and `GCON_Embassies`): passage, protection, embargo,
  alliance and contact clauses need an embassy held by either side.
  Either party may supply Writing for alliances, Map Making for passage,
  Nationalism for protection and embargoes, Printing Press for contacts
  and Navigation for maps. One partner must already be at war with the
  alliance target. Evaluate advances before accepting the deal.
  Value ordinary per-turn gold at 18 times the payable amount (DIP-03).
- **Technology value** (DIP-07, VIL-04). Trades and villages use the
  buyer's Conquests valuation, including unlocks, optional status, known
  contacts and stored research. Custom bargaining and danger checks remain.
- **Resource price** (DIP-11/12). Use the buyer's valuation both ways,
  including exchanges for immediate gold. Include world scarcity, extra
  Marketplace faces from a new luxury, and known strategic uses by era.
  The AI can complete a per-turn price with a lump sum.
- **Map price** (DIP-10). Value new water at one point, land at four
  (twelve for exclusive land sold to humans), accurate overlay updates at
  two. Divide by sixteen with minimum one for nonzero value. Count a
  combined World and Territory offer only once.
- **Worker price** (DIP-09). Combine both parties' shield valuations.
  Foreign Workers count at 150 percent. Native Workers can be discounted
  under fiscal pressure. Multiply by four when the computer sells.
- **First production** (AI-02). Undefended new cities select the cheapest
  buildable defense or offense unit, favoring defense on ties. With one
  defender use this only for small peaceful starts with surplus shields,
  as detailed in `docs/civ3-rules-audit/ai-map.md`.
- **City price** (DIP-08). Add both parties' valuations based on size,
  nationality, strategic and luxury deposits, active Great Wonders and
  the evaluator's optimal city count.
- **Right of Passage** is directional (the giver admits the receiver's units)
  and needs Peace. It silences border demands, opens the giver's roads and lets
  units heal there, nothing else: no stacking, ZOC or city access. Ending it
  moves nobody.
- **Mutual Protection** needs Peace and binds both sides or neither. When a
  protected nation is attacked on its own land, or an enemy's fighting unit stands there
  as its turn opens, each protector declares war on the aggressor (a forced
  declaration; LAT-42). A declaration alone brings in nobody. Exempt is a protector that
  is allied to, protected by, or in a vassal group with the aggressor.
  Forced declarations never set off further protection, so there are no chains.
- **Military Alliance** is a clause naming a target (`Deal.alliance`). Signing
  it declares war on the target for any side not already at war with it; it
  needs Peace between the allies and lasts at least `DEAL_TURNS`. A separate
  peace with the target, or cancelling early, breaks the deal, and the
  wronged side remembers it. Allies still need Right of Passage to stay on each other's land unasked.
- **Trade Embargo** (DIP-13, Civilopedia `GCON_Agreements`). Both partners
  stop trading with the target even when only one offered the clause.
  Each agreement binds independently. While it runs, neither partner may
  exchange value or share a trade route with the target. A pact alone
  remains possible. Preserve offer direction for bargaining and saved games.
- **Contact** introduces a civilization the giver knows and the receiver has not
  met. **Workers** (`Workers`-flag units that are not Settlers, unloaded) change
  owner and lose their home city. **Territory map** is the giver's remembered
  tiles inside its borders. Freeciv's **Sea map** was removed (owner decision
  2026-12-12; not a Civ III item), leaving **World map** and **Territory map**.
- The AI prices these in `relational_clause_values` by DIP-06.
- **Espionage unlock** (owner-confirmed 2026-12-07): Writing opens the espionage
  panel (embassies and city reports); the spy missions need the Espionage advance
  and an Intelligence Agency (`espionage_unlocked`). The custom espionage system
  itself is unchanged. Validate with the `diplomacy::clauses` and espionage unit
  tests.

### Recorded exception: vassal states (Civ IV-inspired)

The owner authorized vassal states on 2026-11-19. See
[`docs/VASSAL_STATES.md`](docs/VASSAL_STATES.md) for the implemented rules and
scope. Preserve directional agreements separately from symmetric pacts, shared
master-controlled war transitions, deterministic AI evaluation, human approval
of incoming offers and independent city/unit ownership. Do not equate military
access with alliance scoring or transport rights. Mechanical thresholds live in
`default_vassalage()` in `crates/civcraft-rules/src/rules/policies.rs`. Validate with the `vassal-capitulation` and
`vassal-voluntary` release scenarios and the source-adjacent rule/save tests.
For autonomous AI-to-AI behavior, run `ai-vassal-capitulation` and
`ai-vassal-voluntary` for two turns, `ai-vassal-war-peace` for 60, and
`ai-vassal-independence` for three. These use normal turns with AI nations in
slots 1 and 2; preserve shared acceptance policy for submission and conqueror
requests, and consider capitulation before routine peace.
Resource tribute is deferred; colonies are specified under the owner decisions below.

### No religion system

The owner removed our Civ IV-inspired religion on 2026-12-16; it replaces the
2026-11-20 decision. Civ III has none. The Religious trait and religious
buildings are Civ III's and stay. Saves keep the old slot (`RetiredReligion`,
`sim/io/save/schema.rs`).

### Government transitions (GOV-01 to GOV-03)

The two readings of Conquests replace the previous one-roll estimate and
one turn per four cities. Use the optimal count **under Anarchy**, including
difficulty and trait modifiers. Divide three times the owned city count by
that optimal count, rounding down and limiting the result to three. Add two
and two independent draws of 0–2. A nonzero maximum transition time caps the
computer's result. One means choose immediately (Sid). Religious nations
always get two turns before any cap. Forecast the rounded mean of the nine
outcomes without consuming random draws. See `politics/government.rs`.

### AI governments (AI-01, 2026-12-16)

Computer nations choose their government as the Conquests program does. This
replaces the owner's 2026-11-23 and 2026-12-11 decisions (situational bias,
retention margins and a target fixed when the revolution starts). See
`agents/government_advisor.rs`.

- **Score.** Each city adds 8 without the Despotism tile penalty, 8 with the
  commerce bonus, 0 to 12 for corruption, and the military police limit. Unit
  support and building maintenance in gold are subtracted, then 2, 4 or 8 a city
  for each war above 30, 60 or 120 weariness points (double in Democracy). The
  nation's favorite government gains an eighth and its shunned one loses an
  eighth (BIQ RACE). Democracy is barred at an average of 90 points.
- **Choice.** The first highest score among the known governments, in GOVT order.
- **Review.** By chance each turn, once in 64 turns as a base: less often in a
  Golden Age or with more wars, more often at peace, for a Religious nation, or
  when a war wearies the current government. A nation that receives an advance
  some government requires, from any source, reviews at once without the chance.
- **Revolution.** The next government is chosen when the anarchy ends, not when
  it starts. After a revolution of its own a nation that is not Religious waits
  16 turns and the anarchy before any review (kept in `government_cache`).

The AI city arranger also accepts a food, shield or trade deficit before civil
disorder (`arrange_city` stage 3, a CivCraft addition).

Agent seats choose for themselves. Validate with the `government` unit tests and
the `government-review` scenario (80 turns, seeds 42, 7 and 99).

### Recorded exception: aircraft (Civ III Conquests)

The owner authorized Civilization III: Conquests aircraft rules for fixed-wing
aircraft (`UnitClass::Air`: Fighter, Bomber, Jet Fighter, F-15, Stealth Fighter,
Stealth Bomber) on 2026-11-21. Fixed-wing aircraft are base-only units stationed
in allied cities, their own Airfields without foreign units, or
allied Carriers with capacity. They cannot move tile-by-tile over open terrain,
cannot make direct melee attacks against land/naval units, do not suffer
fuel-exhaustion crashes or field attrition, and do not defend against ground or
naval attacks; enemy fixed-wing aircraft stationed in a captured city or overrun
airfield are destroyed. Each fixed-wing aircraft has a one-mission-per-turn
budget (`moves = 1`). Missions are `Bombard`, `PrecisionBombard` (stealth
aircraft and the F-15, with Smart Weapons) and `Recon` within
`operational_range`, `Rebase` and `AirSuperiority`. Since 2026-12-15 they follow
the Conquests program and Civilopedia: see "Bombardment as in Civ III" below,
which replaces the owner's earlier 3×3 recon, 3 × range rebase, fixed
`10 * defense` anti-air odds and lasting patrols. Helicopters are
ordinary aircraft too (LAT-41): from a base they fly `Recon`, `Rebase`, or drop up to
three foot soldiers who boarded in a city. They no longer fly tile by tile.
SAM Battery gives no defense bonus; its only effect is the anti-air shot (Civ III: conquests.biq SAM has no defence_bonus, airPower 8; overrides civ2civ3 +100% vs Air/Helicopter). Owner decision 2026-12-11; the Conquests Civilopedia (BLDG_SAM_Missile_Battery) likewise says only that the battery attacks enemy air units attacking its city.
Counter-air production (SAM Batteries and fighters) counts every enemy aircraft
that reaches a city, seen or not, as the original does (2026-12-17; replaces
"observable threats only"). That is production only; how computers fly is LAT-40. Validate with `air-counter-defense` (6 turns), its parallel
control `air-counter-defense-control` (6 turns), and `air-warfare` (10 turns)
at seeds 42, 7 and 99, plus source-adjacent tests in `crates/civcraft-sim/src/sim/mobility/aviation/tests.rs`.

### Recorded exception: nuclear weapons & fallout (Civ III Conquests)

The owner authorized Civilization III: Conquests nuclear weapon rules on
2026-11-21. A nuclear detonation affects the full 3×3 square (ground zero plus
all 8 Civ III compass neighbors, 9 tiles total) rather than Freeciv's 7-tile
ISO|HEX radius. Every non-water, non-city land tile inside that 3×3 blast zone
deterministically receives nuclear fallout (`tile.fallout = true`) and loses its
terrain improvements (roads, railroads, mines, irrigation
and bases); water tiles (Coast, Sea, Ocean, Lake) and surviving city-center
tiles do not receive tile fallout. A central city loses half its size
rounded down. Adjacent cities lose one citizen, minimum size one.
Only the center rolls for improvements, sparing wonders, Palace,
Aqueduct and Hospital. Ordinary defenders survive one time in three
at half health rounded down, minimum one. The SDI wonder has a single
three-in-four roll across affected nations (UNT-06–08).

### Recorded exception: Civ III precedence for unit, building, technology and government rules

On 2026-11-22 the owner directed that where the Freeciv model and Civ III
disagree on units, buildings, technologies or governments, CivCraft resolves
the conflict toward Civ III, and asks the owner when the Civ III behavior is
unclear. City capture is the first applied case: a land unit with attack above
zero, or an Army, can capture a city. Zero-attack bombard units (Catapult,
Cannon, Artillery) and aircraft cannot. This is defined once in
`UnitRule::can_occupy_city` (`crates/civcraft-sim/src/sim/state/unit_rules.rs`) and read by the
movement table, the `CanOccupyCity` class flag and `UnitKind::can_occupy_city`.
Fortifying follows the same rule: only land units fortify, so ships and
aircraft get neither the Fortify order nor the fortified/city-fortified defense
bonus (`UnitRule::can_fortify`, owner-confirmed 2026-11-22).
Ships never sail rivers, and river-only inland cities cannot build ships (Civ III; overrides civ2civ3 Trireme river nativity; owner decision 2026-12-11). Conquests Civilopedia `#TERR_River`: rivers "run along the edges of squares", not in them; the ship entries (e.g. `#PRTO_Transport`) say "a coastal city" builds them. The River extra's `native_to` in `engine_rules/extras.rs` omits Trireme, so no ship is at home on a river.
Civil Defense gives +50% at any city size against every attacker (see "Combat as in Civ III" below). Civilopedia `BLDG_Civil_Defense`: "any size settlement", "a 50% defensive bonus to units defending in the town".
City counter-defender selection (`defender_versus`) follows the same
precedence, as an owner-directed departure from Freeciv's
`dai_choose_defender_versus`: it never picks a unit from an earlier era than
the newest era of the city's dedicated defenders (`Defense`/`AirDefense` AI
role; a unit's era is that of its required technology, none is Ancient), and
newer offensive units do not raise that floor. Against aircraft or missiles it considers
only anti-air units (`UnitKind::can_counter_air`: `AttackAir` or
`air_defense > 0`), never ground units. With no anti-air unit available there
is no counter.
Technologies are Civ III only: there are no Freeciv-only advances or
compatibility aliases. Engine rule tables name Civ III advances directly
(`Tech::from_name`), and retired tech indices stay reserved so saved games keep
their meaning. Freeciv rules with no Civ III counterpart (Plastics) are dropped.
Buildings follow the Conquests BIQ records kept in
`tests/fixtures/civ3_building_records.json` (extracted from the install,
owner-confirmed valid on 2026-11-22): unlock technology, prerequisite building,
strategic-resource requirements, obsolescence and upkeep for the 71 matched
buildings, verified by `matched_buildings_follow_the_civ3_biq_records`. A building
resource requirement means a resource connected to the city (owned, road-linked),
the same test units use. The catalog is now an exact clone of the 83 Conquests
building records: the 20 Freeciv-only rules (Aqueduct Lake/River, Sewer System,
Supermarket, Super Highways, Amphitheater, Barracks II/III, Ecclesiastical
Palace, Port Facility, the three Freeciv space parts, Darwin's Voyage, Eiffel
Tower, King Richard's, Marco Polo, Michelangelo's, Statue of Liberty, Women's
Suffrage) were removed and the 12 missing records (ten spaceship parts, Civil
Defense, Commercial Dock) added. Mechanics of the four Freeciv twins moved to
their Civ III buildings (Sistine Chapel, Universal Suffrage, Forbidden Palace;
Theory of Evolution already grants two advances). Saves are disposable during
development, so catalog indices are not preserved.
City size follows the Conquests program (owner decision 2026-12-15, see "Food
and growth"): 6 without an Aqueduct or fresh water, 12 without a Hospital or
Shakespeare's Theater as well, and no limit after that. This replaces the cap of
16 confirmed on 2026-11-22.
The spaceship is ten distinct parts built once
each after the Apollo Program; the tenth part wins the space race immediately,
with no assembly, launch, travel time or success roll (owner-confirmed
2026-11-22; online sources conflict on a launch step). Building costs are the BIQ `source_cost` x 10 (see the Costs decision
below). Civil Defense (+50% defense, needs Barracks) and Commercial Dock (+1
trade on water tiles already producing trade, needs Harbor) follow the Pedia.
The Pentagon era gate and culture rates are owner-authorized deviations.
War weariness, and the order in which happy and content faces count, follow the
original program: see "Happiness and war weariness" below.
Derive new unit properties the same way, once on `UnitRule`, rather than
re-deriving them per consumer.

### Conquests terrain (definite source: `conquests.biq`)

Applied 2026-12-09 under the authority order above. Terrain base yields,
irrigation/mine/road bonuses, defense bonus, movement cost and city founding
come from the 14 `TERR` records of `conquests.biq`, held in
`rules::civ3_terrain` and checked against
`tests/fixtures/civ3_terrain_records.json`. `Terrain` methods, city tile
output (`crates/civcraft-sim/src/sim/finance/economy/ruleset.rs`), `MovementRules` and the `CanMine`/
`CanIrrigate` requirements all read that one table; a worker may build only
an improvement that adds output. Grassland with Shield is Grassland plus one
shield (Conquests Civilopedia mine table). Lake uses the Coast record.
Glacier is not a Civ III terrain and keeps its C2C3 record. The Harbor adds
a food on every water tile, Coast and Lake included (Civilopedia
`BLDG_Harbor`). For supported land jobs, WRK-01 and WRK-02 use TFRM
points times terrain movement cost. Grassland and Plains mines use 12
points before terrain scaling. Freeciv still supplies nativity, the remaining terrain flags and climate.
Validate with the `civ3_terrain`, `terrain_catalog` and `terrain_work` tests.

**Terrain, founding and ships (2026-12-17).** As in Conquests:
- Plant Forest goes on Grassland and Plains only and needs Engineering. Tundra
  stays refused (Civilopedia over the program). Planting and clearing are refused
  on a city or on another civilization's land.
- A city founded on Forest or Jungle leaves the ground beneath, with no shields.
- A person may found or pillage on another nation's land at peace after
  confirming; it declares war. Computers never do; a Hidden Nationality unit
  pillages without a war.
- No sea unit attacks onto land; ships bombard. This replaces the Freeciv
  `AttackNonNative` class flag and the Submarine's exception to it.
- Without Electricity, irrigation needs fresh water: a river on the tile, a lake
  on it or beside it, an irrigated neighbour, or a neighbouring city with one of
  these. Salt water never counts.
- No Fort or Fortress on Marsh or Volcano; a river does not bar a Fortress. No
  colony on Marsh, Volcano or water.
- The Offshore Platform gives its shield on every water tile.

**Fort, Farmland, Oil Well and Oil Platform removed (owner, 2026-12-17).**
Conquests has none of them; a Fortress is built directly. Saves keep their old
slots: a Fort loads as a Fortress, Farmland as irrigation, oil works as a mine.
Theme manifests may still name their pictures, which are ignored.

### Civilization traits (Conquests Civilopedia `GCON_Strengths` and `conquests.biq`)

Applied 2026-12-10. Each trait's rules advantage follows the Civilopedia.
Which buildings a trait makes "easier to build" comes from the trait flags
of the 83 `BLDG` records ("other characteristics", byte 236), kept as
`traits` in `buildings.toml` and in `tests/fixtures/civ3_building_records.json`,
and checked by `matched_buildings_follow_the_civ3_biq_records`. The
Civilopedia names five discount traits (Agricultural, Militaristic,
Religious, Scientific, Seafaring); the Commercial, Expansionist and
Industrious flags discount nothing, and wonders are never discounted (their
flags are kept for Golden Ages). The Agricultural food and the Scientific
free advance at each new era are stated in the Civilopedia. Civ III
hardcodes the other amounts. On 2026-12-10 the owner adopted the values
from community testing (CivFanatics: the Civ III FAQ, "The exact meaning of
commercial and industrial", "Everything About Corruption: C3C Edition", "How
'Random' free Tech advances are determined for scientific civilizations"):
- flagged improvements cost 50%;
- Commercial and Industrious city centres give +1 commerce or shield per
  size tier: nothing for a town, +1 for a city, +2 for a metropolis (tiers
  from the `RULE` section: towns up to 6, cities up to 12);
- a coastal (salt-water) Seafaring city centre gives +1 commerce at any size;
- Commercial adds a quarter of the map size's optimal cities, before the
  difficulty percentage (read from the program on 2026-12-15; it was 25 points
  added to that percentage);
- Seafaring ships get +1 move;
- the Scientific era advance is an even random pick among the new era's
  first-tier advances (those needing nothing from that era), else among its
  other available ones.
Trait yields join the tile's own output before government effects, so the
Despotism penalty takes back the Agricultural centre food only on dry sites.
GOV-06 replaces the blanket penalty. In Anarchy and Despotism an Agricultural
city on fresh water keeps its extra food. The same decision
replaced C2C3's flat +1 city-centre shield (`city_shield`) with Civ III's
one-shield minimum (`city_center_minimum`), which hides a city-size
Industrious shield on a 0-shield tile. All trait amounts live in
`TRAIT_ADVANTAGES` (`crates/civcraft-rules/src/rules/native/civilizations.rs`).
The discount applies through `Simulation::production_cost`, so completion,
rush prices and the city screen agree. Golden Ages are in
(`sim/urban/golden_age.rs`, see the owner decisions below). Tests pinned to reference output formulas use
`use_output_neutral_civilization` (Japan) so trait bonuses stay out of their
numbers. Covered by `crates/civcraft-sim/src/sim/tests/gameplay/trait_tests.rs`.

### Global warming (ENV-01, Civ III program reading)

World pollution is the pollution points of every city plus the square of the
nuclear weapons and meltdowns so far. Polluted tiles do not count, so cleaning
them does not slow warming. Each turn makes one try and one more for every ten
points. A try passes with chance world pollution / map tiles and then strikes one
random tile: Grassland becomes Plains, Plains become Desert, and Forest and Jungle
become the land beneath them. The tile loses its irrigation and mine. Other
terrain stays. A nuclear weapon wears down its nine tiles the same way at once.
There is no nuclear winter. This replaced the polluted-tile threshold and the
Freeciv winter on 2026-12-16. Code: `sim/environment/climate.rs`.

### Volcanic eruptions (ENV-02, Civ III program reading)

On 2026-12-16 the owner's choice to match Civ III replaced the design numbers of
2026-12-08. A volcano becomes active about once in 5,000 game years. Three in
four then smoke for 2 to 4 turns; the rest erupt without warning. Lava strikes up
to three neighbours, or none: 15% each, 25% beside one already struck. A struck
land tile is polluted and loses its improvements and units, and a city there is
razed at any size. The volcano's own tile is always struck. The AI does not avoid
volcanoes. Rules and tests live in
`crates/civcraft-sim/src/sim/environment/volcanoes.rs`.

### Recorded exceptions: Conquests mechanics without a definite number (2026-12-10)

The owner approved these on 2026-12-10, after `conquests.biq`, the Conquests
Civilopedia and the manual were checked. Those sources establish each mechanic
but give no numbers. The research is in
[`docs/ARCHITECTURE_REVIEW_2026-12-10.md`](docs/ARCHITECTURE_REVIEW_2026-12-10.md)
(sections "Wave 0" and "External search results").

- **Ships lost at sea.** A unit with `SinksInSea`/`SinksInOcean` that ends its
  turn on that terrain sinks with 50% probability, or 25% for a Seafaring
  civilization. The odds are the same for Sea and Ocean and ignore difficulty,
  HP, veterancy and Harbors. Sea is safe once the owner has Astronomy or an
  active Great Lighthouse. Ocean is safe once the owner has Navigation or
  Magnetism. The gates are definite (Civilopedia, BIQ `safeSeaTravel`). The
  odds are a community measurement (CivFanatics, Conquests 1.22).
  Implementation: `crates/civcraft-sim/src/sim/environment/sea_hazard.rs`.
- **Hurrying (Civ III program reading).** On 2026-12-15 the owner chose to match
  the original program (ECO-22 to ECO-26 in
  [`docs/CIV3_RULES_AUDIT.md`](docs/CIV3_RULES_AUDIT.md)), replacing the
  community rules of 2026-12-10.
  - Disorder and resisters block every order. The Palace, every wonder, Wealth
    and spaceship parts can never be hurried.
  - The turn a city is founded, and a second time in a turn, are allowed
    (ECO-58, replacing two refusals of ours). A hurry, by gold, citizens or a
    Leader, or credit from forest clearing or disbanding, marks the city
    (`City::bought_production`) until it finishes
    something. With more than 1 shield stored, a marked city cannot switch to a
    wonder, the Palace or a spaceship part (`can_change_production`).
  - Gold: 4 per missing shield, doubled with nothing stored. Forced labor:
    missing shields / 20 rounded up, then doubled with nothing stored, at most
    half the city's size rounded down. The Civil Engineers' store counts as
    stored.
  - A computer seat pays `price * N / (difficulty + 3)`, never more than the
    full price, with N by the reason for hurrying. `urban/hurry_discount.rs`
    reads the reason from the city and its order. The original's reason 2 is
    not identified, and orders it is not known to hurry pay the full price.
  - Each citizen sacrificed adds 20 turns to one timer (`City::whip_turns`);
    `(turns - 1) / 20 + 1` citizens are unhappy. The draft has a
    second timer with the same rule (`City::draft_turns`).
  - Every price comes from `rush_cost` and `pop_rush_cost`
    (`urban/buildings.rs`); agents read `SeatView::hurry_gold`.
- **Research (Civ III program reading).** On 2026-12-15 the owner chose to match
  the original program (ECO-15, ECO-27 and ECO-28 in the same audit). It
  replaces the AI's multiplied research price of 2026-12-11, leftover science,
  several advances a turn and the free switch after a discovery.
  - `target_cost` (`science/research.rs`) is the one price. A human pays
    10 / cost factor of the standard price from Monarch up and the standard
    price below; a computer seat pays the standard price at every level. Each
    living nation met that knows the advance takes one share of
    `7 * nations / 4`.
  - An advance takes at least 4 and at most 50 turns with science, at most one
    is learned a turn, leftover science is lost, and switching projects loses
    the beakers and turns. `research_turns_left` is the one forecast.
- **What computer nations research (LAT-24, 2026-12-16).** `best_research`
  (`science/research/valuation.rs`) scores every advance they can research now as
  Conquests does and takes the highest, when a project ends and not before. There is no
  goal, path or switch. It replaces the Freeciv wants and the custom pulls of our religion,
  a wanted government and the space program. A free advance is the pick they would have
  researched next. The data comes from `scripts/civ3_advance_values.py`.
- **Tax and science rates of computers (LAT-25, 2026-12-16).** `agents/ai_economy.rs`.
  Science never goes below 40% at peace, 30% with one enemy or planned target, 20% with
  more. Above 32 gold a city (plus 1000 with a Wall Street) a nation raises science a
  notch a turn if it earns gold, and accepts a loss. Below that it saves on science until
  it breaks even. Luxury answers war weariness only. Nothing else enters: no purchase, trait
  or disorder. Computers never sell a building by choice. At peace, with no free support
  left, they may disband one unit to stop a loss.
- **Outdated units of computers (LAT-31, 2026-12-16).** `agents/ai_economy/outdated.rs`. At peace,
  with no war planned, a computer disbands attackers and warships far behind what it can
  build, down to a quarter of its cities plus one. Called each turn after the costly unit.
- **Where computers settle (LAT-26, 2026-12-16).** `urban/site_score.rs` scores a tile as
  Conquests does: the yields of its 21 tiles fully improved, resources the capital lacks,
  rivers, fresh water, the coast, and best of all five tiles from the nearest city.
  `urban/settlement.rs` moves the Settlers. A nation's first founds at once. Others take
  the best site within four tiles and turns at home, three elsewhere; failing that a ship
  in port (LAT-30); failing that the nearest site on the landmass. Sites
  of two Settlers lie at least five tiles apart. With twice the optimal number of cities, or no
  site left, a Settler joins a city or disbands. The choice is made afresh every turn. This replaces Freeciv's settler advisor and our
  discount, overlap and goal government rules.
- **Settler escorts and danger (LAT-27, 2026-12-16).** `agents/escorts.rs`: a
  healthy unit takes the Settler beside it, or the nearest within four turns; each Settler
  has one escort. A defender goes when its city has another free one (LAT-21). An attacker
  goes at once on land without an own city, later if its
  nation has met no other, and else last of all. The escort steps first. `urban/settler_danger.rs`: any other nation's fighting
  unit within four tiles on the landmass is danger, also at peace. A Settler goes on only
  beside an escort that is healthy and can move. Alone with danger within three tiles it
  flees to a guarded city; otherwise it stays. Without danger it leaves alone. This
  replaces Freeciv's bodyguard requests and our war zones for Settlers.
- **Escorts of Leaders, Armies and artillery (LAT-28, 2026-12-16).** Same file. A unit has
  one escort for every 40 shields of cost, one at least and three at most: a Leader 1, an
  Army 3, Artillery 2. A defender looks for a Leader, then an Army, then a Settler, and
  for artillery once its city can spare it; an attacker for Leaders and Settlers. A Leader
  or gun never travels without a ready escort: alone it stays, or flees from barbarians and
  nations at war within three tiles, a gun before it fires. Armies never wait. A city of
  more than twelve keeps its only gun. An escort takes an undefended enemy city within the
  turn, and pillages enemy land once its charge has no moves left. These units and
  ships (LAT-30) no longer use Freeciv's bodyguards (`agents/guards.rs`); cities do.
- **Attackers and Armies (LAT-29, 2026-12-16).** `agents/attackers.rs`, for land units of
  computer nations with the Offense role and not Defense. `agents/land_targets.rs` picks
  one enemy city a landmass to march on: our forces near it, resources and wonders count
  for it, its garrison against. A nation looks again one turn in six, and at once on war,
  peace or a city changing hands. An attacker in turn: keeps a city with no other defender;
  joins an Army; heals in a city; is airlifted; fills a thin city, empty enemy city or
  colony; attacks within eight tiles if its chance is at least a quarter, more for
  aggressive nations, and past this turn only beside own land; heals; marches. Before a
  defended city the foremost waits for the others. Attacking the city marched on takes a
  chance of half. An Army waits until full, wants that chance everywhere, heals when down a
  third, and marches alone. With nothing to do a unit explores, hunts, or goes home.
  Attackers and Armies no longer count as city defenders, answer threats or use Freeciv's
  guard, hunter and invasion plans on land. They march on a nation a war is planned on as on an enemy (LAT-42).
- **Computer escorts, raiders, Leaders and targets (LAT-32 to 36, 2026-12-16).** Formulas in
  [`later-readings.md`](docs/civ3-rules-audit/later-readings.md).
  - `agents/escorts.rs`: an idle defender joins an attacker no faster than it. An attacker waits
    only for hurt escorts beside it.
  - `agents/raiders.rs`: one attacker or two defenders a landmass go for enemy resources until
    nothing is left to do (`AiMemory::raiders`, saved from layout 0x49).
  - `agents/nukes.rs`: one value for a city serves Tactical Nukes, ICBMs and missile ships. A
    city is spared if its ring touches a nation that is not an enemy, ours included.
  - `agents/ai/great_leader.rs`: a Leader finishes what the nearest own city builds, and is
    disbanded on a landmass without one.
  - LAT-38 doubles improvement value within any city work area before
    road connectivity and resource multipliers.
  - `agents/airdrops.rs`: Paratroopers drop beside the city marched on, or on what the enemy built.
    Paratroopers and helicopters double the improvement subtotal once
    inside any city work area before adding resource value.
- **Ships, transports and landings (LAT-30, 2026-12-16).** `agents/ships.rs` and
  `agents/transports.rs`. A ship of a type with two naval roles has the one it was built for
  (kept in `AiMemory`). Computer ships pass through the waters of a nation at peace (`0x58caf3`);
  its land units still plan around its land. Warships move before the land units and transports after; then what
  can still move has another turn. Ships wait in port and units come: attackers and Armies
  for a war or a Settler aboard, defenders from their own city and never more than the
  attackers, Settlers up to half the room. A transport sails at its next turn however few
  boarded. With Settlers and a fighter it lands at the best site, nearest turns first. Else it
  lands beside the weakest enemy city of the landmass cheapest to reach, one under 21 tiles
  counting double. All land together, and landing takes all their moves. An empty one waits
  one to a landmass, else goes to the port best by distance and cities. Nothing is fetched,
  reserved or sent as reinforcement, and no odds are asked. This replaces Freeciv's ferries, our Settler
  rendezvous and our naval musters. Barbarian ships keep our landing
  (`agents/ai/barbarian_ships.rs`).
- **Warships, carriers and ship escorts (LAT-30, 2026-12-16).** Transports and Carriers have
  one to three escorts by cost, cargo and room. Warships take them up within four turns, loaded
  ones first. A ship waits for its escorts; a Transport or Carrier (BIQ `requiresEscort`) never
  sails without one. `agents/warships.rs`, in turn: attacks within eight tiles if its chance is
  at least a quarter, more for aggressive nations, and past this turn only beside own land;
  heals in port; bombards what is worth most; holds a strait, one ship to a tile (found once a
  map, `ai/planning.rs`); blockades the Harbor of a city that own troops stand near, or bombards
  it, two ships to a tile; sails to a shore it can bombard; explores, one a sea in war and two in
  peace; hunts the whole sea; goes home. `agents/carriers.rs`: a Carrier stays within the
  shortest bomber range of such a city or the nearest enemy port, a missile ship fetches
  Tactical Nukes and takes them in range. Either, or an empty transport, fights if the nation
  has no warship. This replaces Freeciv's hunters and our naval bombardment values at sea.
- **Artillery, Cruise Missiles, bombers and fighters (LAT-38 to 40, 2026-12-16).** One value
  serves ships, guns and aircraft (`agents/bombard_targets.rs`): shields that can be hurt, over
  their defense. Tiles and cities with nobody in them are worth nothing, and guns go for a
  town's Walls. Computer nations know where every unit is that is not Invisible
  (`Simulation::spots`); people and agents still go by sight. `agents/artillery.rs`: a gun fires at the best
  in range, else goes with its escort to fire on the city marched on. In a city it rests, and
  gets no escort there, so most guns stay. Cruise Missiles never travel and fire
  only at what costs more than they do. `agents/aircraft_ai.rs`: damaged aircraft rest; bombers
  move to a guarded base near a besieged city before they bomb, else bomb from a safe base; one
  fighter patrols each safe city, the rest spread over the bases enemy aircraft reach. Computers
  never fly `Recon`. This replaces our hit-chance values, patrols on an observed threat, recon
  and approach runs.
- **Helicopters, and defenders by air (LAT-41, 2026-12-16).** A Helicopter flies up to six tiles
  (`Command::Paradrop`), meets air defense like a bomber, drops everyone aboard by the paradrop
  rules and is back at its base. Shot down, it takes them along; it needs no Airport. A rebase
  takes them too. It cannot ride a Carrier. `agents/helicopters.rs`: undamaged
  attackers and defenders board the fullest one in their city; it drops them where a
  paratrooper would land and no air defense covers, else waits in a safe city near the one marched
  on. Before boarding, a computer's defender is airlifted to its own Airport city that another
  nation marches on (`airlifts_to_defend`). This replaces civ2civ3's Helicopter: tile moves,
  boarding at sea, hit points lost in the field, and defending a city.
- **Commerce split (ECO-62).** In each city science and luxury are rounded to the nearest
  whole, science first, and the treasury gets the rest.
- **Corruption and waste.** The formula is the original program's, in its
  integer order (`0x573ab0` optimal cities, `0x4b8140` one city; ECO-01 to
  ECO-09, ECO-19, ECO-20 and ECO-43 in
  [`docs/CIV3_RULES_AUDIT.md`](docs/CIV3_RULES_AUDIT.md), with a worked example
  in the linked evidence). The owner accepted that reading on 2026-12-15. It
  replaces the community formula chosen on 2026-12-10. In particular:
  - **The AI does not use the game's difficulty percentage.** A computer player
    always uses that of the RULE default difficulty (Regent, 90%) and adds a
    bonus from Monarch up. People use the game difficulty's. The owner reopened
    this handicap on 2026-12-15 to match Civ III only.
  - Distance is the original's (`civ3_distance`), not `map_distance`. It is a
    quarter longer for a city that the nation's own trade network (roads,
    Harbors, Airports) does not join to the capital (Civilopedia
    `GCON_Corruption`).
  - Rank is by distance to the capital only. A Forbidden Palace, or a Secret
    Police HQ under Communism, is a nearer centre and limits its own city's
    loss to 20%.
  - A nation without a capital loses nothing, even in Anarchy.
  - Waste comes off base shields before factories multiply them. Corruption
    comes off trade before it is split. Policemen count before the cap.

  The formula is in `crates/civcraft-rules/src/rules/native/waste.rs`, and
  `city_losses` in `finance/economy/ruleset.rs` gathers a city's facts. Every
  forecast, AI and agent query uses them. Do not tune them without asking the
  owner.
- **Specialists (Civ III model).** On 2026-12-15 the owner chose the original
  program's rules (ECO-40 to ECO-42, ECO-44 and ECO-45 in
  [`docs/CIV3_RULES_AUDIT.md`](docs/CIV3_RULES_AUDIT.md)). Do not tune them
  without asking the owner.
  - Their gold, science and luxury are added after the city's building bonuses,
    which used to multiply them, and no wonder adds to them. Freeciv's bonuses
    from Smith's Trading Company and Shakespeare's Theater are gone.
  - The citizens a difficulty makes content are counted among laborers only.
    Before, every specialist or resister used up one of them.
  - A Policeman needs Nationalism and a Civil Engineer Replaceable Parts (BIQ
    CTZN `prerequisite`, `Specialist::prerequisite`); both used to be free.
    `Command::Specialist` refuses them and the city screen skips them. When a
    city changes owner or a save is loaded, those its owner may not employ
    become entertainers.
  - A Civil Engineer's 2 shields go to a store of their own
    (`City::engineer_shields`), not the shield box. It counts towards
    improvements, wonders and spaceship parts only (`City::progress_on`,
    `CityForecast::build_rate`). Waste, factories, disorder and the switching
    penalty do not touch it, and hurrying costs that much less. It does not grow
    while the city builds a unit or Wealth. Any completed item but Wealth
    empties it. A captor keeps it, because no code that clears it was found.

  Tests: `finance/economy/specialist_tests.rs`.
- **Happiness and war weariness (Civ III program reading).** On 2026-12-15 the
  owner chose to match the original program (ECO-48, 50, 51, 56, 57 and COM-61
  to COM-63 in [`docs/CIV3_RULES_AUDIT.md`](docs/CIV3_RULES_AUDIT.md)). It
  replaces the war weariness of 2026-11-23 (grace turns, a rate per turn, a
  40-point limit, a clock that a later war restarted, and unrest that luxury
  could not offset), luxury counted before content faces, one 20-turn timer per
  drafted citizen, and city tiles without a road.
  - `CityMoodProfile` (`finance/economy/city_mood.rs`) is the one calculation.
    Content faces calm unhappy citizens and happy faces lift content ones. Faces
    lost to anger use up content faces first. Happy faces left over lift unhappy
    citizens, two faces to make one happy.
  - Nations keep signed points about each other (`military/war_weariness.rs`).
    Declaring war adds 60 (Gracious) or 30 (Polite) to the declarer and takes 30
    from the target. Each turn of war adds the damage of both sides, and 1 with
    combat units in enemy territory. With none on either side, points above 30
    fall by 1. In peace, positive points lose a twentieth a turn.
  - Above 30, 60 and 120 points, a Republic or Feudalism city has a quarter, half
    and all of its citizens unhappy, and a Democracy twice that. A Police Station
    removes a quarter of the city's size, Universal Suffrage one citizen. Below 0
    points a quarter of the city is happy, under any government.
  - Code that kills, captures, bombards or pillages must call
    `record_war_damage` once per event.
  - Capture, conversion and propaganda halve draft and forced labor timers
    unless both sides are human. Trade keeps both timers.
  - TRD-04 treats a lone foreign Privateer as a barbarian combat ship
    for blockades. When both directions of one resource exchange fail,
    process the first failed GOOD record before removing the bundle.
  - A city tile has a road, and a railroad while its owner knows Steam Power
    (`lay_city_road`).
- **Pollution (Civ III model).** Pollution follows the Civ III model, not
  civ2civ3. Building pollution is the sum of the BIQ BLDG `pollution` values of
  the city's improvements. Population pollution is one point per citizen above
  12. A Recycling Center (`reduceBldgPollution`) reduces building pollution to at
  most 1, and Mass Transit (`removePopPollution`) reduces population pollution
  to at most 1. The Solar Plant has no reduction flag in the BIQ. Each turn a
  city's chance of pollution is **1% per pollution point**. The polluted tile is
  **a land tile that a citizen of the city is working**: from a random start,
  step round the 20 work-area tiles (never the city center) and take the first
  one that is on the map, worked by this city and not water (Coast, Sea, Ocean
  or Lake). A pick that is already polluted is not replaced by another tile. If
  no tile qualifies, no pollution appears. The citizen leaves a tile that becomes
  polluted for the best free clean tile, or becomes an entertainer when there is
  none (ECO-47, `leave_polluted_tile`); the player may put it back. Pollution and
  craters each take one food, one shield and one commerce from their tile
  (ECO-49, Civilopedia `GCON_Craters`); nuclear fallout counts as pollution. These rules are read directly from the
  original program (`0x4b9f00`; ECO-11 and ECO-21 in
  [`docs/CIV3_RULES_AUDIT.md`](docs/CIV3_RULES_AUDIT.md)). The owner accepted
  that reading as definite on 2026-12-15, replacing the 2% chosen on 2026-12-10.
  Do not tune them without asking the owner.
- **Pillage and bombardment (COM-64 to COM-66).** Pillaging spends the
  attack unless an Army pillages ordinary improvements. Barricades exhaust.
  A bombard hit that removes the last improvement leaves a crater when
  the unit has `creates_craters`. Lethal kills use normal promotion or
  defensive Leader odds. See `docs/civ3-rules-audit/three-passes.md`.
- **Barricades and Radar Towers (COM-09, COM-10, COM-59).** Both are `Base`
  values. A Barricade is built on a Fortress, gives +100% (the Civilopedia; the
  program gives 50) and is pillaged back to a Fortress. Use `Base::has_fortress`
  for anything a Fortress does. `barricade_ends_move` is the one stop rule; every
  path cost must call it. A Radar Tower's owner is in `Simulation::structures`
  (saved), not on the tile. `radar_tower_bonus` (`military/structures.rs`) is
  the only source of its 25%: the defender's tile decides for both sides, towers
  do not stack, and shots at anything but units get nothing. Pass the agent's seat
  for forecasts, so that hidden towers do not leak.
- **Airfields and Outposts (ENV-08, 2026-12-16).** One Airfield replaced the
  Airstrip and the Airbase, with no defense bonus. Airfields, Radar Towers and
  Outposts share `military/structures.rs`: each uses up its Worker and belongs to
  one civilization. Their work costs one TFRM point times terrain movement
  cost. Only its owner's aircraft use an Airfield (the Civilopedia's
  "solely useable"), so ask `refuel_site`, never the tile's base. Airfields and
  Outposts go on neutral or own land. A rival's unit or border takes an Airfield
  when that nation knows Flight; otherwise, and for the other two, it is destroyed.
  A border first sends the old owner's aircraft to their nearest city. The AI
  builds none of them. Tests place one with `place_structure`.

Further owner decisions (2026-12-10, after waves 1–4):

- **Empty Armies.** An Army carrying no units has no attack, so like other
  units without one it can neither attack nor take a city (the conquer
  actions are refused). A loaded Army may.
- **Promotion.** A promotion's extra hit point is added to current HP as well as
  maximum HP, as Civ III shows a promoted unit.
- **Martial law.** The per-government police limit comes from GOVT (Feudalism
  allows 3), and the AI's martial-law priority follows that limit.
  Only units with an attack or a defense count, and none while a citizen resists
  (GOV-12).
- **Movement (MOV-01 to 07).** Damage and terrain take no moves from the next turn.
  Roads and railroads in foreign land work only with Right of Passage. Landing from
  a ship at sea takes every move (`step_ends_moves`). The Great Lighthouse and
  Magellan's Voyage give ships one move between them. Keshiks and Chasqui Scouts
  cross Hills and Mountains as open ground. Wheeled units enter rough terrain only
  from road to road, and Forts do not help them. See
  [`docs/civ3-rules-audit/movement.md`](docs/civ3-rules-audit/movement.md).
- **Airlifts and paradrops (MOV-08 to 10).** Both ends need an Airport or the nation's
  own Airfield. Each sends one unit a turn and receives any number
  (`Simulation::airfields_used`). A Paratrooper drops before moving, from an Airport or
  Airfield, has no moves after landing, and is lost on any foreign city. It may drop on
  land that its nation has not explored, but not on known water or a unit it sees (LAT-36).
- **Commerce in Anarchy (LAT-37).** All of it is lost and the rates stay. Entertainers and Tax
  Collectors work; research stops, as the Civilopedia says.
- **Later readings (LAT-01 to 20).** Wealth pays one gold for four of the turn's net
  shields, for two with Economics, and at least one (`wealth_gold`). A Settler or
  Worker inside a city may join it while its food lasts, up to its size limit.
  Satellites reveals the map. An era needs Horseback Riding and Feudalism but not
  Ironclads, as in the BIQ.
  A ship may not step, path or attack across a corner between two land tiles
  (`corner_stops_ship`). A Barricade gives its unit a zone of control. A captor keeps
  artillery and the like only if it could build the type (`unit_within_reach`); the
  rest are destroyed. Units give shields only to the city they stand in. Both kinds of
  map need Navigation in a deal. Each nation needs its own Apollo Program
  (`has_apollo`). A computer UN holder calls a vote only with more than half on its
  side, and computers back only a candidate they are Polite or Gracious towards.
  A Privateer attacks and is attacked without a war, except in a city (`may_fight`).
  A person may also shell a lone one. Nobody may shell the land of a nation at peace.
  Computer Workers found colonies, build Radar Towers, fortify narrow passes that a
  defender holds, road every tile of their land and then join their city. They never
  build Airfields or Outposts. What they do when is "Computer Workers" below.
  A person's units get their moves back after the computers have moved
  (`refill_moves_of_people`). See
  [`docs/civ3-rules-audit/later-readings.md`](docs/civ3-rules-audit/later-readings.md).
- **Computer Workers (2026-12-17).** `agents/workers/planning.rs`, in this order: a
  resource inside the borders, pollution on worked tiles, a tile of its home city,
  other resources, roads between cities, a short-handed city, a strategic colony, a
  Radar Tower, any colony, pollution anywhere, a pass fort, a road anywhere. A tile is
  cleaned, cleared, roaded, railed, then irrigated or mined. Two Workers may share one.
  An enemy within three tiles sends them running; an escort does not count. Computer
  Workers never plant forest: the original would only on Tundra, where the Civilopedia
  allows none. This replaces Freeciv's Worker valuation. Cleared jungle is Grassland
  (Civilopedia), no longer Marsh. A resource stays on its tile whatever the terrain
  becomes; it is only placed where its terrain allows.
- **Defenders no city holds (2026-12-17).** `run_spare_defender`
  (`agents/ai/city_defense.rs`): escorts a Leader, Army or Settler, takes empty cities
  and works, escorts artillery, sallies within eight tiles at about even odds, heals,
  raids, pillages, walks to an own city short of defenders (at war or not), else goes
  home. It never marches on a defended city. This replaces Freeciv's garrison choice,
  counterattacks, reinforcements and invasion targets for these units, and the decision
  "City defenders hold the city". Air defence counts every enemy aircraft that can
  bombard and reaches any of the nation's cities, seen or not.
- **Wonders (WON-01 to 12).** SETI doubles its city's science and the Iron Works its
  shields. A Great Wonder flagged `tourist_attraction` adds commerce to its city from
  age 1000 under the Civilopedia tourism chart (`tourist_commerce`). The Theory of Evolution gives the advance under
  research and the next one in the list (`grant_current_advance`); the Great Library
  gives only what its owner could research now. The Forbidden Palace needs half the
  map's optimal number of cities, the Secret Police HQ Communism, the Strategic Missile
  Defense five SAM Batteries, and the Iron Works Iron and Coal inside the city radius.
  Building culture is the BIQ value, replacing the manual's figures. Evidence:
  `docs/civ3-rules-audit/wonders.md`. Tests: `urban::buildings::civ3_wonders`.
- **Trade network (TRD-01 to 06).** A nation's network runs over roads on any land but
  an enemy's, and through the Harbors, Airports and cities of nations it is not at war
  with. Sea routes need explored water outside enemy waters, and an enemy combat unit
  on a tile blocks it. The Great Lighthouse opens Sea. Two capitals can trade when
  either nation's network joins them. Code: `walk_resource_network`,
  `environment/harbor_network.rs`. Evidence: `docs/civ3-rules-audit/trade.md`.
- **Mobilization (GOV-10).** Not in Anarchy. A mobilized nation's cities build only
  military improvements, Wealth, the United Nations and spaceship parts, and any
  unit. Tiles that give a shield give one more while the city builds a unit with an
  attack that is not a passenger ship. Peace, or an enemy destroyed, ends it.
- **Draft (GOV-11).** The best defender of the eleven draft units that the city can
  build, or none. Not in disorder, with a resister, or without a citizen of the
  owner's own people. The Conscript starts with full movement.
- **Veteran builds.** Units start a rank higher where conquests.biq BLDG says so:
  Barracks (`veteranUnits`, or Sun Tzu's) for land units, a Harbor
  (`veteranSeaUnits`) for ships and an Airport (`veteranAirUnits`) for
  aircraft. Freeciv's Lighthouse and Communism-diplomat veterans do not apply.
- **AI Armies.** Armies never garrison a city by assignment; they move as Conquests'
  do (LAT-29). This replaces the owner's earlier rule that an Army defends a city
  when a threat finds no other defender.
- **Science Advisor ranking.** The research screen's verdict
  (`script.txt` `#SCIENCEADVICERANK_*`) compares the advances we know with the
  average of the living rivals we have met: more than 10% below is weak, more
  than 10% above is strong. Behind or level, a science rate under 50% gives the
  plea for funds; ahead, 50% or more gives the generous-funding line. No Civ III
  source defines these thresholds. Implementation: `science_rank` and `rank_tag`
  in `src/client/screens/research_view.rs`.
- **Village tribes.** A village's result names its tribe (`script.txt`
  `$BARBARIAN0` in the `#GOODY_*` lines), drawn at random from conquests.biq
  RACE 0's (Barbarian Chiefdom) city names each time a village is entered.
  `script.txt` names the list; no source says how Civ III picks from it.
  Implementation: `village_tribe` in
  `crates/civcraft-sim/src/sim/environment/villages.rs`. Every village
  result comes up as a popup with OK, from the owner's memory of Civ III
  (`script.txt` files these lines under console messages): `GOODY_TECH` from
  the Science Advisor, the rest from the Domestic Advisor, at the top right
  like every advisor popup (`NEWS_TAGS` in `src/client/reports/notices.rs`).
- **War confirmation.** Ending a pact on the diplomacy screen declares war,
  so the Foreign Advisor first asks `script.txt` `DECLARE_WAR` ("this will
  cause war with the … people"), starting on "No" (`#active 1`). No source
  says which of `DECLARE_WAR` and `CONFIRMWAR` Civ III shows there.
  Implementation: `src/client/reports/confirm.rs`.
- **Attacking in peace.** As in Civ III (owner, 2026-12-10), moving a unit
  onto a unit or into a city of a civilization we are at peace with is an
  attack that declares war. The Military Advisor asks first (`CONFIRMWAR`,
  starting on "No"); on "yes" the pact is cancelled, with the usual
  declaration consequences, and the move goes ahead. Only a unit that could
  fight there (or take the empty city) asks; allies, our vassal group and
  barbarians are unchanged. Implementation: `peace_broken_by_move` in
  `crates/civcraft-sim/src/sim/politics/diplomacy/pacts.rs` and
  `ask_to_attack` in `src/client/reports/confirm.rs`.
- **Switching production (ECO-59 to ECO-61).** The 2026-12-15 decision
  replaces the 2026-12-10 half-loss and same-turn restoration rule. A switch
  keeps at most the new order's cost for its owner, or one shield for Wealth.
  Switching back restores nothing. The advisor warns about actual waste and
  the AI uses the same loss. Automatic replacements use the same cap.
  Income stops at the cost and completion empties the box. A switch leaves
  the Civil Engineers' store alone. See `shields_after_switch` in
  `urban/cities/production.rs`.
  The first forest clearing offers 10 shields to the nearest eligible
  owned city in native ring order (offsets 1 through 20). The tile is spent even
  when none qualifies. Saves through 0x41 lack this history (WRK-04).
  Disbanding
  offers a quarter of the unit cost rounded down. Both mark eligible orders
  like a hurry. Selling a building after Recycling offers a quarter of its
  cost without changing the mark. Only units and ordinary improvements take
  these shields and only up to the current cost.
- **Abandon City.** As in Conquests (owner, 2026-12-10), the city's
  right-click menu offers Abandon City, after `CONFIRM_ABANDON_CITY` (starting
  on "No"). The city is destroyed and leaves ruins; its people are lost (forum
  posts say the command gives no Workers) and its units stay on the tile
  without a home. A nation's last city cannot be abandoned. The AI never
  abandons. Implementation: `abandon_city` in
  `crates/civcraft-sim/src/sim/military/raze.rs`.
- **Taking citizens from the governor.** Clicking a tile or specialist in a
  city whose governor manages its citizens asks `CANCELGOVCITIZENS` (starting
  on "No"); "Yes" turns the governor off for that city, keeping its other
  settings, and makes the change. Before this, such clicks did nothing.
- **Stopping a worker's job.** A Worker part-way through a job, moved or given
  a different job, asks `CONFIRMCANCELTERRAFORM`; "Yes" loses the work done
  (`Command::StopWork`). The same job again asks nothing.

Owner decisions after the wave-6 scenario investigation (2026-12-10):

- **Border sight.** Owned territory reveals one ring of tiles beyond the
  border (c0f2a6a0), as the Civ III program does (ENV-07).
- **Unit sight (ENV-07, 2026-12-16).** Every unit sees one step. It sees a second
  step over water, from or to Mountains and Volcanoes past anything lower, and from
  or to Hills past open land. Radar units and Armies see two steps past anything.
  A resting ship sees its own water three steps off. A Radar Tower sees two steps,
  a colony and an Airfield one, and an Outpost two, three on Hills and four on
  Mountains (Civilopedia). All rules are in `sim/environment/sight.rs`; nothing else may
  work out a unit's sight.
- **No technology upkeep.** Civ III has no tech upkeep, so the Freeciv
  civ2civ3 per-city upkeep is removed: gross research goes to the current
  advance.
- **Spare defenders (AI-06, AI-07).** Before the sally, choose an empty
  own city within three turns before a reachable empty hostile city.
  Before retreat, share the land exploration quota with attackers (two
  in peace, one in war or when planning war). Count live Explore orders
  by current region, including spent units. Dedicated explorers bypass
  that quota. Format 0x4C adds active orders, cached power income and
  [mixed peace IDs](docs/civ3-rules-audit/power-and-renewal.md#dip-06-renewal).
  [Target selection](docs/civ3-rules-audit/targets-counters-and-turns.md#exploration-targets)
  checks nearby scored tiles before the cheapest visible frontier.
  [Explore routes](docs/civ3-rules-audit/routes-prices-and-timers.md#explore-routes)
  share the queue across goals and save directions in 0x4D.
  [Occupancy](docs/civ3-rules-audit/movement-refusals-and-sync.md#explore-movement)
  depends on the viewer and on manual versus automated orders.
  A failed target search
  exhausts the region for that player across turns and saves (0x4B).
  A warship can retry with a safe depth the previous searches lacked.
  A failed route to an identified target does not exhaust a region.
- **What computer cities build (LAT-19).** Founding and completed orders
  with no valid queue can choose the cheapest fighter (`cheap_garrison_unit`).
  Otherwise `agents/city_choice.rs` scores buildings, then primary unit roles,
  then alternate PRTO rows. Later equal scores win. Count unescorted Settlers
  separately and test land outside all city work areas for expansion.
  The Oracle and Sistine Chapel value existing Temples and Cathedrals.
  AI orders and completed units count only the selected PRTO strategy,
  using the existing alternate-role sets. Only an automatic plant supplies
  the stock sale benchmark. See
  [production checks](docs/civ3-rules-audit/production-and-academy.md). This
  replaces the Freeciv production advice, the custom pop-rush policy, and the gold
  reserves and Coinage funding of city spending. Scores read the editor's AI tables
  (`rules/city_build.rs`). Between choices a city answers an enemy in sight, hurries by
  the original's reasons (`urban/hurry_discount.rs`), chooses again when war is
  declared, and replaces a wonder it lost (`city_choice/orders.rs`). The Freeciv
  danger code that remains feeds unit planning only; do not
  steer city orders with it. Forced sales for maintenance are a separate
  [insolvency check](docs/civ3-rules-audit/three-passes.md#economy-units-and-map).
  Strict AI selection skips own ordered and queued wonders (AI-04).
  Human nuclear maxima include current orders and live weapons by
  range class (AI-05). Warship base demand is halved in peace. Count
  unescorted transports and carriers afloat a second time (AI-08).
  The deficit veto uses no remaining free support, gold above science,
  and full research cost above the minimum-turn budget. Offense,
  defence and Settler strategies are exempt (AI-09).
- **Computer unit upgrades (LAT-22, LAT-23).** `city_choice/upgrades.rs`. As a turn
  opens, before units get their moves back (`Brain::open_turn`), a computer upgrades
  defenders, attackers, then ships with no gold held back, and the rest above 16 gold a
  city (1000 more with a Wall Street). A threatened city upgrades its fighters again.
- **Cities keep the defenders they want (LAT-21).** `held_garrisons`
  (`agents/ai/city_defense.rs`) holds a computer city's defenders up to
  `wanted_garrison`, strongest first. They only fortify. No other planner may take
  them, except that a healthy second defender may escort a Leader, Army or Settler
  when no enemy stands on our territory there. Units beyond that number act as
  "Defenders no city holds" above.
- **Bodyguards and paratroopers.** As Freeciv's `dai_military_rampage` does, the
  adjacent-attack threshold rises with the game's `occupychance`, so at 100 a
  bodyguard or paratrooper does not attack a neighbour it would then occupy. No
  Civ III source.
- **AI danger counts aircraft.** The AI's danger assessment counts aircraft and
  bombard-only units as Freeciv's `assess_danger` does, with Civ III bombard
  strength and operational range in place of Freeciv attack and moves, and air
  danger raises the value of a SAM Battery. An aircraft counts only while the
  city's owner can see it or its nation raided or intercepted that owner in the
  last 12 turns. Bombers cannot
  take a city. City orders do not read it (LAT-19). No Civ III source; Freeciv behaviour.
- **Staged scenario maps.** `WorldBuilder::ocean_campaign` maps play without
  barbarians (a game-setup option, not a rule), because uprisings on the open
  staged land capture staged cities. A scenario that wants barbarians turns
  them back on with `WorldBuilder::barbarians`.
- **Wonder lost to a rival.** When a rival completes a great wonder that one of
  our cities is building, that city switches at once to another great wonder
  it may switch to (else the usual production choice), keeping its shields, and
  the advisor reports it (script.txt WONDERCHANGE). AI cities are left to
  choose again on their own turn. Civ III behaviour.
- **Golden Ages** (2026-12-11). Once per civilization, 20 turns, each worked
  tile already giving a shield or commerce gives one more (the Despotism
  penalty still applies; the city centre gets nothing). Two triggers, from the
  Civilopedia and the Civ III FAQ: the civ's own unique unit, alone or as the
  Army member that fought, wins a battle
  against another civilization (never barbarians), or the Great Wonders it
  has built between them match every one of its traits (a wonder's own trait
  flags decide which). Both are guaranteed, not chances; the sources do not
  say, so this is our reading. `SUMMARY_GOLDEN_AGE` and
  `SUMMARY_END_GOLDEN_AGE` are Domestic Advisor popups, told only to the
  viewer.
- **Plague** (VAL-03). Civilopedia 428–435 describes this scenario option.
  The standard game has no confirmed outbreak schedule. Keep it disabled
  and separate from the existing disease outbreak.
- **Refused talks** (Owner, 2026-12-11; `Simulation::request_talks`). When the
  human asks a computer leader for talks from the Foreign Advisor and the
  leader cannot be reached (no contact or embassy, or a `No_Diplomacy`
  civilization), the Foreign Advisor says `NODIPLOMACY`: "The [civ] refused
  to acknowledge our envoy!", an angry-advisor popup. The owner remembers Civ
  III showing it when a player asks the UI for diplomacy and the AI rejects
  it; `script.txt` has the line and the advisor but no trigger, and no online
  source was found. Barbarians are never asked. Civ III's other reasons an AI
  might refuse (mood, war) are not modelled.
- **Barbarians sack cities, they do not keep them** (Owner, 2026-12-11;
  `sim/urban/ransack.rs`). When a barbarian walks into an empty city it takes
  one thing and is gone, and the city stays with its owner. Players' tests on
  CivFanatics found Civ III barbarians pillage and ransack but never capture.
  What they take follows the program (Owner, 2026-12-15, replacing our random
  choice), the first that applies: Walls or Civil Defense in a city of size 6 or
  less; more than 10 shields of work; a citizen of the owner's nationality, if
  another one is left; a share of the treasury, which is the treasury divided by
  the number of cities the owner holds, at least 1; any work. A size-1 city is
  never destroyed by them. The lines are `BARBARIAN_DESTROY_WALLS` and
  `BARBARIAN_CAPTURE_CITY_PRODUCTION`, `_POPULATION` and `_GOLD`, Military
  Advisor popups. Replaces the old rule that barbarians
  captured cities with an extra 30% raze chance. Other civilizations still
  capture normally.
- **Barbarian camps** (CAMP-01–04). Camp guards, recurring raiders, uprising units,
  Galleys, hostile village Warriors and friendly mercenaries start as
  Conscripts (2 HP). Village Settlers keep their Regular rank. Recurring camps are distinct from
  one-shot villages. A new camp starts with two Warriors. Ordinary spawning starts at two cities per living
  nation. The second civilization to reach an era triggers a wave of
  eight Horsemen per activity level per camp. Entering a camp disperses
  it for 25 gold. See `docs/civ3-rules-audit/camps.md` for site limits.
- **Resource depletion** (2026-12-11, `sim/urban/resource_depletion.rs`). Every
  fifth turn before the clock advances, a strategic resource tile that some city draws on (its trade network,
  colonies included) has a one in N chance of being exhausted, N being the
  editor's Disappearance Probability from conquests.biq
  (`Resource::disappearance_odds`: Iron and Saltpeter 800, Coal and Aluminum
  400, Oil 200, Uranium 100; Horses, Rubber and every luxury never). Each tile
  rolls alone. A tile no city can use never runs out (players' tests on
  CivFanatics). Exhaustion removes the colony immediately. WRK-08 picks a
  living civilization, preferring its worked territory, then its other
  territory, then any suitable tile. On one continent exclude neighboring
  resources and nearby deposits of the same type. The turn and tile supply
  the random seed independently of the campaign stream.
  `GOODDISAPPEARED` (told when our cities drew on it) and `GOODAPPEARED` (told
  when we know the new tile and own the tech that reveals the resource) are
  Trade Advisor popups. Owner decision (2026-12-11): a resource its owner
  cannot yet see (`resource_visible_to`) is not drawn on, so it never runs
  out until the reveal tech arrives. The program confirms the reveal check
  and has no mine requirement.
- **Land worker jobs** (WRK-01/02). Use TFRM points times terrain movement
  cost. A normal Worker contributes two points per turn, so a grassland
  road takes three turns. Apply all rate factors before truncating once.

- **River roads** (WRK-10–12). Engineering bridges connected roads and
  rails. Workers can build roads on either bank before Engineering.
  Unbridged crossings use the ordinary destination cost. Clearing a
  generated forest restores its Grassland, Plains or Tundra base.

- **Rail and Clear Damage** (WRK-03/09). Railroad construction requires
  Steam Power, a road, and access to both Iron and Coal. Clear pollution
  before craters on the same tile. Each job costs 24 base points.

- **Upgrades** (UNT-01–03, UNT-09–11). Shift-U quotes all eligible
  units of the selected type belonging to the player. Require funds for
  the whole group, confirm once and recheck eligibility in slot order.
  Require movement remaining and reject Army members. An upgraded
  passenger detaches. Reload direct passengers in slot order and leave
  any overflow idle on the same tile.
  Each upgrade requires the current class training
  facility, and the new type's resources linked to the city.
  Charge three times the adjusted production cost increase, halve for
  Leonardo, then divide computer prices by 4 on Monarch, 6 on Emperor
  or 8 above. Cap rank at Veteran, restore full health and spend the
  remaining movement.

- **Strategic deposits** (WRK-06). Truncate player count times GOOD
  ratio divided by 100, then apply TERR habitat weighting. Eight players
  target nine Iron.

- **Map generators** (MAP-02, owner, 2026-12-16; `mapgen/genesis/` and
  `mapgen/conquests/`). Genesis is the default by the owner's choice and is ours to
  improve. `--map-generator civ3` follows Civ III's program step by step and draw by
  draw, so change it only on evidence from the program, and give it none of Genesis's
  fairness passes. Both share the world options, the starts and the output. No menu
  offers the choice.

- **Starting positions** (MAP-03, 2026-12-16; `mapgen/starts/` and
  `rules/seating.rs`). Every tile is shuffled and sorted by the LAT-26 score with
  the start steps, then eight passes relax luxury share, coast, landmass size and
  spacing. No pass takes a village or the first or last row (MAP-04). Random rivals
  share the culture group of a nation on their landmass where one is free, and
  Seafaring nations swap to a free coast. A nation without a place is left out of
  the game. Difficulty units come with a computer nation's first city, on its tile.
  Select the strongest buildable defender and attacker for their respective
  grants, then the cheapest on ties. See the [paired readings](docs/civ3-rules-audit/follow-up.md).
  MAP-03 replaces three earlier decisions: Freeciv's start-site scoring, moving a
  cramped start on its landmass, and holding back sites for the roster when placing
  villages. The land round a start is never changed for it.

- **Colonies.** (Owner, 2026-12-11; built in `sim/urban/colonies.rs`.) A Worker builds a colony
  on a tradable resource outside our borders (Civilopedia `GCON_Colony`). A
  colony adds nothing to our borders. If a rival takes the tile, the colony is
  lost (`script.txt` `COLONY_BARBS` and `COLONY_CIV`, Military Advisor
  popups, say it was overrun by barbarians or by a civilization). While a
  road no longer joins the colony to one of our cities, we lose the resource
  it was built on, exactly as for any other cut trade link. This replaces the
  earlier note that colonies are deferred. As built: the order is `B` on a
  Worker standing on a luxury or strategic resource that nobody's border
  covers. The resource must be visible. Founding consumes the Worker
  immediately and our own borders absorb the colony silently (WRK-05).
  "Takes the tile" is read as a rival or barbarian soldier (attack above 0,
  at war with us) standing on it, or a rival's border over it, checked once
  a turn. The map shows no colony art.

- **Order and pace of a finished turn** (Owner, 2026-12-15;
  `src/client/turn_playback.rs`, times in `src/client/presentation/pacing.rs`).
  A finished turn is shown in this order: our own go-to and automated units
  moving as our turn ended (see the next entry), the others' moves and battles,
  the new turn's popups one at a time, then the next unit to order. Rival moves
  never play once our turn has opened (Owner, 2026-12-15, replacing "popups
  before the others' moves"). The next unit becomes active only when it can take
  orders. A message said over the map plays right after the event it describes,
  in either group of moves (Owner, 2026-12-15, replacing "messages before
  moves"), so publish the event before its caption. The owner chose the order;
  the times are ours, with no Civ III source. What a city has built is said
  over the map without holding up the turn, and a turn with nothing to show
  hands over the next unit at once. Map controls are locked
  meanwhile. A click or Space skips one item and Esc skips the rest, and the
  clock stops while a screen is open. Esc during our own moves ends only those.
  This is presentation only and changes no rule, roll or save.
- **Standing orders move last in our turn** (Owner, 2026-12-15;
  `Simulation::end_turn`, `continue_orders_of`). A person orders all their
  active units first. Their go-to, patrol, connect and repeated bombard orders
  then carry on when the turn ends, with the automated units and before any
  rival moves, on the movement left from that turn. A new go-to still sets off
  at once. Orders that a combat unit interrupts are checked again after the
  others have moved, so the unit is offered for orders as the next turn opens.
  Computer seats are unchanged: they carry on after planning their turn. No
  definite Civ III source gives the timing (the manual and game text are
  silent), so this is the owner's choice, not a Civ III fact.

### Recorded exception: AI difficulty stays at Freeciv Normal

The owner decided on 2026-12-11 that Civ III's difficulty levels
(`conquests.biq` DIFF) and Freeciv's AI skill levels do not map cleanly onto
each other, so no mapping is attempted. The AI keeps Freeciv's "Normal" profile
(the hard-coded flags in `ai_economy.rs` and `hunter.rs`), and the difficulty
settings in the UI remain no-ops for AI behaviour. The `ai_cheat_*` and
`ai_restricted_*` effects stay unreachable. The existing use of the game's DIFF
record for maximum anarchy turns is unchanged. The AI's logic is
out of scope for Civ III porting until a definite source supports a replacement;
reopen this exception only on the owner's request.
The owner also decided on 2026-12-11 that the AI keeps paying the difficulty
record's cost factor on production (`ai_cost_percent`, DIFF `cost_factor`).
On 2026-12-15 the owner reopened AI handicaps, to match Civ III only. Research no
longer multiplies by the factor, and hurrying has its own discount (see
"Research" and "Hurrying").
Corruption now follows its rule for computer players (see "Corruption and
waste"), and the food box has the cost factor too (see "Food and growth").

### Recorded exceptions: Civ III evidence pass decisions (2026-12-11)

The owner answered the evidence pass questions on 2026-12-11. The audit and
evidence are in the "CivCraft gameplay audit: Freeciv vs Civ III" doc. Each
item below is an owner decision that wins over Freeciv. Items marked
*pending* are decided but not yet in code, so a mismatch with the current
code is expected until the work lands; implement them under these terms and
cite the source named in each item. Keep other mechanics on the authority
order.

- **Civilopedia mirror.** The Civilopedia text on civfanatics.com counts as a
  definite source, like the in-game Civilopedia, for the values it states.
  Cite the page when using it. Forum posts, wikis and manuals stay
  non-definite.
- **Continental wonders.** Where a `BLDG` record has
  `gain_on_continent`, the wonder acts as that building in every city the
  owner has on the wonder's continent: Pyramids (Granary), Temple of Artemis
  (Temple), Sun Tzu (Barracks), Hoover Dam (Hydro Plant, needs a river),
  Internet (Research Lab). Remove their Freeciv effect rows and the Freeciv
  free advances of the Internet and Newton's College.
- **Wonder effects from BIQ flags and the Pedia.** Copernicus and
  Newton double science in their own city (`doublesResearchOutput`). Remove the
  Freeciv science rows of the Great Library, the veteran row of Magellan's,
  the Apollo map reveal and the United Nations rows. Adam Smith's pays upkeep
  for buildings flagged `tradeInstallation`. Hanging Gardens give +3 content in
  their city and +1 elsewhere, the Oracle doubles the content of Temples,
  Shakespeare's Theater makes 8 citizens content in its city, and J.S. Bach's
  removes 2 unhappy per city on its continent (Pedia mirror). The Colosseum
  gives 2 content and the Temple, Colosseum and Cathedral tech bonuses are
  removed. Courthouse and Police Station give no content (BIQ flags and Pedia
  list none). The Mausoleum (3 content in its city) and Statue of Zeus (a free
  unit every 5 turns) follow community descriptions, an owner choice with no
  definite source; their details need a design pass first.
- **Costs (applied 2026-12-11).** Building and wonder shield costs are the BIQ
  `source_cost` times 10, which matches the Civ III costs found for every
  improvement checked and 19 of 22 wonders. This replaces the provisional
  times-5 scale of the 12 new records and the civ2civ3-style costs. Great Wall
  (300), Great Lighthouse (300), Shakespeare's Theater (450) and Commercial
  Dock (160) differ from community pages (200, 400, 400, 160 vs 16); the
  fixture value wins. Every catalog record except Coinage (Convert, 999) is
  checked in `matched_buildings_follow_the_civ3_biq_records`. Units are
  unchanged.
- **Combat as in Civ III (2026-12-15).** The owner approved matching the
  Conquests program and Civilopedia (`docs/civ3-rules-audit/combat.md`,
  COM-02 to COM-36). This replaces the earlier decisions on City Walls at
  every size, Civil Defense and land attackers, retreat, healing and Army
  defeat by members.
  - *One calculation.* `sim/military/fight.rs` sets up every battle and its
    forecast; the battle, the agent API's odds and every AI read it. Never
    write a second odds formula.
  - *Strength* is the stat times 100 plus one sum of bonuses: terrain (for
    every unit), city size (50 from 7, 100 from 13), the best single building,
    Fortress 50, fortified 25, and a river 25 only when the attack crosses it.
    Walls and Civil Defense are 50 each and only one counts; Walls (the Great
    Wall's too) count up to size 6. Aircraft and missiles meet the same
    bonuses. A Coastal Fortress gives units nothing. Barbarians are fought with 800, 400, 200,
    100, 50, 25, 0 or 0 more by difficulty (an AI always has Regent's 200), and
    the Great Wall adds 100.
  - *A round* is lost by the attacker in `1024 * D / (A + D)` of 1024 draws,
    rounded down, between 1 and 1023.
  - *The defender* is the best defense, a quarter more if fortified, times hit
    points. Units that cannot defend are never attacked: whoever enters the
    tile captures them (a Settler as two Workers) or destroys them (Leaders,
    Armies, aircraft, ships in port).
  - *Retreat*: a unit of two or more moves, or a loaded Army, that falls to
    its last hit point against a slower one rolls once, `own / (opponent +
    50)`. Never in a city, never barbarians, never when it began at 1.
  - *Promotion* that fails its roll comes with the next win before the unit's
    next turn.
  - *Healing* a turn: all in a city with the right building, 2 in another
    city, 1 elsewhere, and on foreign land only with Battlefield Medicine;
    ships not at sea. Armies heal by their share of the maximum.
  - *Attacks*: one a turn without Blitz. *Enslaving*: Javelin Throwers take
    Workers, Privateers and Men-O-War ships, one win in three.
- **Bombardment as in Civ III (2026-12-15).** The owner approved matching the
  Conquests program and Civilopedia (`docs/civ3-rules-audit/combat.md`, COM-37
  to COM-60). This replaces the separate-target model of 2026-12-10, the
  zone-of-control rules of 2026-12-11 and parts of the aircraft exception.
  - *One set of odds.* `sim/military/bombardment.rs` says what a bombardment
    hits and how likely (`Shots`, `bombard_forecast`). The bombardment, the agent
    API and every AI estimate read it. A shot misses `1024 * D / (B + D)` of
    1024 draws, between 1 and 1023. Units defend as in a fight, with no river.
    Walls and a Coastal Fortress defend with 8, citizens, buildings and
    improvements with 16, raised by the same terrain, size, building and
    Fortress bonuses. Hurt units fire at full rate.
  - *One target.* All shots go at one unit, the best defender of those that can
    be damaged (not one without a defense, nor one on its last hit point unless
    the bombardment is lethal). Guns and missiles hit units first; with none
    left, a coin decides between a citizen and a building. Aircraft draw 0 to 3
    (to 4 with more than 4 such units, to 5 with more than 8): 0 a citizen, 1 a
    building, else a unit. One citizen, one building or one tile's
    improvements is the most a run takes. Aqueducts, Hospitals, wonders and the
    last citizen cannot be hit, and an aimed shot at them is wasted. A ship in
    port is missed half as often, except by missiles.
  - *In front.* Walls of a town take every land gun's shots until they fall; a
    Coastal Fortress takes every ship's, at any size. Aircraft and missiles
    pass both.
  - *Cost.* One move and the turn's attack. A Cruise Missile always bombards,
    also when moved onto its target, and is spent.
  - *The defensive shot.* Before an attack on a stack, the strongest bombarder
    of the attacker's own land or sea kind on that tile, not the defender, fires
    once a turn: bare `B` against bare `D`, one hit point, never the last.
  - *Zones of control.* A step past an enemy next to both tiles draws one shot,
    from the strongest: `A / (A + 16 * D)` on bare strengths, one hit point,
    never the last. Land units shoot at land units and ships at ships: those
    with the PRTO flag, in an Army, in a Fortress, or in a town with Walls. A
    Coastal Fortress shoots at ships with 8. A step into an own city or onto a
    friend is not spared. Nothing stops the step. No AI path penalty yet.
  - *Stealth attack.* A submarine attacking two or more ships it sees picks its
    target (`sim/military/stealth_attack.rs`): a person from a list, the
    built-in AI by worth.
  - *Air defenses* answer in this order: SAM Battery, up to 4 anti-air units,
    then fighters on patrol. An anti-air unit kills with
    `AA / (AA + 5 * D * (1 + rank))`, rank 1 for a regular.
  - *Air superiority* (Fighter, Jet Fighter, F-15) covers half the operational
    range and needs a move left. A person's order spends the fighter's moves,
    so it first guards after its next turn begins. One interception, a fight to
    the death, ends the mission and the patrol.
    [Alternate schedules](docs/civ3-rules-audit/targets-counters-and-turns.md#alternate-turns)
    change when units refresh relative to computer moves.
    [Turnless deadlines](docs/civ3-rules-audit/routes-prices-and-timers.md#turnless-timers)
    refresh units and process cities separately from national income.
    [Peer sessions](docs/civ3-rules-audit/movement-refusals-and-sync.md#using-the-peer-api)
    require ordered delivery and a shared snapshot after divergence.
  - *Recon* (every aircraft but the Bombers, and the Helicopter) shows 5×5
    tiles and is never intercepted. *Rebase* reaches six times the operational
    range.
- **Democratic collapse (GOV-08).** After national accounting, sum signed
  war weariness against living contacts at war and divide by all living
  contacts, including peaceful ones. An integer average above 90 starts
  Anarchy in Democracy.
- **Lasting disorder (GOV-09 and GOV-13).** Both Civilopedia effects apply.
  From a city's second turn of disorder a mob may destroy a building: 20%
  (RULE `chanceOfRioting`), times 40% more at size 6 or less, never in the
  capital; wonders, Aqueducts and Hospitals are safe. The third turn under
  Republic or Democracy overthrows the government. The Civilopedia gives no
  number for that and the program has no such rule, so the number is ours.
- **Forced resettlement (GOV-07).** On adopting Fascism every owned city
  loses 1, 2 or 3 citizens by size tier, keeping at least one. Conquest
  applies the same rule after the ordinary capture loss. For trade,
  propaganda and cultural conversion, `transfer_city_because` applies it
  once using the receiving government after the citizens change hands.
- **Celebration (GOV-04 and GOV-05).** Before growth, size 6 or larger,
  no starvation, resisters or unhappy citizens, and strictly more happy
  than content citizens. The benefit applies to shield waste immediately.
  This replaces the extra celebration trade bonus. Republic and Democracy
  get their usual one extra commerce on positive tiles only once.
- **Food and growth (Civ III program reading).** On 2026-12-15 the owner chose
  to match what the Conquests program does (`docs/civ3-rules-audit/economy.md`).
  This replaces the 2026-12-12 Granary that had to be filled once, food carried
  over on growth, production before growth, and the size cap of 16.
  - The box is 20, 40 or 60 (sizes 1-6, 7-12, 13+). A computer player's is
    scaled by the difficulty's cost factor (`ai_cost_percent`), as its
    production is. A Granary never changes the box.
  - Growth empties the box and the rest is lost. A Granary keeps half the box of
    the class just left. Longevity, anywhere in the empire, adds a second
    citizen unless the city is held back at its new size.
  - Past 6 a city needs an Aqueduct or fresh water; past 12 it needs a Hospital
    or Shakespeare's Theater as well. The only limit after that is 255. A city
    held back keeps a full box.
  - Fresh water (`world::has_fresh_water`, the one test) is a river along an
    edge of the city's own tile or through one of its corners, or a lake on or
    beside it. A lake is at most 20 water tiles joined across edges. The
    generator stores lakes as Coast, so never test for `Terrain::Lake`. The
    Hydro Plant and Hoover Dam keep their own river test (`Requirement::River`).
  - Resisters eat nothing. In disorder the store does not change. A city that
    shrinks into a smaller class keeps at most half the new box with a Granary
    and nothing without; a captured city keeps nothing.
  - In a city's turn growth comes before production, which counts the new
    citizens.
  - Code: `urban/cities/growth.rs`. Use `GrowthRules` (seats get it as
    `CityDetails::growth`), `city_growth_box`, `food_after_shrinking`,
    `City::food_eaten` and `CityForecast::food_surplus` for every forecast, and
    do not work these out again. Tests: `urban/cities/tests.rs` and
    `world/fresh_water.rs`.
- **City capture** (`military/capture.rs`). On 2026-12-15 the owner chose the
  program's rules, replacing the 10% building loss. Small wonders and ordinary
  buildings with culture are always lost, great wonders, Aqueducts and Hospitals
  never, and each other building one time in four; a city that flips or is traded
  loses only the first group. The captor takes a city's even share of the
  treasury, halved to size 6 and three quarters to size 12, or all of it with the
  last city. A city loses a citizen unless the captor has people or culture
  there; a city of size 1 without 10 culture is then destroyed.
- **Upkeep (Civ III program reading).** On 2026-12-15 the owner chose to match
  what the Conquests program does (`docs/civ3-rules-audit/economy.md`). This
  replaces the 2026-12-11 community report of one random loss per nation per
  turn, Communism's free 1-gold buildings, and 1 gold per unit in Anarchy.
  - Free units: `GOVT` `freeUnits` -1 frees every unit (Anarchy). Units of
    another nationality and types whose `PRTO` `requiresSupport` is 0 neither
    cost gold nor use free slots. A nation without cities pays no unit upkeep.
  - A building the owner's active wonder gives a landmass (`gain_on_continent`
    in `buildings.toml`) costs nothing there, real copies included.
  - Payment is national, once a turn after every city's income
    (`Simulation::pay_upkeep`): buildings first three times in four, else units.
    A bill the treasury cannot cover empties it and the rest is forgiven
    (`treasury_writeoff`); a short building bill also sells one building, whose
    price is a quarter of the seller's adjusted shield cost, rounded down.
    A short unit bill disbands one unit. A human on
    Chieftain loses only the gold.
  - The building: from a random city, the first with a sellable one, then from a
    random type, the first that qualifies. Never a wonder, Aqueduct, Hospital or
    one that costs nothing now. The unit: the highest score in
    `crates/civcraft-sim/src/sim/unit/disband_choice.rs`.
  - Forecasts and screens use `national_building_upkeep` and
    `national_unit_gold` (seats: `building_gold_under`, `unit_gold_under`).
    Do not total upkeep any other way. Tests:
    `finance/economy/upkeep_tests.rs` and `unit/disband_choice.rs`.
- **Granary helpers.** The Granary's "has Granary" test is
  `Simulation::city_has_granary`; a city's food box is `city_growth_box`.
- **Technologies.** Capturing a city grants no technology. The human
  chooses Philosophy's free advance among the era's available advances; the
  AI keeps its own choice. The human is asked through an advisor popup (`Prompt::FreeAdvance`; wording is provisional, no `script.txt` tag is known); if unanswered, the next research turn picks automatically.
- **Villages** (VIL-01–03). Use the Conquests 20-outcome difficulty
  table, adjusted for Expansionist, with ineligible rewards rerolled.
  Gold is 25 before turn 50 and 50 thereafter. Hostile villages spawn
  at most three Warriors and leave no aggressive camp. Mercenaries use
  PRTO availability and global counts (VIL-05). A nation without a copy
  counts once if eligible regardless of local resources. Only Warrior and Horseman
  qualify in stock Conquests. Advances go at most four levels deep except
  for the current research fallback. Apply the technology value plus a roll below 100.
- **Map size buckets.** The tech rate (`WSIZ` `tech_rate`) and the
  cultural victory target follow the world-size record closest to the actual
  tile count instead of the current area bucket.
- **Future tech cost.** Use `RULE` `future_tech_cost` (400), not 300.
- **Mausoleum and Statue of Zeus (applied 2026-12-11).** Follow the printed
  Conquests manual and community text (no definite source; the Civilopedia
  mirror has no entry; owner decision). The Mausoleum gives 3 content in its
  own city only (`mausoleum_of_mausolos` row in `engine_rules/effect_table.rs`;
  never obsolete, as its BIQ record). Zeus produces a free Ancient Cavalry
  unit every 5 turns, the first 5 turns after completion
  (`Simulation::wonder_gifts`, saved; `advance_wonder_gifts` in
  `crates/civcraft-sim/src/sim/urban/wonder_gifts.rs`, run each end turn).
  The unit needs support like any other (BIQ `requiresSupport` 1): on
  2026-12-15 the owner chose to match Civ III, replacing the free unit. A
  full clock waits while a foreign unit holds the city tile or the Ivory is
  cut off, and the unit comes the turn that ends (WON-07). It stops when its
  owner learns Metallurgy (BIQ obsolescence); a captured Statue pays the
  captor. The Freeciv Walls/Courthouse content rows, Zeus's military-content
  and upkeep rows, the AI valuation of those, and the `incite_city` Mausoleum
  clauses are removed. Spec:
  `docs/superpowers/specs/2026-12-11-mausoleum-and-zeus-design.md`. Tests:
  `wonder_gifts::tests` and
  `the_mausoleum_makes_three_content_in_its_own_city_only`.
- **Wall Street (ENV-05).** Interest is 5% of the treasury the turn opens with,
  before deals and city income, at most 50 gold. Building it needs five owned
  Stock Exchanges and one in its city (BIQ); they are not counted again when it
  pays. Code: `treasury_interest` in `crates/civcraft-sim/src/sim/finance/treasury_news.rs`
  (also used by the preview in `client_views/domestic.rs`); the requirement is
  in `buildings.toml`. Tests: `turn::wall_street_tests`.
- **Knights Templar (applied 2026-12-12).** Produces a free Crusader in
  its city every 5 turns, starting 5 turns after completion, with no resource,
  until its owner learns Steam Power (BIQ obsolescence). Same treatment as
  the Statue of Zeus: the unit needs support (BIQ `requiresSupport` 1), the
  owner's 2026-12-15 choice to match Civ III, replacing the free unit. Sources are
  community and the manual. Code: the shared
  `advance_wonder_gifts` in `crates/civcraft-sim/src/sim/urban/wonder_gifts.rs`,
  clock in `Simulation::wonder_gifts` (saved), `crusader`
  (a `wonder_created` unit cities cannot build). Tests: `wonder_gifts::tests`.
- **Army combat formula (applied 2026-12-12).** An Army's attack (and
  defense) is the fighting member's own value plus the sum of the same stat
  over its loaded members divided by N, rounded down: N is 6, or 4 for an
  owner with an active Military Academy small wonder
  (`has_active_wonder(owner, Building::MILITARY_ACADEMY)`). The source is
  CivFanatics "The Basics of Armies", a community source adopted by the owner;
  [COM-17](docs/civ3-rules-audit/production-and-academy.md#com-17-military-academy)
  confirms the stock odds routine uses a sixth in both cases. Keep four
  as a provisional estimate under the Civilopedia priority rule. All
  members count toward the total until the battle ends (2026-12-15). The bonus is a
  flat addition to the member's base stat (the unit's attack or defense
  value), applied before the sum of percentage bonuses, as a Civ III stat
  would be.
  Implementation: `army_combat_profile` and `army_stat_bonus` in
  `crates/civcraft-sim/src/sim/military/armies.rs`, injected at the base stat
  when a fight is set up (`crates/civcraft-sim/src/sim/military/fight.rs`); the displayed and ZOC
  values use `army_attack_value` / `army_defense_value`. Members still fight
  one at a time with the shared hit point pool. The Military Academy city can also
  produce empty Armies directly (Great Leaders exception, owner 2026-12-12).
- **Research results kept as is (2026-12-12).** Scientist 3 and taxman 2 match
  community sources. The entertainer stays 1 luxury (sources conflict between
  one happy face and 2 luxury). Wall Street, Knights Templar and the Army
  formula above are the only changes from that pass. The Factory and power plant
  bonuses and the Nuclear Plant meltdown were decided and applied the same
  day (next two items).
- **Factory and power plants (applied 2026-12-12).** Shield bonuses follow the
  Civilopedia mirror (civfanatics.com/civ3/civilopedia/improvements) and the
  CivFanatics power plant guide: Factory +50%, Manufacturing Plant +50%, Coal,
  Hydro and Solar Plant +50%, Nuclear Plant +100%, all added on the city's
  base shields (32 base with Factory, Coal and Manufacturing Plant = 80). A
  plant gives its bonus only with a Factory and only once, never again for the
  Manufacturing Plant; the Manufacturing Plant needs a Factory but no plant.
  Hoover Dam's virtual Hydro Plant (continent rows) also needs the city's
  Factory and steps aside for any real plant. Rows are in
  `engine_rules/effect_table.rs`; the dead `city_build_slots_*` rows were
  deleted. Tests: `shield_bonuses_add_and_plants_need_a_factory` and
  `hoover_shield_bonus_reaches_the_owners_factory_cities_on_its_continent`
  in `finance/output_effects.rs`.
- **Nuclear Plant meltdown (ENV-03).** Each turn a city with a Nuclear Plant is
  in civil disorder it has a 10% chance of a meltdown, which replaces the 50%
  and full blast of 2026-12-12. It loses half its citizens, rounded down, and the
  land around it is polluted. Buildings, units and improvements are spared. The
  owner, and anyone seeing the city, gets a notice. Checked against the previous disorder
  flag before the update in `production.rs`. See the meltdown tests in `nuclear.rs`.
- **Disease (ENV-04).** Each worked Flood Plain (until Sanitation), Jungle or
  Marsh tile strikes a city above size 1 with (size + 1)/512 a turn. A second
  citizen dies the next turn, and the sickness then goes on with (size + 1)/128.
  Military units fortified there outside a city die with one chance in 1,000.
- **Victory and score** (VIC-01–07). Apply the Civilopedia threshold of
  70 percent of land including Coast and 70 percent of people. Count happy
  citizens twice and content citizens and specialists once. Exclude resisters. Rank by the
  unrounded average. The UN interval is eleven turns with up to three candidates.
  For standard contests the winner of an early victory earns remaining
  calendar years times the difficulty multiplier once. Titles advance
  every 250 points through 3250. Stock GAME disables plague (VAL-03).
- **Still open.** Scenario victory options,
  scenario plague settings, and the approximations in
  `docs/CIV3_RULES_AUDIT.md` need more evidence.

### Recorded exception: buildings over pollution (map drawing)

The owner decided on 2026-12-15 that buildings draw on top of pollution and
craters. Civ III Conquests does the opposite: its map routine draws
contamination over buildings and under resource icons. In a side-by-side test
that order hid airfields, mines and villages, so the owner chose readability.

CivCraft draws, from the ground up: roads, craters, pollution, buildings
(villages, mines, forts, colonies and ruins, then airfields), resource icons,
cities. Pollution still shows around a building, so a tile that needs cleaning
can be recognized. Do not "correct" this to the Civ III order. The order is
`MAP_LAYERS` in `src/client/maps/map_layers.rs`, covered by
`water_roads_city_and_pollution_order_is_explicit`.

### Recorded exceptions: terrain drawing (2026-12-15)

The owner compared these with Civ III Conquests in screenshots and chose to
differ. They change drawing only. Do not "correct" them to the Civ III rule.

- **Rivers keep one drawing order.** CivCraft draws channels over trees and
  hills and under roads, and river mouths under trees and hills. Civ III draws
  most rivers over roads, but under everything where they touch a city,
  mountain, volcano, village or other structure. That hid a stretch of river
  under jungle beside a village, so it looked cut in two. The order is
  `MAP_LAYERS` in `src/client/maps/map_layers.rs`.
- **Wide beaches only on open grass.** The grass and coast sheet has a second
  beach style whose water reaches farther inland. Civ III also uses it under
  forest, jungle, marsh and rivers, where trees overhang the water and hide the
  sand. CivCraft limits it to bare grass without a river, on about 21% of those
  beach edges. See `open_shore` and `WIDE_BEACH_PERCENT` in
  `src/client/resources/tileset/ground/repeats.rs`.
- **Mountain snow starts closer to the equator.** Civ III flags snow per
  mountain, and its two Earth maps have none within 70% of the way to a pole.
  Genesis has few mountains beyond that, so CivCraft starts halfway and covers
  every mountain from 70%. Volcanoes get no snow from latitude, at the owner's
  request. See `snowcapped` in
  `src/client/resources/tileset/overlay_variants.rs`.
- **City ruins show the size of the lost city.** `destroy.pcx` has a small, a
  medium and a large pile. CivCraft uses them for cities of up to 6, 7 to 12,
  and 13 or more citizens. Civ III appears to pick one of three at random,
  which could leave the largest pile after a small town; that reading of the
  program is not confirmed. The owner chose this from the art, without a
  screenshot comparison. See `ruin_size` in
  `crates/civcraft-sim/src/sim/military/raze.rs`.

## Computer players

A computer seat is run by the classic AI (`ControlMode::Ai`) or by a
registered agent (`ControlMode::Agent`), in two layers. The design is in
[`docs/superpowers/specs/2026-12-12-ai-interface-design.md`](docs/superpowers/specs/2026-12-12-ai-interface-design.md).
To write a new agent, start with [`docs/WRITING_AN_AGENT.md`](docs/WRITING_AN_AGENT.md).

- **Inner `Brain`** (`crates/civcraft-sim/src/sim/state/brains.rs`,
  crate-private). Rule code asks `Simulation::brain(owner)` for each computer
  decision. `ClassicBrain` forwards to the classic AI; `AgentBrain` runs the
  seat's agent.
- **Outer `SeatAgent`** (`civcraft_sim::agent_api`, public). A new AI
  implements this in `crates/civcraft-agents` and registers in `AGENTS` under
  an id that is never reused. It sees only a `SeatView`, which holds what a
  person in the seat could know, and acts only through validated `Command`s.
  It uses `agent_api` alone and never names `Simulation`; the layering test and
  a source scan in `tests/scripted.rs` enforce this. It keeps what it
  remembers in its saved memory slot (at most 64 KiB, `MAX_MEMORY_BYTES`).

In rule code, choose the seat predicate by meaning (`state/seats.rs`):

- `is_computer_controlled` (classic or agent): a rule for every computer
  player, such as difficulty handicaps, "no person to prompt" and "the other
  side is not a person". When unsure outside `sim/agents/`, use this one.
- `is_classic`: only to run classic AI code or read classic AI state.

`Simulation::actor()` is the seat the current command acts for (the seat given
to `apply_for`, otherwise the viewer). Rules follow the actor; events,
notices and views stay on the viewer.

The classic AI stays the default until the owner judges a new AI's play
satisfactory and says so (owner decision, 2026-12-12; no automatic test decides
it), and is then to be removed. The owner chooses which AI plays each seat per
game or run. Add no new dependency on it: rule code reaches it only
through `Brain` or an `is_classic` guard, and nothing in `agent_api` is defined
in terms of it.

**Imagining.** `SeatView::imagine` builds a private game from what the seat
knows, which the agent can play forward. It holds no AI, and rivals move only
when the agent moves them. Per agent seat per turn processed (one `end_turn`
call: the answers given while the turn ends, the seat's next turn and the
answers after it), shared by every imagined game and copy, and renewed when
the next `end_turn` starts. The spending is not saved, so an answer asked
between `end_turn` calls (after the person's own command) can have more budget
in a loaded game:

| Work | Limit |
| --- | --- |
| Imagined turns advanced | 10 |
| Games built (each copy counts) | 32 |
| Commands sent to imagined games (refused ones count) | 10,000 |

`Simulation::set_imagining(false)`, or `headless_sim --no-imagine`, switches it
off for every agent; `imagine` then returns `None`, so agents must cope without
it. The setting is not saved.

Agents run headless (`--seat-agent SEAT=NAME`, see
[`docs/HEADLESS_ANALYTICS.md`](docs/HEADLESS_ANALYTICS.md#agent-seats)); the
desktop client refuses a save with an agent seat.

## Comparison source checkout

The Freeciv source submodule at `reference/freeciv` tracks the public upstream
`main` branch. It is the gameplay authority for mechanics that no definite
Civ III source settles (see the authority order above); the pinned revision
recorded in the port plan governs what CivCraft ports. Consult it for any
gameplay logic, formula, or state transition not settled that way. Content records (units, buildings,
civilizations) still come from Civ III, and Freeciv's content does not replace
them. For example, the Civ2Civ3 unit rules are in
`reference/freeciv/data/civ2civ3/units.ruleset`; the Civ III unit catalog
overrides its unit identities and values.

## Checking regressions and reports

For behavior-preserving refactors, generate the reference set on the original
revision and the candidate set on the changed revision. Use fresh directories
outside the checkout. Run the comparison on the candidate revision.

```sh
scripts/split-baseline.sh generate /tmp/civcraft-before
scripts/split-baseline.sh generate /tmp/civcraft-after
scripts/split-baseline.sh compare /tmp/civcraft-before /tmp/civcraft-after
```

Each set includes six Genesis campaigns (60 and 540 turns at seeds 42, 7 and
99) and three scripted scenarios. Investigate any missing evidence or changed
outcome. CI runs `python3 scripts/test_split_baseline.py` with synthetic reports.
Run the actual campaigns separately when checking gameplay equivalence.

For one suspect report, run
`cargo run --offline --bin report_read -- reports/game.json --verify`.
This checks evidence structure. Read `run.status` for the outcome. For disk
pressure, preview reclaimable space with
`cargo run --offline -p civcraft-tools --bin report_cleanup -- --directory reports --dry-run`.
See [report storage](docs/REPORT_STORAGE.md) before deleting anything.

## Running the desktop game

From the directory containing `Cargo.toml` and `.cargo/config.toml`, use
`cargo play` for a release build with desktop audio. Set `CIVCRAFT_SOURCE_DIR`
to the Civilization III installation before launching the game.
Pass game flags directly after `play`, without an extra `--`.

```sh
cargo play --help
cargo play --tileset snoopy-greener
```

The help command exits before opening a window or loading assets. For offline
builds, put the Cargo option first, as in `cargo --offline play --help`.
Use the in-game menus for world setup. Use `headless_sim` for scripted world
options. For UI captures and scene watching, follow [UI review](docs/UI_REVIEW.md)
because `cargo play` does not enable the `ui-review` feature.

## Choosing the right test path

**Owner direction for AI tuning (2026-12-15).** Start with a decision-level
test, then a short scenario or a few turns from a saved position. Put a wall
time limit on trials whose cost is uncertain. Before starting or resuming a
simulation workload that could take an hour or more, explain what question
it would answer, why a shorter test cannot answer it, the estimated runtime
and when you will stop. Wait for the owner's explicit approval for that run.
Count the whole batch, including parallel jobs and repeats. This applies to
the broad suites below as well. Report which checks were left out.

Use the narrowest test path that exercises the behavior being changed:

- Simulation rules, turn processing, AI behavior, or deterministic gameplay
  scenarios: use the headless simulator. Prefer a registered scenario for a
  reusable regression and `--load-campaign` for an elaborate saved starting
  state. See `docs/HEADLESS_ANALYTICS.md`. `scripts/run-scenarios.sh` runs
  the whole registered suite at seed 42, each scenario for its own intended
  length, and exits non-zero on any failure; use it after a gameplay or AI
  change that may reach scenarios beyond the one under review.
- Headless executable arguments, exit status, and report contracts: add an
  `assert_cmd` integration test under `tests/`. Do not duplicate engine-rule
  assertions at the CLI layer.
- For frame stutter, end-turn pauses or autosave delays, follow
  [Desktop profiling](docs/DESKTOP_PROFILING.md). With a complete Civ III
  installation, run the release desktop build with `--desktop-profile PATH`
  using a fresh JSONL path. Use `--smoke-test --smoke-turns 5` for repeatable
  turns. Measure autosaves in interactive play with `--autosave true`
  because automated runs disable them. Quit normally and check the final
  `end` record for dropped samples before comparing runs. Use `total_ms`
  for turn latency because stages overlap. If `worker_ms` dominates, use
  headless `--profile-turns true` to investigate simulation costs.
- Rendering, layout, screenshots, or visual regressions: use `--ui-review`.
  Compare against an explicit baseline for regression work; never update a
  baseline implicitly. Run it only when `CIVCRAFT_SOURCE_DIR` is set and points
  to a complete Civ III installation. Otherwise skip visual testing, report the
  missing prerequisite, and do not describe the skipped review as passing. See
  `docs/UI_REVIEW.md`.

Run the regular Rust suite locally with Cargo:

```sh
cargo test --workspace --all-targets
cargo test --workspace --doc
```

Use focused test filters while iterating. Run the broader commands before
hand-off when the change warrants it. Keep the separate `cargo test --workspace --doc` step
because `--all-targets` does not run documentation tests. Nextest is for CI:
CI runs `cargo nextest run --workspace --profile ci --all-targets` using
`.config/nextest.toml`, followed by `cargo test --workspace --doc`.

Run headless simulations in release mode: use
`cargo run --offline --release --bin headless_sim -- ...` or a freshly built
`target/release/headless_sim`. This applies to simulation analysis, scenario
runs, and profiling. Use a debug build only when debug-specific diagnostics are
needed; explain that choice before starting the run. The Cargo test commands
above remain unchanged. Choose the shortest scenario or turn count that reaches
the behavior under review. Use focused fixtures for late-game transitions;
reserve 200-turn runs for questions that need long-term simulation evidence.

For rebuild-heavy iteration, `--profile fast-release` (`cargo run --offline
--profile fast-release --bin headless_sim -- ...`) rebuilds about 2.7 times
faster than `release` after a `sim` edit (16 codegen units, same thin LTO) and
produces the same scenario reports. On a 200-turn run it was within noise of
`release`, but that is one workload on one machine: use `release` for
profiling, absolute timings and final verification, and compare timings only
within one profile.

For analytics review, start with `report.json` findings and the named summaries
under `analytics.metrics` (`government.nations`, `government.recent_changes`,
`diplomacy.relationships`, and `diplomacy.recent_activity`). Follow their evidence
references into the sidecars instead of dumping full JSONL streams. Default
`--report-detail lean` output includes important adapter changes, compact events,
and full snapshots at checkpoints and finding boundaries. Read
`evidence.changes` for the change stream. Use `--report-detail verbose` for full
per-boundary snapshots and every selected event. Analyzers receive all collected
events and full snapshots in either mode. Verbose evidence uses lossless deltas
and shared values. Retrieve full snapshots with
`cargo run --offline --bin report_read -- report.json --turn N`;
use `--stream events --sequence N` to retrieve an event. Do not parse encoded
verbose sidecars as standalone snapshots/events; keep the report and all
sidecars together.

Use `jq` for entity, domain and turn-range queries, projections, grouping and
comparisons. Decode verbose evidence with `report_read` first; query lean change
streams directly. Prefer reusable `jq` recipes over adding a custom query layer
unless a demonstrated need cannot be handled clearly with these tools. Match
diplomatic events against any participant, not just the initiating player.
For example, inspect government/diplomacy events involving civilization 2:

```sh
cargo run --offline --bin report_read -- report.json --stream events |
  jq -c --argjson nation 2 --argjson start 90 --argjson end 160 '
    select(.turn >= $start and .turn <= $end)
    | select(.source == "government" or .source == "diplomacy")
    | select(any(.entities[]?; .kind == "civilization" and .id == $nation))
    | {turn, phase, sequence, kind, payload}'

jq -c --arg owner "2" '
  .turn as $turn | .changes[]
  | select(.provider == "governments" and .key == $owner)
  | {turn: $turn, before, after}' "$(jq -r '.evidence.changes.path' report.json)"
```

Start with lean mode for general reviews. Choose verbose mode when the question
requires exact per-turn food, research progress, treasury, movement, work
countdowns, or every government decision; when a missing intermediate snapshot
blocks a diagnosis; or when validating an adapter or compaction rule. Rerun the
same seed/world settings or saved campaign with a focused turn range and relevant
providers/domains. Check coverage and retention metadata before treating an
absent record as an absent action: verbose mode still honors trace filters and
limits, and cannot expose uninstrumented actions. Enable `--profile-turns true`
separately when investigating execution cost. See `docs/HEADLESS_ANALYTICS.md`
for coverage and retention semantics.

### Where Rust unit tests live

- Up to about 300 lines of tests: an inline `#[cfg(test)] mod tests { ... }` at
  the end of `foo.rs`.
- Longer: `foo/tests.rs`, declared from `foo.rs` as a plain `#[cfg(test)] mod tests;`.
  Do not add `#[path]` attributes; use the default `foo.rs` + `foo/` layout so a
  module's tests sit next to the module they test.
- `crates/civcraft-sim/src/sim/tests/gameplay/` only for checks that span
  subsystems; root `tests/` only for executable/CLI contracts.
- Build test worlds from `crates/civcraft-sim/src/sim/fixtures` (for example
  `Simulation::flat_world`, `Simulation::empty_grassland_world` and
  `Simulation::east_by`) instead of copying local setup helpers.

### Headless scenarios and saved campaigns

Registered gameplay definitions and their catalog belong in `crates/civcraft-scenarios/src/scenarios`.
Use `crates/civcraft-sim/src/sim/fixtures` for typed state preparation, and keep private rule assertions
in ordinary source-adjacent `tests` modules under `cfg(test)`. Shared simulation
checks enter through `sim::tests::gameplay`; subsystem helpers belong under their
local `tests` module. Keep root `tests/` for executable/CLI contracts. The headless
runner owns all full
turn advancement, including preparatory turns requested by scripted actions.
Scenarios reach state-mutating rule steps only through the `sim::drive::Drive`
trait (import it explicitly); keep those `Simulation` methods `pub(in crate::sim)`
and add a wrapper there rather than widening them to `pub(crate)`. Read-only
queries may stay `pub(crate)`.
See `docs/SCENARIOS.md` for the scenario architecture.


List and run registered scenarios without creating a graphics context:

```sh
cargo run --offline --release --bin headless_sim -- --list-scenarios
cargo run --offline --release --bin headless_sim -- \
  --scenario campaign-readiness-presets --seed 42 --turns 1 \
  --report /tmp/civcraft-readiness.json
cargo run --offline --release --bin headless_sim -- \
  --seed 42 --turns 200 --save-campaign /tmp/civcraft-seed42-t200.save \
  --report /tmp/civcraft-seed42-t200.json
cargo run --offline --release --bin headless_sim -- \
  --load-campaign /tmp/civcraft-seed42-t200.save --turns 50 \
  --profile-turns true --report /tmp/civcraft-late-check.json
```

Every profiled run (`--profile-turns true` or `timing`) prints a ranked table of
spans by self time and the top operation counts to stderr, and stores the same
totals as `profile_summary` in the report. To compare two profiled reports
(for example before and after a change), use:

```sh
cargo run --offline --release -p civcraft-tools --bin profile_diff -- /tmp/before.json /tmp/after.json 25
```

Match the workload and profiling mode on both revisions. Keep the checkpoint
immutable because `profile_diff` compares only its recorded path. Reserve
`--allow-mismatch` for intentionally comparing different workloads.

Spans shown by `profile_diff` are only the ones wrapped in `profiler.scope(...)`.
Differences under about 10% on small spans are host noise; compare operation
counts for exact evidence. Use `ramp_report` for turn-ramp summaries across
the whole run.

For late-game performance profiling or AI unit/economy iteration, create a
campaign checkpoint once (unprofiled `--release`, up to the era of interest)
with `--save-campaign` and replay focused 20–50 turn windows with
`--load-campaign` instead of re-running from turn 1. Use an earlier checkpoint
(e.g. turn 200) when testing AI planning changes whose effects accumulate before
the endgame, or a later checkpoint (e.g. turn 350+) for pure endgame profiling.
Regenerate the checkpoint if the save schema changes, and run a full campaign
pass only for final verification.

Require a zero exit status and inspect `summary.scenario_checks_passed`,
`summary.scenario_checks_total`, and every entry under `run.scenario.checks`.
Failed scenario checks make the command fail after it publishes the report.
Use `ScenarioKind::Runtime` with an explicit version for scenarios that exercise
normal campaign turns. Choose control and runtime-world provenance explicitly.
Build the fixture with `WorldBuilder` before the initial snapshot, track the
exact entities by ID, and let the headless runner advance the game. Observe
state after each turn and evaluate required outcomes in `finish`, including
when the run ends early. Inspect `run.scenario.observations` for diagnostics.
Scripted command regressions can use scenario actions after tracing is attached.
Keep reusable setup in simulation-level helpers. See
[`docs/HEADLESS_ANALYTICS.md`](docs/HEADLESS_ANALYTICS.md#scenario-inputs) for
the builder and registration examples.

For focused screenshot galleries and visual review, see `docs/UI_REVIEW.md` and
the `--ui-review` instructions in `README.md`. The review flags need a build
with the `ui-review` feature (`cargo build --offline --release --features
desktop-audio,ui-review`); normal builds refuse them. For a visual regression
comparison, supply both the current output and an explicit baseline:

```sh
./target/release/civcraft \
  --ui-review /tmp/civcraft-ui-current \
  --ui-baseline /path/to/civcraft-ui-baseline \
  --ui-min-similarity 0.99 --window-size 1376x774
```

Treat a missing baseline, dimension mismatch, similarity below the threshold,
or any failed report check as a failure. Review generated `*-diff.png` files
and the `baseline_similarity` values in `report.json`. Do not copy current
captures over the baseline unless the user explicitly approves a baseline
change.

For this checkout, the Civ III art source is available at
`$HOME/Documents/projects/CivCraft/source`. Set it before launching any game
window or screenshot/visual-review run:

```sh
export CIVCRAFT_SOURCE_DIR="$HOME/Documents/projects/CivCraft/source"
```

Before launching `--ui-review`, verify that the configured installation has
the required terrain assets:

```sh
test -n "${CIVCRAFT_SOURCE_DIR:-}" \
  && test -d "$CIVCRAFT_SOURCE_DIR/Conquests/Art/Terrain"
```

If that preflight fails, do not run `--ui-review` or a baseline comparison in
that environment. Continue with applicable headless and Rust tests and state
that visual testing was skipped because the Civ III installation was not
available. Do not substitute fallback, generated, or partial assets for an
authoritative visual baseline.

## Checking map-generation goldens

Campaigns use Civ III's horizontal map topology and 36×48 tile preset. All
campaign maps wrap horizontally and have bounded polar edges. Generate maps
with the desired dimensions from the start; changing `sim.map_wrap` after
generation leaves arrays inconsistent.

`tests/fixtures/freeciv_mapgen_vectors.tsv` contains raw Freeciv 3.3.90.14-dev
(eb8c703) terrain, altitude, extras and starting locations for historical
comparison only. It is not the Civ III target. The parity test checks the
unmodified legacy generator against this file.
`tests/fixtures/civcraft_mapgen_vectors.tsv` contains checked CivCraft output
using the Civ III resource catalog. Resource placement changes extras and
starts, so keep these goldens separate from the native reference.

The historical generator is no longer distributed with this repository. If a
fixture must be replaced, reproduce it independently with the exact recorded
Freeciv revision and reference Civ2Civ3 data. The reference server binds
localhost even without clients, so sandboxed runs may need desktop/network
approval. Unit goldens do not validate rendering.
