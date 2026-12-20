# Change Production Menu Implementation Plan

**Goal:** A "Change production" submenu on the city right-click menu, and one
build order shared with the city screen and the advisor prompt.

**Architecture:** `CityManagerView::build_choices()` in
`crates/civcraft-sim/src/sim/client_views/build_order.rs` returns the sorted
choices. The three client lists read it. The submenu lives in
`src/client/maps/stack_menu.rs` and switches through `Game::ask_to_switch`.

**Spec:** `docs/superpowers/specs/2026-12-15-change-production-menu-design.md`

## Review focus

- Production already rushed: the entry is greyed and cannot open.
- More choices than fit on screen: the submenu scrolls and Wealth is reachable.
- City by the right edge: the submenu opens to the left.
- A switch that wastes shields: the advisor asks first.
- Moving diagonally into the submenu must not close it.

## Tasks

- [ ] **1. Build order.** `BuildSection { Units, Improvements, Wonders, Wealth }`,
  `BuildChoice { production, name, cost, can_change, can_queue, section }`,
  `CityManagerView::build_choices(&self) -> Vec<BuildChoice>`. Tests: group
  order, strongest or cheapest first, Wealth last.
- [ ] **2. Existing lists.** City screen and `Prompt::Production` use it.
- [ ] **3. Submenu.** `UiAction::OpenBuildMenu`,
  `UiAction::ChangeProduction(CityId, Production)`; `StackMenu::builds:
  Option<usize>` holds the first row shown while open. Tests: paging,
  placement, and switching from the menu.
- [ ] **4. Check.** Focused tests, clippy, fmt and a UI review screenshot.
