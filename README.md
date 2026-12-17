# CivCraft

**A modern reimagining of *Civilization III: Conquests*, built in Rust.**

Choose one of 31 civilizations and lead it from its first settlement to the space age. Find a river valley for your capital, trade discoveries with your neighbors and decide whether to spend your last few turns building a spaceship or stopping a rival from launching first.

![Rome and its neighbors on CivCraft terrain](docs/screenshots/world.jpg)

**CivCraft 1.0.0** is available to build from source. You'll need [your own copy of *Conquests* and a Rust toolchain](#before-you-start). See [known limitations](#known-limitations) before starting a long campaign.

## A familiar world, reimagined

- **Build an empire.** Assign citizens to work the land, connect resources and balance growth, production, happiness and research.
- **Deal with your neighbors.** Exchange technologies, establish embassies, negotiate alliances and send spies on missions.
- **Command your forces.** Defend a frontier with spearmen, land troops on a distant coast or intercept enemy aircraft.
- **Choose how to win.** Pursue culture, diplomacy, domination, conquest or the space race. If time runs out, the highest score wins.

![City management with worked tiles, production and improvements](docs/screenshots/city.jpg)

## Terrain artwork

Every screenshot in this README uses the original *Civilization III* tileset, the default when you start CivCraft.

We also created an optional **AI-generated tileset** with new terrain and resource artwork for the isometric map. Try it with `cargo play --tileset civcraft`. Units, roads, buildings and yield icons still come from your installation.

## Worlds shaped by nature

**Genesis**, the default world generator, builds mountain ranges along plate boundaries and routes rivers according to elevation and rainfall. Try a wet Pangaea for branching river systems or a young archipelago for rugged islands.

![River valleys on a generated map](docs/screenshots/genesis.jpg)

## Rival empires

The **Classic** AI runs computer-controlled civilizations by default. We're also developing **Sonata**, an alternative controller that lets us test how different strategies play out over a campaign. In [headless games](docs/HEADLESS_ANALYTICS.md), you can give each opponent a different [decision profile](docs/SONATA_PROFILES.md).

The opening screenshot shows Rome after 165 turns in an all-AI campaign. We saved the game, reloaded it and let the rivals play on. After 495 turns, a single legendary city won Sumeria a cultural victory.

| Example score history from the UI gallery | The end of Rome’s campaign |
| --- | --- |
| ![Civilization scores over time](docs/screenshots/histograph.jpg) | ![Rome learns of Sumeria’s cultural victory](docs/screenshots/ending.jpg) |

## Diplomacy and espionage

Our [vassal system](docs/VASSAL_STATES.md) takes inspiration from *Civilization IV*. Once either side knows Feudalism, an AI civilization can submit peacefully or capitulate during a war. It keeps its cities, units, treasury and research.

| At the negotiating table | Planning an espionage mission |
| --- | --- |
| ![Diplomacy with a rival leader](docs/screenshots/diplomacy.jpg) | ![Espionage mission options](docs/screenshots/espionage.jpg) |

## Reconstructing Civilization III

The original rules file tells us what a unit costs. It takes more detective work to understand how the game chooses a defender or counts territory toward victory.

