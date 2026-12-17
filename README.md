# CivCraft

**CivCraft is an independent Rust implementation of *Civilization III: Conquests*, built to recreate the original game as faithfully as possible.**

Requires a copy of *Civilization III* with the *Conquests* expansion for the original artwork and sound.

[Get started](#get-started) · [Gameplay](#gameplay) · [Custom features](#custom-features) · [Screenshots](#screenshots) · [Known limitations](#known-limitations)

![Rome and neighboring empires on CivCraft terrain](docs/screenshots/world.jpg)

## Gameplay

CivCraft recreates most of the core gameplay of the standard *Civilization III: Conquests* campaign. The game includes all 31 civilizations, the full roster of 92 units, the four-era technology tree and the original victory conditions.

The original *Conquests* rules file provides values such as unit strengths, production costs and technology prerequisites. For mechanics that the rules file leaves unexplained, the [C3X project](https://github.com/maxpetul/C3X) helped identify where to look in the original game executable. Comparing those findings with the Civilopedia helped reproduce details such as how corruption reduces commerce, when a unit can retreat and which tiles count toward domination.

The rules also account for interactions between culture, geography and military presence. For example, the chance of a captured city changing allegiance depends on local resistance, nearby foreign territory, relative culture, distance to each capital and the size of the garrison.

![City management with worked tiles, production and improvements](docs/screenshots/city.jpg)

### Campaign features

| Feature | What to expect |
| --- | --- |
| Units | 92 units, including 31 unique units and two produced by Wonders (Ancient Cavalry and Crusaders). |
| Cities | Food, shields and commerce from worked tiles. City growth, corruption, waste and happiness. Access to fresh water allows growth past size 6 without an Aqueduct. |
| Government | Government changes, anarchy, military support costs and war weariness. |
| Research | The four-era technology tree, research costs by difficulty and the original 4–50 turn research limits. |
| Workers and resources | Roads, irrigation, mines and railroads. Railroad construction requires access to both Iron and Coal. |
| Combat | Unit experience, terrain bonuses, retreat, bombardment, Armies and Military Great Leaders. |
| Culture and Wonders | Border expansion, cultural conversion, Great and Small Wonders, Golden Ages and Scientific Great Leaders. |
| Diplomacy | Embassies, trade in resources and technologies, peace treaties, alliances and right of passage. |
| Victory | Conquest, domination, diplomacy, the space race, and cultural victories for a single city or an entire empire. Highest score wins at the turn limit. |

Some rules and AI decisions still differ from the original. See the [rules comparison](docs/CIV3_RULES_AUDIT.md) for details.

## Custom features

### Genesis world generator

Genesis is the default map generator. Mountain ranges follow plate boundaries, and river paths depend on elevation and rainfall. World age, climate and ocean coverage are configurable during setup.

![Coastline, rivers and hills on a Genesis map with the CivCraft tileset](docs/screenshots/genesis.jpg)

### Tilesets

All map screenshots in this guide use the **CivCraft** tileset. You can switch terrain styles without starting a new campaign.

| Tileset | Launch command |
| --- | --- |
| Original Civilization III (default) | `cargo play` |
| CivCraft | `cargo play --tileset civcraft` |
| Snoopy’s Standard | `cargo play --tileset snoopy-standard` |
| Snoopy’s Greener | `cargo play --tileset snoopy-greener` |
| Snoopy’s Extended | `cargo play --tileset snoopy-extended` |

The CivCraft tileset includes AI-generated terrain and irrigation artwork. Snoopy’s tilesets require the corresponding artwork in the `civ3PTW/Scenarios` folder of your *Civilization III* installation.

### Diplomacy and espionage

CivCraft includes a custom espionage system and vassal agreements inspired by *Civilization IV*. Once either side discovers Feudalism, an AI rival can submit peacefully or capitulate during a war. Vassals retain control of cities, units, gold and research.

| Reviewing a treaty | Planning an espionage mission |
| --- | --- |
| ![Treaty terms with a rival leader](docs/screenshots/diplomacy.jpg) | ![Espionage mission options](docs/screenshots/espionage.jpg) |

## Screenshots

| Research | Foreign relations |
| --- | --- |
| ![The Science Advisor and technology tree](docs/screenshots/research.jpg) | ![The Foreign Advisor](docs/screenshots/foreign.jpg) |
| **Wonder completion** | **Space race** |
| ![A newly completed wonder](docs/screenshots/wonder.jpg) | ![Spaceship assembly](docs/screenshots/spaceship.jpg) |

| Comparing scores over time | Sumerian cultural victory |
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
   cargo play --tileset civcraft
   ```

Allow a few minutes for the first launch. Choose your world, civilization and opponents to begin. In a new terminal session, return to the CivCraft folder and repeat step 3.

### Playing and saving

- **Fullscreen** — Run `cargo play --fullscreen`. On macOS, press Control–Command–F to switch modes while playing.
- **Autosave** — Run `cargo play --autosave true` to save after every turn. Autosave is off by default.
- **Older campaigns** — Keep a backup before saving in a newer version. Check [save compatibility](docs/SAVE_COMPATIBILITY.md) if you have trouble loading a campaign.

## Known limitations

- The Civilopedia is unavailable.
- You can’t continue a campaign after victory or defeat.

## Acknowledgements

Thanks to Firaxis Games for *Civilization III* and to the C3X community for documenting the original game. No C3X installation is required.

CivCraft adapts parts of [Freeciv](https://www.freeciv.org/) and its Civ2Civ3 ruleset, including pathfinding, citizen assignment and AI planning. See the [Freeciv credits and modification history](FREECIV.md) and [upstream GNU GPL](COPYING.Freeciv).

Thanks to Snoopy and the Civilization III modding community for decades of artwork and research.

CivCraft is an independent fan project unaffiliated with Firaxis Games or 2K.

[Developer documentation](docs/README.md)
