# AI interface: swappable computer players

Status: **approved and implemented** (2026-12-12). Written that day against `main` at `46c36694`.

This is the first of two projects. The second is the new AI itself, designed separately.
It builds on [`AI_BRAINS_PLAN.md`](../../AI_BRAINS_PLAN.md) ("the plan"). Read both. Where
they differ, this document wins. Where this document says nothing, the plan stands,
including its phase details, call-site lists and risks.

## Intent

The owner wants to write a new AI from scratch, and to be able to experiment with several
AI implementations later. The current AI has structural faults (war plans that never
expire, government flip-flops, armies with no job) that are easier to design out than to
patch. So the game must stop caring which implementation runs a computer seat.

## Goals

- The current AI ("classic") runs as one implementation among several and plays exactly as
  it does today.
- A new implementation plugs in without editing game rules. It lives in its own crate.
- A new AI sees only what its seat could see as a human, and acts only through the same
  validated `Command`s.
- An agent can plan ahead by playing an imagined game built from what its seat knows.
- Different implementations can play each other in one headless game, so they can be
  compared on the same seeds.

## Non-goals

- Designing or building the new AI's decision-making.
- Rewriting or improving the classic AI.
- Desktop UI for choosing an AI, and playing against one (a later stage, below).
- Asynchronous or networked agents.
- Changing what barbarians or human-unit automation (auto-explore, auto-work, city
  governor) use: they stay on classic code.

## Anti-goals

These would make the project a failure even if it compiles and runs:

- An agent can learn something a human in its seat could not.
- An agent's turn moves another seat's random numbers.
- Adding the next AI means touching rule code again.
- The classic AI's play changes as a side effect.

## Approaches considered

| Approach | Trade-off | Verdict |
| --- | --- | --- |
| **A. Two-layer refactor** (the plan): the game asks a per-seat controller for every decision; classic is one controller | Largest change: about 100 `is_ai_controlled` sites and about 90 direct calls into the AI | **Chosen** by the owner: the better architecture for several AI implementations |
| B. Treat the new seat as a human who is not on screen | Much less work, but the game still has a special-cased classic AI and "everyone else" | Rejected: a workaround, not an architecture |
| C. Switch the on-screen seat to the agent and reuse the desktop client façade | Quickest experiment; mixes presentation into the game | Rejected |

## Design

### Two layers, as in the plan

- **Inner `Brain`** (crate-private, full `&mut Simulation`). Rule code asks it for every
  computer decision. `ClassicBrain` forwards to today's functions and adds no logic. The
  classic AI cannot fit a narrow interface and is not rewritten.
- **Outer `SeatAgent`** (public). Every new AI implements this. One adapter, `AgentBrain`,
  connects it to `Brain`.
- `is_ai_controlled` splits into "is this a computer seat?" (rules such as difficulty
  handicaps apply to every computer seat) and "which brain runs it?".

### Changes to the plan

**1. The agent acts one step at a time.** The plan has `take_turn` return a list of
commands. Instead, the agent gets a turn session: it reads the view, applies one command,
learns whether it was accepted, reads the updated view, and continues until it returns.
Combat, exploration and captured cities depend on seeing each result.

A decision caused by the agent's own command (a captured city, an emptied build queue) does
not call `answer` from inside `apply`. It appears as a pending item in the view, and the
agent settles it with a command. Anything still pending when `take_turn` returns gets the
neutral default.

```rust
pub trait SeatAgent: Sync {
    /// The seat's turn. Act through `turn`, then return to end it.
    fn take_turn(&self, turn: &mut SeatTurn<'_>);
    /// A decision the rules need while the agent is not taking its turn.
    fn answer(&self, view: &SeatView<'_>, memory: &mut AgentMemory, prompt: &Prompt) -> Command;
}
// SeatTurn: view() -> SeatView, apply(Command) -> bool, memory() -> &mut AgentMemory.
// It never exposes Simulation.
```

