# CivCraft v1.0.0

CivCraft 1.0 brings the standard *Civilization III: Conquests* campaign to Rust. Lead one of 31 civilizations through four eras, from your first settlement to the launch of a spaceship.

## Inside the campaign

- **Build an empire.** Assign citizens, connect strategic resources, and manage corruption and war weariness as your borders expand.
- **Choose your path to victory.** Field 92 unit types, negotiate alliances, or build enough culture to win with a single city. Conquest, domination, diplomacy, the space race, empire-wide culture, and a final score at the turn limit are all in play.
- **Explore a new world.** The Genesis map generator builds mountain ranges along plate boundaries and traces rivers using elevation and rainfall. Adjust world age, climate, and ocean coverage before you start.
- **Negotiate a different peace.** CivCraft adds espionage missions and vassal agreements. Once either side discovers Feudalism, a rival can become a vassal peacefully or capitulate in wartime.

Prefer a different look? Switch between the original terrain, CivCraft artwork, and three Snoopy variants without restarting your campaign. [Compare the same map across tilesets](https://github.com/michaelchu/CivCraft/blob/v1.0.0/README.md#tilesets).

## Play v1.0.0

**This is a source release.** You’ll need Git, Rust, and your own copy of *Civilization III* with *Conquests* for artwork and sound. Set the path below to the folder containing `Conquests`, `civ3PTW`, and `Art`.

```sh
git clone --branch v1.0.0 https://github.com/michaelchu/CivCraft.git
cd CivCraft
export CIVCRAFT_SOURCE_DIR="/path/to/civ3-install"
cargo play
```

Autosave is off by default. Use `cargo play --autosave true` to save after each turn. Back up [older saves](https://github.com/michaelchu/CivCraft/blob/v1.0.0/docs/SAVE_COMPATIBILITY.md) before overwriting them.

## Known limitations

The Civilopedia is unavailable, and campaigns end at victory or defeat. Some rules and AI decisions differ from the original. See the [rules comparison](https://github.com/michaelchu/CivCraft/blob/v1.0.0/docs/CIV3_RULES_AUDIT.md) for details.

Thanks to Firaxis Games, the C3X and Freeciv communities, Snoopy, and the Civ III modders whose work helped make this release possible.
