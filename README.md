# CivCraft

CivCraft is a modernized reimagining of *Civilization III: Conquests*, written in Rust. It uses Civ III rules and data, selected Freeciv-derived algorithms, and custom systems including espionage and vassalage. It reads art and sound from your own copy of *Conquests*. The vision is Civ III as it could have been, rebuilt for today's players.

CivCraft is under active development and in a pre-release state (version 0.6.0). It is playable, but some screens are unfinished (see [Known limitations](#known-limitations)) and you may hit errors.

![The world map at the start of a game, with a Settlers unit ready to found a city](docs/screenshots/world.jpg)

## What you get

- **31 civilizations** from the full *Conquests* roster, each with its own leader and personality.
- **Turn-based campaigns** that run up to 540 turns and end by score.
- **Several ways to win**: culture (a single great city or a whole empire), space race, and conquest.
- **Diplomacy**: treaties, trade, technology exchange, alliances, vassal states, and embassies.
- **Espionage** and **aircraft and nuclear warfare** (from *Conquests*).
- **Customizable maps**: pick the size, landform, climate, and terrain style in game.

![A city screen with its improvements, production and garrison](docs/screenshots/city.jpg)

## Before you start

CivCraft does not include any *Civilization III* game files or artwork. **You need your own legitimate copy of *Civilization III* with the *Conquests* expansion.** CivCraft reads its art and sound from that installation.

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
cargo play --fullscreen --tileset snoopy-greener
```

Point `CIVCRAFT_SOURCE_DIR` at your *Civilization III* folder (the one that contains `Conquests`, `civ3PTW` and `Art`), then start the game:

```sh
CIVCRAFT_SOURCE_DIR="/path/to/civ3-install" cargo play
```

The first time it runs, choose your world, your civilization and your opponents, then play your first turn.

Use `--tileset civcraft` to play with the original terrain and resource artwork in `data/tilesets/civcraft`. No art generation step is needed. The game still uses the configured Civ III installation for food and shield indicators, units, roads and buildings. The default tileset remains `civ3`.

```sh
cargo play --tileset civcraft
```

### Desktop options

The game starts in a window by default. Use `cargo play --fullscreen` to start
in fullscreen for one session. On macOS, press Control–Command–F or use the
View menu to switch modes while playing.

Choose your world in the game, or use `--load PATH` to resume a saved campaign.
For scripted map generation with a fixed seed, see `headless_sim --help`.

Genesis builds mountains along plate boundaries and routes rivers according
to elevation and rainfall. Try a wet Pangaea for large tributary networks
or a young archipelago for rugged islands.

Genesis uses the existing Civ III terrain and feature sprites. Inland lakes
use Coast. The first and last two rows stay Ocean and count toward the water
setting. When the polar ice sheet is available, the game draws it over the
water without changing movement or terrain.

| Option | Values | What it does |
| --- | --- | --- |
| `--fullscreen` | No value | Start interactive play in fullscreen |
| `--window-size` | `WIDTHxHEIGHT` | Set the initial window size (16:9, at least 1376×774) |
| `--load` | campaign save path | Resume a saved game |
| `--tileset` | `civ3`, `conquests`, `civcraft`, `snoopy-standard`, `snoopy-greener`, `snoopy-extended` | Terrain art style |
| `--autosave` | `true`, `false` *(default)* | Save automatically after each turn |
| `--desktop-profile` | new JSONL file | [Measure frame intervals, turn latency and autosave timing](docs/DESKTOP_PROFILING.md) |

## Screens

![A tech tree with the Science Advisor](docs/screenshots/research.jpg)

![An AI leader opening diplomacy](docs/screenshots/diplomacy.jpg)

![The score histograph comparing every civilization over time](docs/screenshots/histograph.jpg)

![Your space ship under construction](docs/screenshots/spaceship.jpg)

## Known limitations

These parts are not finished yet:

- The **Civilopedia** button does nothing.
- There is no **"keep playing" screen** after a game ends. The results screen returns you to the main menu.
- The **setup screens** cannot be navigated with the keyboard.

Some numbers, such as war weariness and building costs for the newest buildings, are our own estimates, not confirmed *Civilization III* values.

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

To regenerate the screenshots in `docs/screenshots/`, run the capture gallery. It needs a complete *Civilization III* install and a build with the `ui-review` feature, which normal builds leave out:

```sh
cargo build --release --features desktop-audio,ui-review
./target/release/civcraft --ui-review /tmp/civcraft-shots --window-size 1376x774
```

See [docs/UI_REVIEW.md](docs/UI_REVIEW.md) for details.