A runaway agent must not hang a game: the session refuses commands past a generous fixed
limit per turn and traces it.

**2. The view answers forecast questions.** The classic AI tries moves on copies of the
game. An agent cannot, because a copy holds hidden state. Instead `SeatView` offers rule
queries computed only from what the seat knows. The first AI needs: what a city yields and
when it will finish its build or grow; what it can build and at what cost; where a unit can
move and the path cost; whether a city may be founded on a tile and what the tile yields;
combat odds against a visible unit; what a technology costs. Add others when an AI needs
them. This project delivers the mechanism and only the queries `Scripted` uses, with their
leak tests; the rest of that list is added with the new AI. A forecast must not differ based on anything the seat cannot see.

So forecasts are computed from what the seat knows, not by calling the real rule on the
full game. A command may then be refused or turn out differently, as it would for a human.
For example, `can_found_at` checks every city, including unseen ones, so the forecast needs
its own filtered check. Each forecast gets a test that hidden state does not change it.

**3. Agents have saved memory from the start.** The planned AI records commitments with
expiry dates, so it cannot be stateless. Each agent seat gets an opaque byte slot that
clones and saves with the game; the agent chooses the encoding and versions it. Adding the
slot changes the save layout once (a save-version bump and new golden bytes, in its own
commit).

**4. Agents are registered, not enumerated.** A `BrainKind` variant per AI would mean
editing the sim for each experiment. Instead a seat stores `Classic` (existing
`ControlMode::Ai`, byte-identical in saves) or a stable numeric agent id. The binary that
runs the game supplies the registry of id, name and implementation when it creates or loads
a game. Loading a save that names an unregistered agent fails with a clear error. Ids are
never reused. `Simulation` is cloned often, so it shares the registry (`Arc` or `&'static`).
The desktop client passed an empty registry until 2026-12-22; it now passes the full one.

**5. New agents live in a separate crate** (`civcraft-agents`), starting with the first
one. The plan made this optional. An agent does not reach `Simulation`; this is enforced by
the layering test, which holds the crate to `agent_api`, and by a source scan in the crate's
tests. The compiler alone does not enforce it, because `civcraft-sim` also exports
`Simulation` publicly through its `scenario` facade.

### Planning ahead (owner decision, 2026-12-12: from the start)

`SeatView::imagine(assumptions)` returns a private **imagined game** the agent can play
forward: read its view, apply commands, advance a turn, and copy it to compare choices. It
takes the same commands and gives the same view type as a real turn, so agent code works on
either.

- It is built up from what the seat knows. It is never a copy of the real game with things
  removed, where one forgotten field would leak.
