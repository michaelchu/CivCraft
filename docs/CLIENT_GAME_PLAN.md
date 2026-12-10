# Client `Game` decomposition plan (A1)

**Status: completed (2026-12-09).** This plan is finished and kept as a decision record; the outcome (commits, what stayed on `Game` and why) is the "Game decomposition" status under A1 in [`ARCHITECTURE_EVALUATION.md`](ARCHITECTURE_EVALUATION.md). It is not a list of open work.

Scope: the desktop client's `Game` struct (`src/client.rs`), 33 fields at `951e0363`.
Goal is clarity of ownership, not speed. No behavior change.

## Phase A: measurements

Method: a name-based scan of `src/**/*.rs` for `<receiver>.<field>` (not followed by `(`), counted per
field. Every `impl Game` block (46 files, one per feature module) uses `self.<field>`; outside callers
(`src/desktop*.rs`, `ui_review`, tests) use `game.<field>`. The counts are upper bounds: a few names
(`overlay`, `selection`, `sim`, `foreign`) also exist on other structs, and the compiler will sort those
out during the move. `sim` is not regrouped, so its 443 sites are not part of the work.

| Field | Files | Sites | Receivers (top) |
| :--- | ---: | ---: | :--- |
| `sim` (stays) | 47 | 443 | self 351, game 89 |
| `minimap_cache` | 1 | 4 | self |
| `religion` | 3 | 19 | self 18, game 1 |
| `toast` | 1 | 3 | self |
| `notices` | 3 | 7 | self 3, game 4 |
| `menu_page` | 3 | 11 | self 10, game 1 |
| `preferences` | 9 | 34 | self 18, game 16 |
| `preferences_before` | 1 | 2 | self |
| `app_request` | 4 | 7 | self 2, game 5 |
| `action_page` | 5 | 9 | self |
| `government_choice` | 2 | 3 | self |
| `map_camera` | 7 | 70 | self 66, game 4 |
| `targeting` | 8 | 27 | self 25, game 2 |
| `overlay` | 13 | 138 | self 111, game 27 |
| `espionage` | 7 | 26 | self 20, game 3 |
| `spaceship` | 4 | 8 | self |
| `diplomacy` | 7 | 49 | self 44, game 5 |
| `research_screen` | 2 | 6 | self |
| `research_tree` | 1 | 4 | self |
| `lists` | 6 | 25 | self |
| `foreign` | 3 | 32 | self |
| `standings_page` | 2 | 5 | self |
| `standings_menu` | 2 | 5 | self |
| `save_dialog` | 3 | 7 | self |
| `hud_elements_drawn` | 2 | 5 | self |
| `playback` | 12 | 41 | self 35, game 6 |
| `pointer` | 3 | 15 | self |
| `stack_menu` | 4 | 15 | self |
| `turn_flow` | 2 | 17 | self 13, game 4 |
| `selection` | 16 | 185 | self 147, game 38 |
| `city_panel` | 6 | 43 | self |
| `ceremonies` | 13 | 79 | self 48, game 31 |
| `unit_audio` | 1 | 13 | self |

Functions taking `Game` by reference outside `impl Game`: `desktop/review.rs::watch_scene`,
`tileset/ground.rs::junctions` (reads `sim` only), and two test helpers in `popups.rs` and
`celebration.rs`. Everything else is an `impl Game` method. Of those, 25 `&mut self.<field>` borrows
exist outside `sim`, and none passes a field of one group while reading a field of another in the same
expression (the only two-field borrows are in `Preferences::channel`, which is not a `Game` method).

## Proposed grouping

Four groups; `sim` stays on `Game` because 47 files read it and it is the one owned simulation.

| Group (type, field) | Fields | Meaning | Sites (files) |
| :--- | :--- | :--- | ---: |
| `Shell`, `shell` | `menu_page`, `preferences`, `preferences_before`, `app_request`, `save_dialog`, `toast`, `notices` | The application shell: menus, settings, save dialog, the request the program loop acts on, transient messages. | 71 (10) |
| `Screens`, `screens` | `overlay`, `religion`, `espionage`, `spaceship`, `diplomacy`, `research_screen`, `research_tree`, `foreign`, `standings_page`, `standings_menu`, `lists`, `government_choice` | Which full-screen overlay is open and each overlay's own scroll, tab and pick state. | 314 (26) |
| `Interaction`, `play` | `selection`, `targeting`, `stack_menu`, `pointer`, `map_camera`, `city_panel`, `action_page` | In-play interaction: what is selected, what the next click means, camera, city screen drafts, unit-action paging. | 364 (19) |
| `Presentation`, `presentation` | `playback`, `ceremonies`, `unit_audio`, `turn_flow`, `minimap_cache`, `hud_elements_drawn` | What the player is shown or hears over time: event playback, one-shot ceremonies, unit sounds, the turn pipeline, per-frame caches. | 159 (19) |

Total about 910 sites over 46 files, every one a mechanical `.x` to `.group.x` rewrite that the compiler
checks. The already-extracted `game_state::*` types (`Selection`, `CityPanel`, `MapCamera`,
`Ceremonies`, `UnitAudio`, `TurnFlow`, `Toast`, `ClientNotices`, `SpaceshipScreen`) become members of
these groups rather than being replaced. Depth is the cost: `game.play.selection.unit` is three levels.
That is accepted; the alternative (flattening again) would undo the grouping.

The 400-site stop rule does not apply: the grouping is clear (each field has exactly one home, no field
is shared across groups' invariants), and the rewrite is per-field text replacement, not restructuring.

## Borrow-checker coupling

- Disjoint field borrows keep working through one more field path (`&mut self.play.selection` next to
  `&self.sim`), so no method needs restructuring just because fields moved.
- Methods that read several groups (for example `update`, `sync_unit_selection`, the turn-end path) stay
  on `Game` as orchestration. Only a method that reads one group alone moves to that group's type, and
  only where it has an obvious invariant (for example `Shell::toast`-related helpers, `action_page`
  reset). Anything needing `sim` plus a group stays on `Game`.
- No method takes a group and `Game` at once today, so no cycle appears.

## What else in `src/client.rs` belongs elsewhere

`client.rs` is 1,458 lines: module declarations and imports (about 140), `TileGeometry`, the `UiAction`
enum (lines 179-379, 200 lines), two free helpers (`animated`, `next_unit_id`), the struct and its
two `impl Game` blocks (about 630 lines: constructor, `update`, selection/camera helpers, drawing
entry points), five draw helpers, and a 260-line test module.

- **`UiAction` enum:** cheap and mechanical. `actions.rs` already holds `perform_action` and
  `dispatch_action`, so the enum moves there and `client.rs` keeps `pub(crate) use actions::UiAction;`
  so the 44 files importing `super::UiAction` do not change. No variant is renamed.
- **Free helpers:** `animated` and `next_unit_id` can move with their users (`presentation.rs`,
  `input.rs`); optional.
- **Draw helpers** (`draw_diamond`, `draw_ui_button`, ...): left in `client.rs` unless moving them is
  free; they are imported by `use super::*` in many modules, so moving needs re-exports. Left alone.
- **Tests:** stay with `Game`.

Phase B proceeds: four group commits, then the `UiAction` move, then the A1 status update.
