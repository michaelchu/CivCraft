# Architecture and type hardening handoff

Prepared 2026-12-17. Planning only. No implementation or regression runs accompany this handoff.

## Assignment

Implement phases 1 and 2 below as small, independently testable changes. Stop after those phases and report outstanding risks. Phases 3–6 are a proposed backlog. Preserve gameplay, AI choices, UI behavior, save bytes, report formats, random draw order and seat visibility. Keep unrelated rules research and local changes intact.

Start in `app/`. Read [AGENTS.md](../AGENTS.md), [architecture](ARCHITECTURE.md), [core types migration](CORE_TYPES_MIGRATION.md) and [simulation state](SIMULATION_STATE.md). Check the working tree and current callers before editing. The earlier audit already delivered several types. Extend those implementations and check whether more work has landed since this handoff.

## Phase 1 — Harden command boundaries

Start with direction handling. Add characterization tests before changing the representation. Keep each subsequent conversion in its own reviewable diff.

1. **Direction.** Trace [Command::move_by_offset and MoveByDirection](../crates/civcraft-sim/src/sim/commands.rs) through command creation, actor checks, movement and refusal feedback. The offset helper currently uses `usize::MAX` when lookup fails. Capture behavior for missing units, nonadjacent offsets, invalid numeric directions, foreign units and blocked moves. Use a checked eight-way direction type with the current ordering. Preserve raw ingress where required and route invalid inputs through explicit rejection. Never substitute a legal direction, panic or bypass feedback. Check all eight directions, staggered rows, wrap seams and nonwrapping edges.
2. **Target positions.** Pilot `Bombard` using the existing [TilePos](../crates/civcraft-rules/src/world/topology.rs). Verify the coordinate system at each producer. Keep transformed displacements as `MapOffset`. Preserve the existing map validation point, especially for out-of-bounds targets. Cover desktop, agent, scenario and fixture callers that construct the command. Leave unrelated coordinate pairs for later.
3. **Decisions.** Replace the ambiguous boolean inside the capture response path with a named decision. Trace both choices from the prompt to the simulation and test both outcomes. Preserve any external boolean mapping. Treat border demands and conversion as separate decisions for later review.
4. **City selection query.** [selected_city_index](../src/client.rs) returns a dummy zero for an existing city. Recheck all callers including [UI review steps](../src/client/ui_review/steps.rs). If they still only check presence, replace it with `has_selected_city() -> bool`. Test absent, valid and stale IDs.

For public Rust API changes, inventory downstream uses and follow the compatibility gates in the core types document. Prefer a typed internal path with a checked adapter where callers depend on the raw shape. Document any remaining raw boundary and why it exists.

## Phase 2 — Encapsulate related state

### Desktop selection

Trace [set_unit_selection, select_unit_group, show_city_info and sync_unit_selection](../src/client.rs), [input](../src/client/input.rs), [actions](../src/client/actions.rs) and [review fixtures](../src/client/ui_review.rs). Identify any intentional overlap between city focus and a retained unit group before enforcing exclusivity.

Move group membership and active-unit changes behind a small API. Preserve ordered deduplication, human ownership filtering, active fallback, waiting and skipped sets, action page resets and stack menu cleanup. Keep reconciliation after deaths or ownership changes. If city and unit focus are exclusive, use an enum with empty, city and nonempty unit-group variants. Otherwise model focus separately and document the observed overlap.

Test switching city to group and back, duplicate IDs, invalid active IDs, loss of one or all members and next-unit selection. Exercise the same transitions through UI review where supported.

### Human notifications

Group the five human queues in [Simulation](../crates/civcraft-sim/src/sim.rs) into one defaultable transient structure. Keep separate queues for built units, wonders, improvements, growth limits and gained advances. Preserve [each take method](../crates/civcraft-sim/src/sim/client_api.rs), delivery order within each queue and independent draining. Check initialization, reload, [imagined simulations](../crates/civcraft-sim/src/sim/agent_api/imagined.rs) and [agent boundary tests](../crates/civcraft-sim/src/sim/agents/boundary_tests.rs). Keep access restrictions effective after renaming fields.

Test interleaved production, draining one queue twice, retention of the others and absence of stale messages after reload. Leave event unification, replay and new consumers out of scope.

## Verification and completion

Run focused tests for each change and confirm the filters actually select tests. From `app/`, include these cross-cutting checks as applicable.

```sh
cargo fmt --all -- --check
cargo check --offline --workspace --all-targets
cargo test --offline --workspace --lib layering_tests
cargo test --offline -p civcraft-sim --lib current_campaign_round_trip_preserves_gameplay_and_topology_state
git diff --check
```

Follow [the test guidance](../AGENTS.md#choosing-the-right-test-path) for desktop preflight, existing save goldens and broader suites. Never refresh a baseline to hide drift. For separately authorized gameplay equivalence work, generate the [reference and candidate sets](../AGENTS.md#checking-regressions-and-reports) from the corresponding revisions in fresh directories. Follow the owner's runtime approval rules. Focused tests alone cannot establish campaign equivalence.

Finish when each pilot has migrated its intended path, compatibility conversions are explicit, selection invariants and queue behavior have regression coverage, and applicable checks pass. Record changed boundaries in the core types or simulation state documentation. Report files, tests, skipped checks, remaining raw adapters and unresolved cases. If a behavior difference remains unexplained, isolate that change, record a reproducer and mark it incomplete. Continue independent work.

## Proposed backlog — separate scope

3. **Player and movement types.** Extend [PlayerSlot](../crates/civcraft-sim/src/sim/state/entity_ids.rs) to one roster-validated path such as voting. Distinguish abstention from an invalid slot. Reuse existing route movement units and campaign time types where their semantics match. Keep signed calendar years and seed widths distinct.
4. **Command outcomes.** Extend [apply_with_outcome](../crates/civcraft-sim/src/sim/client_api.rs) with typed refusal reasons from the rule owner. Preserve boolean callers, notification text, view invalidation and partial effects on rejected commands. Avoid revealing hidden information.
5. **Simulation decomposition.** Extract one cohesive responsibility at a time, starting with calendar advancement if dependency tracing supports it. Test year-zero and save/load behavior. Consider world and entity storage only after mapping cache invalidation and mutation ownership.
6. **Layer enforcement.** Prefer private state and checked constructors. Extend [workspace layering tests](../src/layering_tests.rs) and [simulation layering tests](../crates/civcraft-sim/src/sim/layering_tests.rs) for specific remaining boundary violations. Avoid blanket bans on integer types.