The [C3X project](https://github.com/maxpetul/C3X) helped us reverse engineer those mechanics. Its catalog of functions and descriptions of data structures gave us starting points for reading the original *Conquests* executable. Its changelog also helped us distinguish the original game's behavior from fixes and additions introduced by the mod.

We check those leads against the Civilopedia, the rules in `conquests.biq` and the original executable. When the executable is our only evidence, we require two independent readings to agree. Our [rules audit](docs/CIV3_RULES_AUDIT.md) records what we've confirmed and where questions remain.

See our [research methods](docs/CIV3_EXE_RESEARCH.md) and the [algorithms retained from Freeciv](docs/RETAINED_FREECIV_DEPENDENCIES.md) for more detail.

## Screenshots

| Research | Foreign relations |
| --- | --- |
| ![The Science Advisor and technology tree](docs/screenshots/research.jpg) | ![The Foreign Advisor](docs/screenshots/foreign.jpg) |
| **Wonder completion** | **Space race** |
| ![A newly completed wonder](docs/screenshots/wonder.jpg) | ![Spaceship assembly](docs/screenshots/spaceship.jpg) |

## Before you start

CivCraft loads the original game assets from your installation. **You need your own legitimate copy of *Civilization III* with the *Conquests* expansion.**

You also need:

- **Rust**, a stable toolchain. The project's `rust-toolchain.toml` sets up the required components automatically. Install it from [rustup.rs](https://rustup.rs).
- **Git**, to get the source code.

There is no packaged download yet. You build CivCraft from source.

## Install

Clone the repository:

```sh
git clone https://github.com/michaelchu/CivCraft.git
cd CivCraft
```

The game does not need the Freeciv reference source to build or play. Developers who run the Freeciv comparison tools need the submodule; see [For developers](#for-developers).

## Play

`cargo play` builds and runs the release desktop game with audio. Pass game options directly after `play`.

```sh
cargo play --help
cargo play --fullscreen --tileset civ3
```

Point `CIVCRAFT_SOURCE_DIR` at your *Civilization III* folder (the one that contains `Conquests`, `civ3PTW` and `Art`), then start the game:

```sh
CIVCRAFT_SOURCE_DIR="/path/to/civ3-install" cargo play
```

The first time it runs, choose your world, your civilization and your opponents, then play your first turn.

### Desktop options

The game starts in a window by default. Use `cargo play --fullscreen` to start
in fullscreen for one session. On macOS, press Control–Command–F or use the
View menu to switch modes while playing.

Choose your world in the game, or use `--load PATH` to resume a saved campaign.
For scripted map generation with a fixed seed, see `headless_sim --help`.

| Option | Values | What it does |
| --- | --- | --- |
| `--fullscreen` | No value | Start interactive play in fullscreen |
| `--window-size` | `WIDTHxHEIGHT` | Set the initial window size (16:9, at least 1376×774) |
| `--load` | campaign save path | Resume a saved game |
| `--tileset` | `civ3`, `conquests`, `civcraft`, `snoopy-standard`, `snoopy-greener`, `snoopy-extended` | Terrain art style |
| `--autosave` | `true`, `false` *(default)* | Save automatically after each turn |
| `--desktop-profile` | new JSONL file | [Measure frame intervals, turn latency and autosave timing](docs/DESKTOP_PROFILING.md) |

## Known limitations

These parts are not finished yet:

- The **Civilopedia** button does nothing.
- There is no **"keep playing" screen** after a game ends. The results screen returns you to the main menu.
- The **setup screens** cannot be navigated with the keyboard.

Some rules still differ from *Conquests*. The [rules audit](docs/CIV3_RULES_AUDIT.md) tracks unresolved questions and intentional differences.

## Saves

This build writes `0x4A` saves and reads `0x3E` through `0x4A`. Finish older
campaigns with the build that created them. See [save compatibility](docs/SAVE_COMPATIBILITY.md)
for migration details and differences between interactive and all-computer games.

---

## For developers

Clone with the Freeciv reference submodule, or run `git submodule update --init` after a normal clone. The comparison tools read it from `reference/freeciv`.

If you want to contribute or read how CivCraft works, start with the [architecture guide](docs/ARCHITECTURE.md). The [documentation index](docs/README.md) covers the headless AI simulations ([HEADLESS_ANALYTICS.md](docs/HEADLESS_ANALYTICS.md)), the test scenarios ([SCENARIOS.md](docs/SCENARIOS.md)), and asset loading ([CIV3_ASSET_RETRIEVAL_RECONCILIATION.md](docs/CIV3_ASSET_RETRIEVAL_RECONCILIATION.md)).

To set up the Git hooks and run formatting, Clippy and tests:

```sh
./scripts/install-git-hooks.sh
./scripts/check-rust.sh
```

To run the 3-turn smoke test (it skips if `CIVCRAFT_SOURCE_DIR` is unset or missing `Conquests/Art/Terrain`):

```sh
CIVCRAFT_SOURCE_DIR="/path/to/civ3-install" ./scripts/smoke-test.sh
```

Set `CIVCRAFT_SMOKE_TURNS` to change the turn count.

On macOS, to check that the idle main menu and campaign do not leak memory (about 75 seconds after the build, with the same skip rule):

```sh
CIVCRAFT_SOURCE_DIR="/path/to/civ3-install" ./scripts/check-desktop-memory.sh
```

To capture the UI scenes used in this README, run the review gallery. It needs a complete *Civilization III* install and a build with the `ui-review` feature, which normal builds leave out:

```sh
cargo build --release --features desktop-audio,ui-review
./target/release/civcraft --ui-review /tmp/civcraft-shots --tileset civ3 --window-size 1920x1080
```

For advisor screens, use `--window-size 1376x774` so the fixed-size panels fill more of the frame. The opening and closing campaign images come from saves captured with `--load PATH --tileset civ3 --screenshot world.png`.

See [docs/UI_REVIEW.md](docs/UI_REVIEW.md) for details.

## Acknowledgements

Thanks to Firaxis Games for *Civilization III*, the [C3X contributors](https://github.com/maxpetul/C3X) for sharing their reverse engineering work, [Freeciv](https://www.freeciv.org/) for its open-source strategy algorithms, and Snoopy and the Civilization III modding community for decades of artwork and research.

CivCraft is an independent fan project unaffiliated with Firaxis Games or 2K.
