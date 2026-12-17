# CivCraft

**CivCraft is an independent Rust implementation of *Civilization III: Conquests*, built to recreate the original game as faithfully as possible.**

Lead one of 31 civilizations from the first settlement to the space age. Play with the original artwork and sound from your copy of *Civilization III*.

[Get started](#get-started) · [Custom features](#custom-features) · [Screenshots](#screenshots) · [Known limitations](#known-limitations)

![Rome and neighboring empires on CivCraft terrain](docs/screenshots/world.jpg)

## Your campaign

- **Build an empire.** Assign citizens to work the land, connect resources and balance growth, production, happiness and research.
- **Deal with your neighbors.** Exchange technologies, establish embassies, negotiate alliances and send spies on missions.
- **Command your forces.** Defend a frontier with spearmen, land troops on a distant coast or intercept enemy aircraft.
- **Choose how to win.** Pursue culture, diplomacy, domination, conquest or the space race. If time runs out, the highest score wins.

![City management with worked tiles, production and improvements](docs/screenshots/city.jpg)

## Custom features

### Genesis world generator

Try a young archipelago for rugged islands or a wet Pangaea for long rivers with branching tributaries. With **Genesis**, the default world generator, expect mountain chains along plate boundaries and rivers shaped by elevation and rainfall.

![River valleys on a Genesis map with CivCraft terrain](docs/screenshots/genesis.jpg)

### Terrain styles

The screenshots use CivCraft terrain. You can switch tilesets without starting a new campaign.

- **Snoopy’s terrain mods** — Choose Standard, Greener or Extended if you have the corresponding artwork in the *Play the World* scenarios folder of your Civ III installation.
- **CivCraft’s AI-generated tileset** — Explore forested hills, snowcapped peaks and river deltas with new artwork for terrain, resources and irrigated fields. Included with CivCraft.

After [setup](#get-started), launch your preferred style from the terminal.

| Terrain | Launch command |
| --- | --- |
| Original | `cargo play` |
| Snoopy’s Standard | `cargo play --tileset snoopy-standard` |
| Snoopy’s Greener | `cargo play --tileset snoopy-greener` |
| Snoopy’s Extended | `cargo play --tileset snoopy-extended` |
| CivCraft | `cargo play --tileset civcraft` |

### Diplomacy and espionage

Send spies on covert missions or negotiate vassal agreements inspired by *Civilization IV*. Once either side discovers Feudalism, you can accept peaceful submission or wartime capitulation from an AI rival. Vassals retain control of cities, armies, gold and research.

| At the negotiating table | Planning an espionage mission |
| --- | --- |
| ![Diplomacy with a rival leader](docs/screenshots/diplomacy.jpg) | ![Espionage mission options](docs/screenshots/espionage.jpg) |

## Screenshots

| Research | Foreign relations |
| --- | --- |
| ![The Science Advisor and technology tree](docs/screenshots/research.jpg) | ![The Foreign Advisor](docs/screenshots/foreign.jpg) |
| **Wonder completion** | **Space race** |
| ![A newly completed wonder](docs/screenshots/wonder.jpg) | ![Spaceship assembly](docs/screenshots/spaceship.jpg) |

The opening map shows Rome after 165 turns. In the same campaign, Sumeria won a cultural victory after 495 turns with a single legendary city.

| Comparing scores over time | The end of Rome’s campaign |
| --- | --- |
| ![Civilization scores over time](docs/screenshots/histograph.jpg) | ![Rome learns of Sumeria’s cultural victory](docs/screenshots/ending.jpg) |

## Get started

**You need a legitimate copy of *Civilization III* with the *Conquests* expansion.** Build CivCraft from source using the steps below. No packaged download is available yet.

1. Install [Git](https://git-scm.com/downloads) and [Rust](https://rustup.rs/).
2. Open a terminal and download CivCraft.

   ```sh
   git clone https://github.com/michaelchu/CivCraft.git
   cd CivCraft
   ```

3. Find the *Civilization III* folder containing `Conquests`, `civ3PTW` and `Art`. Replace the example path below with that folder, then launch the game.

   ```sh
   export CIVCRAFT_SOURCE_DIR="/path/to/civ3-install"
   cargo play
   ```

Allow a few minutes for the first launch. Choose your world, civilization and opponents to begin. In a new terminal session, return to the CivCraft folder and repeat step 3.

### Playing and saving

- **Fullscreen** — Run `cargo play --fullscreen`. On macOS, press Control–Command–F to switch modes while playing.
- **Autosave** — Run `cargo play --autosave true` to save after every turn. Autosave is off by default.
- **Older campaigns** — Keep a backup before saving in a newer version. Check [save compatibility](docs/SAVE_COMPATIBILITY.md) if you have trouble loading a campaign.

## Known limitations

- The Civilopedia is unavailable.
- After victory or defeat, return to the main menu. Continuing a finished campaign is unavailable.
- Some rules still differ from *Conquests*.

## Acknowledgements

Thanks to Firaxis Games for *Civilization III* and to the [C3X community](https://github.com/maxpetul/C3X) for research that helped reverse engineer the original game. No C3X installation is required.

Thanks also to [Freeciv](https://www.freeciv.org/) for open-source strategy algorithms and to Snoopy and the Civilization III modding community for decades of artwork and research.

CivCraft is an independent fan project unaffiliated with Firaxis Games or 2K.

[Developer documentation](docs/README.md)
