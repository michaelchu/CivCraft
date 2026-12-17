# Civ III unit roster

The campaign has the 92 unit identities of the installed Conquests rules: 59
standard, 31 unique and two created by wonders (Ancient Cavalry and Crusader).
Their editable data is `data/rulesets/civcraft/content/units.toml`; art folders
are bound in `crates/civcraft-rules/src/rules/native/bindings.rs`. For gameplay rules, follow the
[source priority](../AGENTS.md#gameplay-authority) and [conversion audit](CIV3_RULES_AUDIT.md).

## Where it came from

The roster was exported from `Conquests/conquests.biq` (SHA-256
`1bd610ab1420217f7d64a9214b60c0bc7686e4781a0d6e66590171535495609c`). Its 141
unit rows repeat some types per civilization. The extraction tool is no longer
distributed; see `data/rulesets/civcraft/README.md`.

## Roster

"Modern Paratrooper" is the unit in the upgrade chain; "Paratrooper" is a
separate Conquests entry.

| Category | Civ III: Conquests identities |
| --- | --- |
| Civilian, reconnaissance, and special | Settler, Worker, Scout, Explorer, Leader, Army |
| Core land | Warrior, Archer, Spearman, Swordsman, Chariot, Horseman, Pikeman, Longbowman, Musketman, Knight, Rifleman, Cavalry, Infantry, Marine, Tank, Mech Infantry, Modern Armor |
| Artillery and missile | Catapult, Cannon, Artillery, Radar Artillery, Trebuchet, Cruise Missile, Tactical Nuke, ICBM |
| Naval | Galley, Curragh, Caravel, Dromon, Frigate, Man-O-War, Privateer, Galleon, Carrack, Ironclad, Transport, Carrier, Submarine, Destroyer, Battleship, AEGIS Cruiser, Nuclear Submarine, Cruiser |
| Air and airborne | Fighter, Bomber, Helicopter, Jet Fighter, Stealth Fighter, Stealth Bomber, F-15, Modern Paratrooper, Paratrooper |
| Unique, wonder, and expansion land units | Jaguar Warrior, Bowman, Hoplite, Impi, Legionary, Immortals, War Chariot, Rider, Mounted Warrior, Musketeer, Samurai, War Elephant, Cossack, Panzer, Keshik, Conquistador, Berserk, Sipahi, Gallic Swordsman, Ansar Warrior, Numidian Mercenary, Hwach'a, Medieval Infantry, Guerilla, Enkidu Warrior, Three-Man Chariot, Swiss Mercenary, Chasqui Scout, Javelin Thrower, TOW Infantry, Flak, Mobile SAM, Ancient Cavalry, Crusader |

Diplomat, Spy, Caravan and Freight are not units. Named leaders and Princess
prototypes belong to other game modes and are left out, as is scenario art.

## Unique units

Each belongs to one civilization and replaces the unit named.
`tests/fixtures/unit_availability_v1.json` pins the unit list of every
civilization.

| Expansion | Unique unit | Civilization | Replaces |
| --- | --- | --- | --- |
| Base | Bowman | Babylonian | Archer |
| Base | Cossack | Russian | Cavalry |
| Base | F-15 | American | Jet Fighter |
| Base | Hoplite | Greek | Spearman |
| Base | Impi | Zulu | Spearman |
| Base | Immortals | Persian | Swordsman |
| Base | Jaguar Warrior | Aztec | Warrior |
| Base | Legionary | Roman | Swordsman |
| Base | Man-O-War | English | Frigate |
| Base | Mounted Warrior | Iroquois | Horseman |
| Base | Musketeer | French | Musketman |
| Base | Panzer | German | Tank |
| Base | Rider | Chinese | Knight |
| Base | Samurai | Japanese | Knight |
| Base | War Chariot | Egyptian | Chariot |
| Base | War Elephant | Indian | Knight |
| Play the World | Ansar Warrior | Arabs | Knight |
| Play the World | Berserk | Vikings | Longbowman |
| Play the World | Conquistador | Spanish | Explorer |
| Play the World | Gallic Swordsman | Celts | Swordsman |
| Play the World | Hwach'a | Koreans | Cannon |
| Play the World | Keshik | Mongols | Knight |
| Play the World | Numidian Mercenary | Carthaginians | Spearman |
| Play the World | Sipahi | Ottomans | Cavalry |
| Conquests | Carrack | Portuguese | Caravel |
| Conquests | Chasqui Scout | Inca | Scout |
| Conquests | Dromon | Byzantines | Galley |
| Conquests | Enkidu Warrior | Sumerians | Warrior |
| Conquests | Javelin Thrower | Mayans | Archer |
| Conquests | Swiss Mercenary | Dutch | Pikeman |
| Conquests | Three-Man Chariot | Hittites | Chariot |

## Starting units

Every civilization starts with a Settler and a Worker. Expansionist ones
(Americans, Arabs, Hittites, Incans, Mongols, Portuguese, Russians and Zulus)
also get a Scout, which for the Incans is a Chasqui Scout.

## Art

- Names that differ from their folder: Numidian Mercenary uses `Libyan
  Mercenary`, Hwach'a uses `Hwacha`, Chasqui Scout uses `Chasquis Scout`.
- Leader and Army have one folder per era and follow the owner's research.
- Some folders appear in more than one edition. The two paratroopers differ by
  it: Modern Paratrooper uses the base art, Paratrooper the Conquests art.
- Some folders hold only an `.ini` and sounds, and share another unit's
  animations through relative Windows paths.
- Unused art folders are listed in
  [CIV3_SPRITE_USAGE_GAPS.md](CIV3_SPRITE_USAGE_GAPS.md).
