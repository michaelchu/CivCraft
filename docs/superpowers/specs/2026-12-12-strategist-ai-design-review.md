# Review: Strategist AI Design (`2026-12-12-strategist-ai-design.md`)

Reviewed against `origin/claude/sleepy-babbage-gk2iwd` (`d29f01cc`) and the implemented Part 1 `agent_api` on `main`.

## Overall Assessment

The architecture is clean and disciplined:
- The three-layer split (**Strategy → Plans → Tactics**) with an explicit review cadence (`REVIEW_TURNS`), early triggers, and versioned binary memory fits `SeatAgent` well.
- The three classic AI faults (never-expiring war plans, government flip-flops, unassigned armies) are explicitly designed out.
- Centralizing constants and gating on staged scenarios + 12-seed full-game invariants + `--no-imagine` A/B testing gives a strong tuning loop.

Before approving for implementation, address the following gaps, formula bugs, and view requirements.

---

## 1. Missing Gameplay Policies Required by Evaluation Gates

- **Tax / Science / Luxury sliders (`SetRates`), disorder, and specialists (`WorkCityTile`, `Specialist`):**
  Evaluation requires *"no city in disorder more than 2 turns in a row"* and *"at most `MAX_UPKEEP_LOSSES` (3) forced upkeep losses"*, and `Recover` triggers on debt or disorder. However, there is no policy for setting rates or assigning entertainers/taxmen/scientists. Add a concrete slider + happiness/specialist rule.
- **Exploration / scouting:**
  E3 (settling), E5 (campaign targets), and E11–E14 (meeting rivals) all depend on uncovering the fog, yet there is no exploration plan or scout assignment (which also interacts with the anti-goal *"no military unit unassigned at the end of a turn"*).
- **Research selection:**
  Strategy lists *"research direction"* and Step 3 mentions research, but there is no equation or rule for choosing which `Tech` to research (for example, scoring available advances by E9's category weights for what they unlock, divided by `tech_cost`).
- **Tactical combat completeness (bombardment, air, healing, naval):**
  - **Bombardment & air units:** E1/E2 only model direct attacks where the attacker can die (`V_self` loss risk). Artillery/catapults (`Bombard`) and aircraft (`Recon`, `AirSuperiority`, `Bombard`, `Rebase`) soften defenders without dying and are central to running intelligent campaigns with existing units.
  - **Wounded units:** Add a rule for healing in place or retreating to a friendly city before rejoining a campaign.
  - **Amphibious campaigns:** E5 mentions *"or by sea with transports we own"*, but there is no transport-loading or naval-escort plan. Either scope v1 campaigns to land (explicitly deferring amphibious invasions to a follow-up step) or define transport/escort assignment in the Plan layer.

---

## 2. Formula & Edge-Case Bugs (E5, E6, E8, E13, E14)

- **E5 (`K ≥ UNSEEN_MARGIN · defenders_seen`) with 0 visible defenders:**
  If a remembered rival city is out of live sight (`defenders_seen == 0`), `UNSEEN_MARGIN · 0 = 0`, so any single unit passes the launch check.
  - Floor `defenders_seen` at `1` (or a size-based garrison estimate when the city is not in live sight).
  - Clarify how *"best remaining defender"* advances when summing `P_win` (for example, popping a defender each time cumulative `P_win` crosses `1.0`).
- **E6 (`abort` on `K < defenders_seen`):**
  Apply the same minimum assumed garrison floor before the marching force gains live sight of the target city, or gate the `K < defenders_seen` abort check on live sight.
- **E8 / E13 (`M_r = our_military_strength / rival_r_strength_seen`):**
  Divides by zero when rival `r` has been met but none of its units are currently seen. Add a non-zero floor (e.g., minimum strength or city-count estimate).
- **E13 (`WARS_WEIGHT · wars_already_fought`):**
  Counting the *current* war with `r` penalizes `desire_r` by `0.7` the moment war begins. If already fighting one other war, a surprise attack (`-40` attitude → `+0.8` desire) gives `+0.8 - 1.4 = -0.6 < PEACE_AT`, triggering an immediate peace offer. Change `wars_already_fought` to **other active wars** (`wars_other_than_r`).
- **E14 (`ATT_AGGRESSION · aggression_r`):**
  Clarify that this is an **effective attitude offset** inside E13 (`att_eff = att_r - ATT_AGGRESSION · aggression_r`), not subtracted from stored `att_r` every turn (which would pin every neighbor's stored attitude to `-100`).

---

## 3. `SeatView` Additions & Imagined-Game Scope

- **Missing from `View additions`:**
  - **Known-tile iteration:** `SeatView` currently exposes only point lookups (`tile(x, y)`) and hides map dimensions. E3, E7, and scouting need a `known_tiles()` iterator.
  - **Diplomatic events for E12:** Tracking *"r broke a pact"*, *"a deal completed"*, *"r gave us a gift"*, and *"r declared war on us"* (vs. Mutual Protection Pact) cleanly requires a per-seat diplomatic event feed on `SeatView` rather than inferring them from state diffs.
- **Imagined-game usage:**
  Currently, city-site tie-breaking (`SITE_IMAGINE_TURNS = 5` in E3) is the only place `ImaginedGame` is used. If lookahead is also intended for **military campaigns** (for example, simulating a 1–2 turn assault and rival reply via `apply_as` before committing), specify where in Campaigns/Tactics it runs; otherwise Step 7's `--no-imagine` A/B check only tests E3 site tie-breaking.

---

## 4. Recommendations on the Spec's Open Questions

- **Combat powers in `SeatView`:** Yes—expose a fog-filtered `combat_powers` query on `SeatView` rather than duplicating CivCraft's modifier math in `civcraft-agents` (which invites drift).
- **Order of work (Economy before Campaigns):** Keep **Economy → Defense → Campaigns**. Campaigns without working production, workers, and sliders stall in full games, and staged scenarios allow isolated campaign testing as soon as Step 5 starts.
- **Name and ID:** `strategist` / `AgentId(2)` is clear and unambiguous.