- What the seat does not know (unseen tiles, rivals' cities, units and research) is filled
  by assumptions the agent can see and change. Rivals are inert: they move only if the
  agent moves them. So it predicts the agent's own development far better than a rival's
  reaction.
- It runs the real rules, with no AI of any kind inside it. Advancing a turn never calls a
  `Brain` or `SeatAgent`, the agent's own included, so it cannot recurse. Decisions for the
  agent's seat appear as pending items in its view, or take the default. That seat keeps the
  rules of a computer seat, such as the difficulty cost factor, so predictions match.
- Moving a rival takes a separate call, `apply_as(seat, command)`, which exists only on the
  imagined game. `apply` still acts for the agent's seat alone, there and in a real turn.
- Its dice have their own seed, and nothing in it touches the real game.
- Nothing hidden seeds it. Known units and cities keep their real ids, so plans map back;
  new ids count on from the highest known one, not the real game's counter. Dice and map
  seeds are fresh. World-wide facts, such as which advances already exist somewhere, come
  only from what the seat knows or assumes.
- It is bounded by a per-turn budget so games stay fast. The budget is shared by every
  imagined game and copy the agent makes in that turn, including in `answer`, where
  imagining is allowed. It counts work, never clock time, so games stay repeatable: 10
  imagined turns advanced, 32 games built (each copy counts), and 10,000 commands sent to
  imagined games (refused ones count). When the turn or answer ends the budget closes, and
  nothing kept from it builds, copies, advances or takes a command.
- Rivals the seat has met keep their name, civilization and starting advances and count as
  alive though it sees nothing of them. A rival it has not met is a nameless nation with no
  civilization or advances. An assumed advance, wonder or faith outside the catalogs is
  ignored.
- The seat's own standing deals, its vassal links (as master or vassal) and the last United
  Nations vote carry over. Left out, by design or for now: relations and deals between
  others; what a rival keeps to itself in its relation with the seat (trust, offers,
  grievance clocks, its embassy and spy, military plans); rivals' research, treasury,
  government and spaceship (the space race starts empty); rivals' trade routes, governors,
  colonies and wonder clocks; a rival religion's founder and holy city; the seat's city
  governors and automation (an agent seat uses neither); when the next United Nations vote
  is due (diplomatic victory is off, so no vote is held); barbarian camps, outbreaks,
  volcano clocks, climate, notifications and the map memory of tiles the seat no longer
  knows. Victory checks and barbarian uprisings are off.

Forecasts that need real rules can run on an imagined game the agent builds once and asks
repeatedly, which keeps them free of hidden information. Small queries, such as one tile's
yield or whether a city may be founded there, stay direct: building a game for each would
break the performance rule.

**This is the riskiest part, so prove it first.** Before the view is designed around it,
build an imagined game from one seat's knowledge mid-game, advance it 20 turns, and measure
the time. If the rules cannot run on a partly known world, or it is too slow to be useful,
stop and tell the owner.

### Fog of war (owner decision, 2026-12-12)

An agent gets the same information as a human in that seat: live sight around its own
units, cities and shared vision, plus remembered tiles that may be stale. Live sight is
computed only for the on-screen seat today and must be added for agent seats without
disturbing the on-screen seat's.

An agent's sight must be current at every `view()` and every `answer`, including right after
its own move, capture, city founding or recon. This rules out the plan's option of computing
sight once at the start of the turn. `refresh_visibility` clears every seat's live sight and
grants it back only to the on-screen seat, so it must grant it to agent seats too.

### Commands for any seat

`Simulation::apply` acts for the on-screen seat, and rule code under it also refers to that
seat (about 100 references outside the AI). Some are presentation, which must stay
on-screen only. Some are rules, which must follow the acting seat. **Auditing each one is
part of the work** (including event messages: `propose_treaty` and others post them without
checking who is at the screen), and so is adding a command for any choice a human can only make through
a client screen.

Some commands must not reach an agent as they stand:

| Command | For an agent seat |
| --- | --- |
| `EndTurn` | Refused. `take_turn` runs inside `end_turn`, so it would recurse. Returning ends the turn. |
| `LaunchSpaceship(owner)` | Only when `owner` is the acting seat. Today any owner is accepted. |
| `DemandTreaty` | Refused. It takes any valid terms without the other side's consent, so an agent could strip its rivals and spoil comparisons. |
| `Retire`, `DismissOutbreak` | Refused: they belong to the person at the screen. |
| `Automate`, `SetCityGovernor`, `OrderGovernor` | Refused: managing workers, exploration and citizens is the agent's own job (below). |

### What belongs to the agent

Owner decision (2026-12-12): managing workers is part of the AI, because it is strategic. An
agent does not get auto-work. The same reasoning is applied to auto-explore and the city
governor (a call, listed below): an agent orders its own workers and scouts and places its
own citizens (`WorkCityTile`, `Specialist`). The game's own placement of a new citizen,
which a person gets too, stays. These helpers remain available to people.

So the view must say which jobs a worker can do on a tile, how long each takes and what the
tile would then yield.

### Decisions made while the agent is not on its turn

Production replacement, government choice after anarchy, deals offered, keep or raze, the
Philosophy free advance, and elections go through `answer`. An answer must be a command of
the prompt's own kind (a deal offer takes only accept or decline), so answering cannot start
another round of diplomacy. An invalid answer falls back to the plan's neutral default and
is traced.

The same decisions arising during `take_turn` are pending items in the view, as above.
Two need care, because today an unanswered or computer case is decided for the seat:

- **Keep or raze.** A captured city is either held for the on-screen person or settled by a
  built-in rule. For agent seats it is held per seat, asked as `Prompt::CaptureCity` when it
  happens off-turn (queued moves run after planning), and settled by the default (keep) if
  still waiting when `take_turn` returns.
- **Free advance.** A choice left unmade is picked the classic way. An agent seat gets the
  neutral default (the cheapest advance) instead.

Religion is not a prompt: an agent founds and declares with commands during its turn, and the
classic religion pass that rule code runs must skip agent seats. An agent seat never silently gets a classic-AI decision. Where rule code
today falls back to the classic choice for any seat (a city whose build became impossible),
agent seats go through `Prompt` instead; human seats keep current behavior.

For diplomacy, an agent seat counts as a computer player, not as a person: offers to it
resolve at once rather than waiting with a cooldown, and each side's consent comes from its
own brain. The classic AI's valuation never decides for an agent. Sites that today use
`is_ai_controlled` to mean "the other side is not a person" (for example in `offers.rs` and
`needs.rs`) need that third question, separate from the two in "Two layers".

Diplomacy is in scope: offers to an agent seat arrive as prompts, and an agent can propose
through commands, so it can make peace. An agent's offer to a person waits for that
person's turn and is subject to the 32-turn silence of DIP-06 (2026-12-22). If extracting the classic AI's side of deals proves
too large, stop and ask the owner before falling back to "agent seats decline everything".

### Proof that the interface works

A `Scripted` agent in `civcraft-agents`, as the plan's phase 9 describes: predictable, not
good. Changed in four places: it acts through the step session, it gives worker orders itself
instead of using `Automate`, and it uses saved memory for at least one value, so memory
round-trips are exercised, and it plays an imagined game once to choose between two
options.

## Order of work

The plan's phases 0–11, with these adjustments:

- After phase 0, prove the imagined game (above). Build it fully after phase 7, when the
  view and session exist.
- Phase 1 appends the `ControlMode` variant with the numeric agent id directly. There is no
  `BrainKind` enum, and wherever the plan says `BrainKind`, read "classic or an agent id".
- Phase 5 includes the on-screen-seat audit.
- Phase 7 builds the step session, registry and memory slot.
- Phase 9 creates `civcraft-agents`; phase 10 is no longer separate.

Each phase is separately reviewable and leaves the game working.

## Constraints and acceptance

- Phases 0–8: classic-only games produce identical results. The plan's
  `scripts/split-baseline.sh` covers only 60 turns at seeds 42, 7 and 99; **add 540-turn
  small-map runs at the same seeds**, since diplomacy and government routing matter late.
  The save golden changes only in the memory-slot commit.
- `scripts/check-rust.sh` passes, and scenarios pass at seeds 42, 7 and 99.
- Tests: an enemy outside the seat's sight is absent from every view method and forecast; a
  command cannot touch another seat's property; agent code, view queries and commands that
  need no dice never advance the game's random state (combat and villages still do); a classic game and a mixed game both save, load and continue identically.
- Imagined-game tests: two real games that differ only in what the seat cannot see give
  identical imagined games; using one leaves the real game and its random state unchanged.
- **Performance (owner, 2026-12-12: be wary of it).** Classic-only games are no slower than
  the phase 0 baseline beyond measurement noise. Time spent in view queries and in imagined
  games is reported separately by the turn profiler, so a slow agent is visible. The imagined
  game's budget is set from the early trial's timing.
- Keep the layering test clean: no new `BACK_EDGES` or `ALLOWED` entries.
- **Phase 0** builds the baseline from a clean `main`; the government and disorder fixes are
  already committed (`46c36694`).

The sim already has a private `SeatView` (`environment/observed_map/seat_view.rs`); rename
it `SeatVisibility` before adding the public one.

## Left to the builder

Type and method names beyond those shown, the shape of view structs, the per-turn command
limit, the memory slot's size limit, the shape of the assumptions and the imagined game's
budget, and how work splits into commits.

## For the new AI's design (the next project)

Owner wishes (2026-12-12), recorded so they are not lost:

- **Military campaigns are a hallmark of a good AI.** It should be creative and run
  intelligent campaigns with the units it actually has, not just build more of them.
- **Planning ahead has to earn its cost.** Compare the same games with it on and off.

This project's part is not to block them: campaign plans live in saved memory with expiry
dates; every unit order a person has (including transport, bombardment and air missions) is
a command; military queries (reach, travel time, combat odds) are added to the view as that
design needs them; and in an imagined game the agent can move rival units to try their
replies.

That AI is Sonata ([`2026-12-12-sonata-ai-design.md`](2026-12-12-sonata-ai-design.md)). A
practical guide for writing the next one, with what Sonata learned, is
[`docs/WRITING_AN_AGENT.md`](../../WRITING_AN_AGENT.md).

## Later stage: playing against an agent on the desktop

Partly built on 2026-12-22: `--ai sonata` starts a desktop game against Sonata, which saves
and loads. Offers from an agent to a person are still missing. The original note follows.

Owner decision (2026-12-12): agents run headless at first, and the owner wants to play
against one in the desktop game once it is ready. That stage is not part of this project.
Until then the desktop client refuses to load a save with an agent seat.

It will need: offers between a person and an agent (today they work only between a person
and a computer seat, and a pending offer records no direction), the audience prompt, agent
registration and selection in the desktop binary, agent turns that do not stall the screen,
and tests for these. It may change the save layout again, which is acceptable.

So that it is not blocked, this project must:

- keep the on-screen seat's sight, events and notices unaffected by an agent's turn;
- keep the agent registry something any binary can supply, not a headless-only hook;
- in the on-screen-seat audit, never assume that a game with agents has no person in it.

## Later stage: removing the classic AI

Owner decision (2026-12-12): the classic AI stays until the new AI beats it consistently,
and is then removed. Amended the same day: it stays until the owner judges the new AI's play
satisfactory and says so (see the [Sonata design](2026-12-12-sonata-ai-design.md)). It is not rewritten or ripped out as part of this project: it keeps the
game playable, serves as the benchmark, and its identical results show that the refactor
broke nothing.

Removal is a later piece of work. In order: the owner decides the new AI is ready; the default controller switches; the code that auto-explore, auto-work, the
city governor and barbarians rely on moves out of the classic AI into the game; then the
classic AI is deleted, with its saved state.

So that it stays removable, this project must add no new dependency on the classic AI.
Rule code reaches it only through `Brain`, and nothing in the agent interface is defined in
terms of it.

## Calls made for the owner to check

- Accepted leak: ids are numbered in order across all civilizations, so an agent that reads
  them can estimate how much hidden rivals have built. A person never sees ids. Closing it
  means giving each seat its own numbering and saving the mapping.

- Forecasts use only the seat's knowledge, which follows from the fog decision. It is more
  work than reusing the real rules.
- For diplomacy, agents are treated as computer players.
- Agents cannot use `DemandTreaty`.
- Like auto-work, auto-explore and the city governor are closed to agents.
- Only the forecasts `Scripted` needs are built now.
- In the imagined game rivals are inert, and it is proven early, before the view depends on
  it.
- Agent seats pay the same difficulty cost factor as the classic AI (the plan's proposal).
  At the default, Regent, it has no effect.
- Separate crate is required, not optional.
- Agents are identified by registered id, not an enum variant per AI.
- Names `Brain` and `SeatAgent` stand unless you want others.
