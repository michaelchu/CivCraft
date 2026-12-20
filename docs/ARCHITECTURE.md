# CivCraft architecture

Start with the executable that reproduces the issue. Follow the request to the
crate that owns the decision. For gameplay sources and owner exceptions, see
[AGENTS.md](../AGENTS.md).

## Entry points

- **Desktop** — [src/main.rs](../src/main.rs) starts the game. The client in
  `src/client` translates input into commands and renders views from
  `civcraft_sim::client`. Keep gameplay decisions in the simulation so the
  same actions work headlessly. For slow frames, turns or autosaves, use
  [desktop profiling](DESKTOP_PROFILING.md).
- **Headless** — [src/headless_sim.rs](../src/headless_sim.rs) passes the
  registered agents to the runner. The runner advances turns, collects traces
  and publishes reports. [Scenarios](SCENARIOS.md) supply setup, scripted
  actions, observations and checks. See [headless analytics](HEADLESS_ANALYTICS.md)
  for run options and evidence.
- **Report inspection** — [src/report_read.rs](../src/report_read.rs) reads
  published evidence. Follow [report verification](REPORT_STORAGE.md) for
  missing or truncated streams. Check the scenario outcome separately.

## Workspace ownership

Names below omit the `civcraft-` prefix for members under `crates/`.
The last column lists direct local dependencies from the Cargo manifests,
excluding development dependencies. A question mark marks an optional dependency.

| Package | Owns | Depends on |
| --- | --- | --- |
| rules | Shared world types, topology, random streams and [ruleset data](RULESET_CONFIGURATION.md) | None |
| profile-schema | Shared profiling data types | None |
| mapgen | World generation, terrain and starting positions | rules |
| sim | Legal actions, turn resolution, [campaign state and caches](SIMULATION_STATE.md), [save/load](SAVE_COMPATIBILITY.md) | profile-schema, rules |
| agents | Computer player decisions through `agent_api` | sim |
| scenarios | Scenario catalog, fixtures composed into runs and named checks through `scenario` | mapgen?, rules, sim |
| headless | Run lifecycle, analytics and report output through `scenario` and `agent_api` | mapgen, scenarios, sim |
| tools | Offline analysis and storage utilities (`profile_diff`, `ramp_report`, `report_cleanup`) | profile-schema |
| civcraft (root) | Desktop UI, executable entry points and agent registration | agents, headless, mapgen?, rules?, sim? |

See [retained Freeciv dependencies](RETAINED_FREECIV_DEPENDENCIES.md) for algorithm origins and runtime requirements.

## Changing a boundary

The [simulation exports](../crates/civcraft-sim/src/lib.rs) define the public
interfaces. If an agent needs more information, first check whether that seat
can observe it. Expose the permitted view through `agent_api`. Keep scenario
fixtures and desktop review helpers out of agent decisions.

Check [workspace layering tests](../src/layering_tests.rs) for permitted imports
and [simulation layering tests](../crates/civcraft-sim/src/sim/layering_tests.rs)
for internal dependencies. Run `cargo test --offline --workspace --lib layering_tests`
for focused feedback. For a behavior-preserving refactor, follow the
[baseline comparison steps](../AGENTS.md#checking-regressions-and-reports)
to check outcomes as well as imports.

The [architecture reviews](README.md#architecture-reviews) record findings at
the time of review. Check the current manifests, exports and tests before
taking up an older recommendation.
