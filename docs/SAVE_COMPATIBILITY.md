# Campaign save compatibility

CivCraft writes **0x4E**. The loader recognizes layouts **0x3E through
0x4E**, but rejects the retired 56-word random stream in every layout.
Use the build that wrote those campaigns, or any campaign from 0x3D or
earlier. Single-word Conquests and xorshift states still load. Random
calls with bounds zero and one now advance the Conquests stream, so
future turns can differ even when a save loads successfully.

Existing maps load from their stored tiles. Starting
a fresh campaign from an old seed can produce a different map. Routing,
governor and AI changes can also change future turns in a loaded game.
Keep an original copy for use with 0x4D builds.

The two former begin-turn culture and literacy fields keep their positions.
Old values round-trip unchanged. New campaigns leave them at zero and
read live values instead. The byte-stability fixture supplies historical
culture values to check the original fingerprints. The layout is unchanged.
City handovers, displacement destinations and AI offers can differ on resume.

## What survives a load

Interactive games clear movement destinations on load. All-computer games
resume valid orders for surviving units. The loader validates destinations
in both cases. Query caches are rebuilt as needed. Traces and analytics
start fresh.

An older save can load successfully and still lack information a newer version
uses to make decisions. For example, 0x3E has no worker task records. Use a
checkpoint created by the build under test for deterministic replay comparisons.

## Supported layouts

The table lists the information each layout introduced. When loading an older
format the decoder supplies defaults for later additions. Missing bytes within
the declared layout are an error.

| Format | Saved information |
| --- | --- |
| 0x3E | Oldest supported core, including agent diplomatic news |
| 0x3F | AI worker tasks, including tasks without destinations |
| 0x40 | Civil Engineer shield production |
| 0x41 | Forced labor timers, city culture and conversion state, attack and promotion flags, camps, draft timers, war weariness, structure ownership and leadership |
| 0x42 | Forest planting and clearing history |
| 0x43 | Nuclear event count |
| 0x44 | Airfields that have sent an airlift this turn |
| 0x45 | Border trespass records |
| 0x46 | AI land targets |
| 0x47 | Diplomatic records and dealings, including cooldowns |
| 0x48 | Secondary-role ship orders and ships |
| 0x49 | Resource raiders |
| 0x4A | Disease source in the former one-byte pending-outbreak slot |
| 0x4B | Exhausted land and sea exploration regions by player |
| 0x4C | Active AI explorers, culture income and peace clauses in mixed deals |
| 0x4E | Single-word Conquests stream. Multiword states no longer load |
| 0x4D | Queued Explore directions and optional Turnless clock with pending events |

Before 0x41, saved camps lack a tile and cannot be restored. A city without
citizen age records treats its residents as born when the city was founded.
The current forced labor timer starts empty on these older layouts.

For disease, the former false value (0) means no pending strike. True (1)
uses Jungle because the original cause was unavailable. The current writer
also stores Marsh (2) and Flood Plains (3). A change in worked tiles does
not change the stored cause.

Earlier campaigns start without the missing exploration records, peace
markers or Turnless clock. A saved clock retains its deadlines. Peer
readiness and messages are transient. [Reconnect the session](civ3-rules-audit/movement-refusals-and-sync.md#using-the-peer-api)
after loading. Builds predating peer timing may reject an 0x4D save
while a change to the Turnless interval is queued.

## Diplomacy and intelligence

The core saves agreements, each subject's original land total, independence
eligibility and negotiation cooldowns. Pending submission terms travel with
the treaty offer. The game derives military access and one-way shared sight
from agreements. Remembered map knowledge persists separately.
See [Vassal states](VASSAL_STATES.md).

Embassies, planted spies and their veteran status, failed planting turns and
the expiration of stolen plans belong to each direction of a diplomatic
relationship. Loading preserves them. A public projection for an imagined
game reveals only the viewing side's embassy among these fields.

## Maintaining the binary format

The [writer and restoration code](../crates/civcraft-sim/src/sim/io/save.rs)
use a ten-byte header consisting of `CIVCRAFT`, a zero byte and the version.
The [layout decoder](../crates/civcraft-sim/src/sim/io/save/layout.rs)
selects the exact payload shape before the file body is read. The reader
limits payload size and rejects unsupported headers, truncation, trailing
bytes and invalid campaign state.

Bincode stores fields by position. Preserve field types, order, enum codes
and collection ordering. The [core schema](../crates/civcraft-sim/src/sim/io/save/schema.rs)
and [city record](../crates/civcraft-sim/src/sim/io/save/city_record.rs)
retain slots for older mechanics. Some fields, including the old interception
flag and upkeep loss turn, round-trip their values. Others, including retired
trust and cause-for-war fields, consume the saved bytes and reset to defaults.
Neither policy authorizes removing the slot. The global Apollo flag is retired.
Each civilization qualifies through its own Apollo Program.

## Verification

Run from the application root.

```sh
cargo test --offline -p civcraft-sim --lib -- io::save campaign_reload
```

The [save tests](../crates/civcraft-sim/src/sim/io/save/tests.rs) pin payload
lengths and FNV-1a fingerprints for all supported versions. Historical payloads
are reconstructed from a seeded campaign with version-specific field lists.
The fixtures simulate historical layouts. They do not include archived player files. A changed fingerprint
can also indicate changed simulation behavior during the opening turns.
Investigate before updating it. A decoder-only refactor should preserve every
fingerprint. The current byte stability fixture clears interactive orders
before the round trip so cancellation does not affect the comparison.

After [military pursuit changed](civ3-rules-audit/dependency-replacements.md#military-pursuit-and-offensive-reinforcements),
the two pursuit maps remain in their original slots. The loader discards
their contents and the writer emits empty maps. Removing the position
snapshot shortens the eight-turn fixture by 39 bytes. The version 65 test
also reconstructs the populated snapshot, checks the original fingerprint
and compares the campaigns after loading both forms.
