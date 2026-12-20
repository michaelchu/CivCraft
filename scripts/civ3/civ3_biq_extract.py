#!/usr/bin/env python3
"""Extract Civ III Conquests rule records from a `.biq` file into JSON fixtures.

AGENTS.md makes the installed game's `conquests.biq` a definite source for
gameplay rules. This script decodes it and writes the checked-in fixtures that
the civcraft-rules tests compare the native tables against:

    tests/fixtures/civ3_building_records.json    BLDG
    tests/fixtures/civ3_terrain_records.json     TERR
    tests/fixtures/civ3_government_records.json  GOVT
    tests/fixtures/civ3_rule_records.json        RULE
    tests/fixtures/civ3_difficulty_records.json  DIFF
    tests/fixtures/civ3_world_size_records.json  WSIZ
    tests/fixtures/civ3_civilization_records.json RACE (names, leader gender, governments, Great Leaders)
    tests/fixtures/civ3_barbarian_records.json   RACE 0 (the barbarian tribe names)

Usage:

    python3 scripts/civ3_biq_extract.py "$CIVCRAFT_SOURCE_DIR/Conquests/conquests.biq"
    python3 scripts/civ3_biq_extract.py BIQ --check        # fail if fixtures differ
    python3 scripts/civ3_biq_extract.py BIQ --raw-dir DIR  # also dump every decoded field

The shipped `conquests.biq` is PKWare DCL ("implode") compressed. It is
decompressed with a port of Mark Adler's `blast.c`; an already decompressed
file (starting with `BIC`) is read as is.

Record layouts follow Quintillus' BIQ editor (`Quint_Editor` `biqFile/*.java`
and `IO.java`), as ported in https://github.com/instafluff0/C3X_Editor
(`src/biq/biqSections.js`), cross-checked against
https://github.com/C7-Game/Prototype (`QueryCiv3/BiqSections`). Field names
in `--raw-dir` output keep those spec names; the fixtures use snake_case
names. Only the rule sections that precede the map data are decoded.
"""

from __future__ import annotations

import argparse
import json
import os
import struct
import sys

# ---------------------------------------------------------------------------
# PKWare DCL decompression (port of Mark Adler's blast.c)
# ---------------------------------------------------------------------------


class _Huffman:
    """Canonical Huffman decoding table built from blast.c's compact lengths."""

    def __init__(self, compact: list[int]):
        lengths: list[int] = []
        for byte in compact:
            lengths += [byte & 15] * ((byte >> 4) + 1)
        self.count = [0] * 14
        for length in lengths:
            self.count[length] += 1
        offsets = [0] * 14
        for length in range(1, 13):
            offsets[length + 1] = offsets[length] + self.count[length]
        self.symbol = [0] * len(lengths)
        for symbol, length in enumerate(lengths):
            if length:
                self.symbol[offsets[length]] = symbol
                offsets[length] += 1


_LITERAL_LENGTHS = [
    11, 124, 8, 7, 28, 7, 188, 13, 76, 4, 10, 8, 12, 10, 12, 10, 8, 23, 8, 9, 7, 6, 7, 8, 7, 6,
    55, 8, 23, 24, 12, 11, 7, 9, 11, 12, 6, 7, 22, 5, 7, 24, 6, 11, 9, 6, 7, 22, 7, 11, 38, 7, 9,
    8, 25, 11, 8, 11, 9, 12, 8, 12, 5, 38, 5, 38, 5, 11, 7, 5, 6, 21, 6, 10, 53, 8, 7, 24, 10, 27,
    44, 253, 253, 253, 252, 252, 252, 13, 12, 45, 12, 45, 12, 61, 12, 45, 44, 173,
]
_LENGTH_LENGTHS = [2, 35, 36, 53, 38, 23]
_DISTANCE_LENGTHS = [2, 20, 53, 230, 247, 151, 248]
_LENGTH_BASE = [3, 2, 4, 5, 6, 7, 8, 9, 10, 12, 16, 24, 40, 72, 136, 264]
_LENGTH_EXTRA = [0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]


def blast(data: bytes) -> bytes:
    """Decompress PKWare DCL ("implode") data."""
    literal = _Huffman(_LITERAL_LENGTHS)
    length_code = _Huffman(_LENGTH_LENGTHS)
    distance_code = _Huffman(_DISTANCE_LENGTHS)
    state = {"pos": 0, "buf": 0, "cnt": 0}

    def bits(need: int) -> int:
        value = state["buf"]
        while state["cnt"] < need:
            value |= data[state["pos"]] << state["cnt"]
            state["pos"] += 1
            state["cnt"] += 8
        state["buf"] = value >> need
        state["cnt"] -= need
        return value & ((1 << need) - 1)

    def decode(table: _Huffman) -> int:
        code = first = index = 0
        for length in range(1, 14):
            code |= bits(1) ^ 1  # DCL stores codes bit-inverted
            count = table.count[length]
            if code < first + count:
                return table.symbol[index + (code - first)]
            index += count
            first = (first + count) << 1
            code <<= 1
        raise ValueError("invalid DCL Huffman code")

    out = bytearray()
    coded_literals = bits(8)
    dictionary_bits = bits(8)
    if coded_literals not in (0, 1) or not 4 <= dictionary_bits <= 6:
        raise ValueError("not a PKWare DCL stream")
    while True:
        if bits(1):
            symbol = decode(length_code)
            length = _LENGTH_BASE[symbol] + bits(_LENGTH_EXTRA[symbol])
            if length == 519:  # end-of-stream marker
                break
            shift = 2 if length == 2 else dictionary_bits
            distance = (decode(distance_code) << shift) + bits(shift) + 1
            if distance > len(out):
                raise ValueError("DCL distance before start of output")
            for _ in range(length):
                out.append(out[-distance])
        else:
            out.append(decode(literal) if coded_literals else bits(8))
    return bytes(out)


# ---------------------------------------------------------------------------
# BIQ section reader
# ---------------------------------------------------------------------------

# Rule sections, in file order, of a Conquests (BICX, VER# major 12) file.
RULE_TAGS = ["VER#", "BLDG", "CTZN", "CULT", "DIFF", "ERAS", "ESPN", "EXPR", "GOOD", "GOVT",
             "RULE", "PRTO", "RACE", "TECH", "TFRM", "TERR", "WSIZ"]


def _cstr(raw: bytes) -> str:
    return raw.split(b"\0", 1)[0].decode("cp1252")


class _Record:
    """Sequential little-endian reader over one record's bytes."""

    def __init__(self, data: bytes):
        self.data = data
        self.offset = 0

    def int(self) -> int:
        value = struct.unpack_from("<i", self.data, self.offset)[0]
        self.offset += 4
        return value

    def byte(self) -> int:
        value = self.data[self.offset]
        self.offset += 1
        return value

    def float(self) -> float:
        value = struct.unpack_from("<f", self.data, self.offset)[0]
        self.offset += 4
        return value

    def str(self, size: int) -> str:
        value = _cstr(self.data[self.offset:self.offset + size])
        self.offset += size
        return value

    def raw(self, size: int) -> bytes:
        value = self.data[self.offset:self.offset + size]
        self.offset += size
        return value

    def done(self, what: str) -> None:
        if self.offset != len(self.data):
            raise ValueError(f"{what}: {len(self.data) - self.offset} undecoded bytes")


def read_sections(data: bytes) -> dict[str, list[bytes]]:
    if data[:4] != b"BICX":
        raise ValueError(f"expected a Conquests BICX file, found {data[:4]!r}")
    pos = 4
    sections: dict[str, list[bytes]] = {}
    for tag in RULE_TAGS:
        found = data[pos:pos + 4].decode("latin1")
        if found != tag:
            raise ValueError(f"expected section {tag} at {pos}, found {found!r}")
        count = struct.unpack_from("<i", data, pos + 4)[0]
        pos += 8
        records = []
        for _ in range(count):
            size = struct.unpack_from("<i", data, pos)[0]
            records.append(data[pos + 4:pos + 4 + size])
            pos += 4 + size
        sections[tag] = records
    return sections


def _flags(value: int, table: list[tuple[str, int]]) -> dict[str, bool]:
    unsigned = value & 0xFFFFFFFF
    out = {name: bool((unsigned >> bit) & 1) for name, bit in table}
    known = 0
    for _, bit in table:
        known |= 1 << bit
    unnamed = [bit for bit in range(32) if (unsigned & ~known) >> bit & 1]
    if unnamed:
        out["_unnamed_bits_set"] = unnamed
    return out


def _name(table: list[str], index: int) -> str | None:
    return table[index] if 0 <= index < len(table) else None


# ---------------------------------------------------------------------------
# Section decoders (full spec field names)
# ---------------------------------------------------------------------------

BLDG_SCALARS = [
    "doublesHappiness", "gainInEveryCity", "gainOnContinent", "reqImprovement", "cost", "culture",
    "bombardDefence", "navalBombardDefence", "defenceBonus", "navalDefenceBonus",
    "maintenanceCost", "happyAll", "happy", "unhappyAll", "unhappy", "numReqBuildings",
    "airPower", "navalPower", "pollution", "production", "reqGovernment", "spaceshipPart",
    "reqAdvance", "obsoleteBy", "reqResource1", "reqResource2", "improvements", "otherChar",
    "smallWonderCharacteristics", "wonderCharacteristics", "armiesRequired", "flavors",
    "questionMark", "unitProduced", "unitFrequency",
]
IMPROVEMENT_BITS = [
    ("centerOfEmpire", 0), ("veteranUnits", 1), ("increasedResearch", 2),
    ("increasedLuxuries", 3), ("increasedTaxes", 4), ("removePopPollution", 5),
    ("reduceBldgPollution", 6), ("resistantToBribery", 7), ("reducesCorruption", 8),
    ("doublesCityGrowthRate", 9), ("increasesLuxuryTrade", 10), ("allowCityLevel2", 11),
    ("allowCityLevel3", 12), ("replacesOtherWithThisTag", 13), ("mustBeNearWater", 14),
    ("mustBeNearRiver", 15), ("mayExplodeOrMeltdown", 16), ("veteranSeaUnits", 17),
    ("veteranAirUnits", 18), ("capitalization", 19), ("allowWaterTrade", 20),
    ("allowAirTrade", 21), ("reducesWarWeariness", 22), ("increasesShieldsInWater", 23),
    ("increasesFoodInWater", 24), ("increasesTradeInWater", 25), ("charmBarrier", 26),
    ("stealthAttackBarrier", 27), ("actsAsGeneralTelepad", 28), ("doublesSacrifice", 29),
    ("goodsMustBeInCityRadius", 31),
]
OTHER_BITS = [
    ("coastalInstallation", 0), ("militaryInstallation", 1), ("wonder", 2), ("smallWonder", 3),
    ("continentalMoodEffects", 4), ("researchInstallation", 5), ("tradeInstallation", 6),
    ("explorationInstallation", 7), ("placeOfWorship", 8), ("constructionInstallation", 9),
    ("agriculturalInstallation", 10), ("seafaringInstallation", 11),
]
SMALL_WONDER_BITS = [
    ("increasesChanceOfLeaderAppearance", 0), ("buildArmiesWithoutLeader", 1),
    ("buildLargerArmies", 2), ("treasuryEarnsInterest", 3), ("buildSpaceshipParts", 4),
    ("forbiddenPalace", 5), ("decreasesSuccessOfMissiles", 6), ("allowSpyMissions", 7),
    ("allowsHealingInEnemyTerritory", 8), ("requiresVictoriousArmy", 10),
    ("requiresEliteShip", 11),
]
WONDER_BITS = [
    ("safeSeaTravel", 0), ("gainAnyTechsKnownByTwoCivs", 1), ("doubleCombatVsBarbarians", 2),
    ("increasedShipMovement", 3), ("doublesResearchOutput", 4), ("increasedTrade", 5),
    ("cheaperUpgrades", 6), ("paysTradeMaintenance", 7), ("allowsNuclearWeapons", 8),
    ("doubleCityGrowth", 9), ("twoFreeAdvances", 10), ("empireReducesWarWeariness", 11),
    ("doubleCityDefences", 12), ("allowDiplomaticVictory", 13), ("plusTwoShipMovement", 14),
    ("questionMarkWonderTrait", 15), ("increasedArmyValue", 16), ("touristAttraction", 17),
]
BUILDING_FLAG_FIELDS = [
    ("improvements", IMPROVEMENT_BITS), ("otherChar", OTHER_BITS),
    ("smallWonderCharacteristics", SMALL_WONDER_BITS), ("wonderCharacteristics", WONDER_BITS),
]

CORRUPTION_LEVELS = ["Minimal", "Nuisance", "Problematic", "Rampant", "Catastrophic", "Communal",
                     "Off"]
HURRY_METHODS = ["Impossible", "Forced Labor", "Paid Labor"]
WAR_WEARINESS = ["None", "Low", "High"]
GOVT_TAIL = [
    "hurrying", "assimilationChance", "draftLimit", "militaryPoliceLimit", "rulerTitlePairsUsed",
    "prerequisiteTechnology", "scienceCap", "workerRate", "questionMarkTwo", "questionMarkThree",
    "questionMarkFour", "freeUnits", "freeUnitsPerTown", "freeUnitsPerCity",
    "freeUnitsPerMetropolis", "costPerUnit", "warWeariness", "xenophobic", "forceResettlement",
]

DIFF_SCALARS = [
    "contentCitizens", "maxGovtTransition", "AIDefenceStart", "AIOffenceStart", "extraStart1",
    "extraStart2", "additionalFreeSupport", "bonusForEachCity", "attackBarbariansBonus",
    "costFactor", "percentOptimal", "AIAITrade", "corruptionPercent", "militaryLaw",
]

RULE_SCALARS = [
    "advancedBarbarian", "basicBarbarian", "barbarianSeaUnit", "citiesForArmy",
    "chanceOfRioting", "draftTurnPenalty", "shieldCostInGold", "fortressDefenceBonus",
    "citizensAffectedByHappyFace", "questionMark1", "questionMark2", "forestValueInShields",
    "shieldValueInGold", "citizenValueInShields", "defaultDifficultyLevel", "battleCreatedUnit",
    "buildArmyUnit", "buildingDefensiveBonus", "citizenDefensiveBonus", "defaultMoneyResource",
    "chanceToInterceptAirMissions", "chanceToInterceptStealthMissions", "startingTreasury",
    "questionMark3", "foodConsumptionPerCitizen", "riverDefensiveBonus", "turnPenaltyForWhip",
    "scout", "slave", "roadMovementRate", "startUnit1", "startUnit2", "WLTKDMinimumPop",
    "townDefenceBonus", "cityDefenceBonus", "metropolisDefenceBonus", "maxCity1Size",
    "maxCity2Size", "questionMark4", "fortificationsDefenceBonus",
]
RULE_TAIL = [
    "borderExpansionMultiplier", "borderFactor", "futureTechCost", "goldenAgeDuration",
    "maximumResearchTime", "minimumResearchTime", "flagUnit", "upgradeCost",
]
RULE_UNIT_FIELDS = ["advancedBarbarian", "basicBarbarian", "barbarianSeaUnit",
                    "battleCreatedUnit", "buildArmyUnit", "scout", "slave", "startUnit1",
                    "startUnit2", "flagUnit"]

PRTO_PRIMARY = [
    "bombardStrength", "bombardRange", "capacity", "shieldCost", "defence", "iconIndex",
    "attack", "operationalRange", "populationCost", "rateOfFire", "movement", "requiredTech",
    "upgradeTo", "requiredResource1", "requiredResource2", "requiredResource3",
    "unitAbilities", "AIStrategy", "availableTo", "standardOrdersSpecialActions", "airMissions",
    "unitClass", "otherStrategy", "hitPointBonus", "PTWStandardOrders", "PTWSpecialActions",
    "PTWWorkerActions", "PTWAirMissions", "PTWActionsMix",
]
UNIT_ABILITY_BITS = [
    ("wheeled", 0), ("footSoldier", 1), ("blitz", 2), ("cruiseMissile", 3),
    ("allTerrainAsRoads", 4), ("radar", 5), ("amphibiousUnit", 6), ("invisible", 7),
    ("transportsOnlyAirUnits", 8), ("draftable", 9), ("immobile", 10), ("sinksInSea", 11),
    ("sinksInOcean", 12), ("flagUnit", 13), ("transportsOnlyFootUnits", 14),
    ("startsGoldenAge", 15), ("nuclearWeapon", 16), ("hiddenNationality", 17), ("army", 18),
    ("leader", 19), ("infiniteBombardRange", 20), ("stealth", 21), ("detectInvisible", 22),
    ("tacticalMissile", 23), ("transportsOnlyTacticalMissiles", 24),
    ("rangedAttackAnimations", 25), ("rotateBeforeAttack", 26), ("lethalLandBombardment", 27),
    ("lethalSeaBombardment", 28), ("king", 29), ("requiresEscort", 30),
]
UNIT_CLASSES = ["Land", "Sea", "Air"]


def decode(data: bytes) -> dict:
    """Decode the rule sections into dictionaries keyed by spec field names."""
    sections = read_sections(data)
    names = {
        "TECH": [_cstr(b[0:32]) for b in sections["TECH"]],
        "GOOD": [_cstr(b[0:24]) for b in sections["GOOD"]],
        "BLDG": [_cstr(b[64:96]) for b in sections["BLDG"]],
        "GOVT": [_cstr(b[24:88]) for b in sections["GOVT"]],
        "PRTO": [_cstr(b[4:36]) for b in sections["PRTO"]],
        "ESPN": [_cstr(b[128:192]) for b in sections["ESPN"]],
        "EXPR": [_cstr(b[0:32]) for b in sections["EXPR"]],
    }
    tech, good, bldg_names, govt_names, prto_names = (
        names["TECH"], names["GOOD"], names["BLDG"], names["GOVT"], names["PRTO"])

    reader = _Record(sections["VER#"][0])
    version = {"unknown1": reader.int(), "unknown2": reader.int(),
               "major_version": reader.int(), "minor_version": reader.int(),
               "description": reader.str(640), "title": reader.str(64)}
    if version["major_version"] != 12:
        raise ValueError(f"expected BIQ major version 12, found {version['major_version']}")

    buildings = []
    for index, raw in enumerate(sections["BLDG"]):
        r = _Record(raw)
        rec = {"index": index, "description": r.str(64), "name": r.str(32),
               "civilopediaEntry": r.str(32)}
        for key in BLDG_SCALARS:
            rec[key] = r.int()
        r.done(rec["name"])
        for key, table in BUILDING_FLAG_FIELDS:
            rec[f"{key}_flags"] = _flags(rec[key], table)
        rec["_resolved"] = {
            "doublesHappiness": _name(bldg_names, rec["doublesHappiness"]),
            "gainInEveryCity": _name(bldg_names, rec["gainInEveryCity"]),
            "gainOnContinent": _name(bldg_names, rec["gainOnContinent"]),
            "reqImprovement": _name(bldg_names, rec["reqImprovement"]),
            "reqGovernment": _name(govt_names, rec["reqGovernment"]),
            "reqAdvance": _name(tech, rec["reqAdvance"]),
            "obsoleteBy": _name(tech, rec["obsoleteBy"]),
            "reqResource1": _name(good, rec["reqResource1"]),
            "reqResource2": _name(good, rec["reqResource2"]),
            "unitProduced": _name(prto_names, rec["unitProduced"]),
        }
        buildings.append(rec)

    difficulties = []
    for index, raw in enumerate(sections["DIFF"]):
        r = _Record(raw)
        rec = {"index": index, "name": r.str(64)}
        for key in DIFF_SCALARS:
            rec[key] = r.int()
        r.done(rec["name"])
        difficulties.append(rec)

    governments = []
    for index, raw in enumerate(sections["GOVT"]):
        r = _Record(raw)
        rec = {"index": index}
        for key in ["defaultType", "transitionType", "requiresMaintenance", "questionMarkOne",
                    "tilePenalty", "commerceBonus"]:
            rec[key] = r.int()
        rec["name"] = r.str(64)
        rec["civilopediaEntry"] = r.str(32)
        for n in range(1, 5):
            rec[f"maleRulerTitle{n}"] = r.str(32)
            rec[f"femaleRulerTitle{n}"] = r.str(32)
        for key in ["corruption", "immuneTo", "diplomatLevel", "spyLevel", "numberOfGovernments"]:
            rec[key] = r.int()
        rec["relations"] = [
            {"government": _name(govt_names, g), "canBribe": r.int(),
             "briberyModifier": r.int(), "resistanceModifier": r.int()}
            for g in range(rec["numberOfGovernments"])
        ]
        for key in GOVT_TAIL:
            rec[key] = r.int()
        r.done(rec["name"])
        rec["_resolved"] = {
            "corruption": _name(CORRUPTION_LEVELS, rec["corruption"]),
            "hurrying": _name(HURRY_METHODS, rec["hurrying"]),
            "warWeariness": _name(WAR_WEARINESS, rec["warWeariness"]),
            "prerequisiteTechnology": _name(tech, rec["prerequisiteTechnology"]),
            "immuneTo": _name(names["ESPN"], rec["immuneTo"]),
            "diplomatLevel": _name(names["EXPR"], rec["diplomatLevel"]),
            "spyLevel": _name(names["EXPR"], rec["spyLevel"]),
        }
        governments.append(rec)

    units = []
    for index, raw in enumerate(sections["PRTO"]):
        r = _Record(raw)
        rec = {"index": index, "zoneOfControl": r.int(), "name": r.str(32),
               "civilopediaEntry": r.str(32)}
        for key in PRTO_PRIMARY:
            rec[key] = r.int()
        rec["bombardEffects"] = r.int()
        rec["ignoreMovementCost"] = [r.byte() for _ in range(14)]
        rec["requiresSupport"] = r.int()
        rec["useExactCost"] = r.int()
        rec["telepadRange"] = r.int()
        rec["questionMark3"] = r.int()
        rec["legalUnitTelepads"] = [r.int() for _ in range(r.int())]
        rec["enslaveResultsIn"] = r.int()
        rec["questionMark5"] = r.int()
        rec["stealthTargets"] = [r.int() for _ in range(r.int())]
        rec["questionMark6"] = r.int()
        rec["legalBuildingTelepads"] = [r.int() for _ in range(r.int())]
        rec["createsCraters"] = r.byte()
        rec["workerStrengthFloat"] = r.float()
        rec["questionMark8"] = r.int()
        rec["airDefence"] = r.int()
        r.done(rec["name"])
        rec["unitAbilities_flags"] = _flags(rec["unitAbilities"], UNIT_ABILITY_BITS)
        rec["_resolved"] = {
            "unitClass": _name(UNIT_CLASSES, rec["unitClass"]),
            "requiredTech": _name(tech, rec["requiredTech"]),
            "upgradeTo": _name(prto_names, rec["upgradeTo"]),
        }
        units.append(rec)

    rules = []
    for raw in sections["RULE"]:
        r = _Record(raw)
        rec = {"townName": r.str(32), "cityName": r.str(32), "metropolisName": r.str(32)}
        rec["numSpaceshipParts"] = r.int()
        rec["numberOfPartsRequired"] = [r.int() for _ in range(rec["numSpaceshipParts"])]
        for key in RULE_SCALARS:
            rec[key] = r.int()
        rec["numCultureLevels"] = r.int()
        rec["culturalLevelNames"] = [r.str(64) for _ in range(rec["numCultureLevels"])]
        for key in RULE_TAIL:
            rec[key] = r.int()
        r.done("RULE")
        rec["_resolved"] = {key: _name(prto_names, rec[key]) for key in RULE_UNIT_FIELDS}
        rules.append(rec)

    terrains = []
    for index, raw in enumerate(sections["TERR"]):
        r = _Record(raw)
        rec = {"index": index, "numTotalResources": r.int()}
        mask = r.raw((rec["numTotalResources"] + 7) // 8)
        rec["possibleResources"] = [good[i] for i in range(rec["numTotalResources"])
                                    if mask[i // 8] >> (i % 8) & 1]
        rec["name"] = r.str(32)
        rec["civilopediaEntry"] = r.str(32)
        for key in ["foodBonus", "shieldsBonus", "commerceBonus", "defenceBonus", "movementCost",
                    "food", "shields", "commerce", "workerJob", "pollutionEffect"]:
            rec[key] = r.int()
        for key in ["allowCities", "allowColonies", "impassable", "impassableByWheeled",
                    "allowAirfields", "allowForts", "allowOutposts", "allowRadarTowers"]:
            rec[key] = r.byte()
        rec["questionMark"] = r.int()
        rec["landmarkEnabled"] = r.byte()
        for key in ["landmarkFood", "landmarkShields", "landmarkCommerce", "landmarkFoodBonus",
                    "landmarkShieldsBonus", "landmarkCommerceBonus", "landmarkMovementCost",
                    "landmarkDefenceBonus"]:
            rec[key] = r.int()
        rec["landmarkName"] = r.str(32)
        rec["landmarkCivilopediaEntry"] = r.str(32)
        rec["questionMark2"] = r.int()
        rec["terrainFlags"] = r.int()
        rec["diseaseStrength"] = r.int()
        r.done(rec["name"])
        terrains.append(rec)

    world_sizes = []
    for index, raw in enumerate(sections["WSIZ"]):
        r = _Record(raw)
        rec = {"index": index, "optimalNumberOfCities": r.int(), "techRate": r.int()}
        rec["empty24"] = r.raw(24).hex()
        rec["name"] = r.str(32)
        for key in ["height", "distanceBetweenCivs", "numberOfCivs", "width"]:
            rec[key] = r.int()
        r.done(rec["name"])
        world_sizes.append(rec)

    # RACE: the numbers between the civilization's gender and the scientific
    # leaders (colors, free technologies, flavors) are skipped.
    races = []
    for index, raw in enumerate(sections["RACE"]):
        r = _Record(raw)
        rec = {"index": index}
        rec["cityNames"] = [r.str(24) for _ in range(r.int())]
        rec["militaryLeaders"] = [r.str(32) for _ in range(r.int())]
        rec["leaderName"] = r.str(32)
        rec["leaderTitle"] = r.str(24)
        rec["civilopediaEntry"] = r.str(32)
        rec["adjective"] = r.str(40)
        rec["civilizationName"] = r.str(40)
        rec["noun"] = r.str(40)
        r.raw(4 * 260 + 4 * 260)  # forward and reverse leader-head file names
        rec["cultureGroup"] = r.int()
        rec["leaderGender"] = r.int()
        rec["civilizationGender"] = r.int()
        rec["aggressionLevel"] = r.int()
        r.int()  # civilization counter
        rec["shunnedGovernment"] = r.int()
        rec["favoriteGovernment"] = r.int()
        r.raw(4 * 9)  # colors, free technologies, traits, governor settings
        rec["buildOften"] = r.int()
        r.raw(4 * 5)
        rec["scientificLeaders"] = [r.str(32) for _ in range(r.int())]
        r.done(rec["civilizationName"])
        rec["_resolved"] = {
            "shunnedGovernment": _name(govt_names, rec["shunnedGovernment"]),
            "favoriteGovernment": _name(govt_names, rec["favoriteGovernment"]),
        }
        races.append(rec)

    return {"version": version, "names": names, "bldg": buildings, "diff": difficulties,
            "govt": governments, "prto": units, "rule": rules, "terr": terrains,
            "wsiz": world_sizes, "race": races}


# ---------------------------------------------------------------------------
# Fixtures (snake_case, one record per line)
# ---------------------------------------------------------------------------


def _set_flags(record: dict) -> list[str]:
    return [name for key, table in BUILDING_FLAG_FIELDS
            for name, _ in table if record[f"{key}_flags"][name]]


# BLDG installation flags, in the fixture's alphabetical trait order.
BUILDING_TRAITS = {
    "agricultural": "agriculturalInstallation",
    "commercial": "tradeInstallation",
    "expansionist": "explorationInstallation",
    "industrious": "constructionInstallation",
    "militaristic": "militaryInstallation",
    "religious": "placeOfWorship",
    "scientific": "researchInstallation",
    "seafaring": "seafaringInstallation",
}


def building_fixture(decoded: dict) -> list[dict]:
    out = []
    for rec in decoded["bldg"]:
        flags = _set_flags(rec)
        resolved = rec["_resolved"]
        out.append({
            "name": rec["name"],
            "unlock_technology": resolved["reqAdvance"] or "",
            "required_building": resolved["reqImprovement"] or "",
            "required_resources": [x for x in (resolved["reqResource1"], resolved["reqResource2"])
                                   if x],
            "obsolete_by_technology": resolved["obsoleteBy"] or "",
            "upkeep": rec["maintenanceCost"],
            "source_cost": rec["cost"],
            "traits": [trait for trait, flag in BUILDING_TRAITS.items() if flag in flags],
            "culture": rec["culture"],
            "pollution": rec["pollution"],
            "defence_bonus": rec["defenceBonus"],
            "naval_defence_bonus": rec["navalDefenceBonus"],
            "bombard_defence": rec["bombardDefence"],
            "naval_bombard_defence": rec["navalBombardDefence"],
            "naval_power": rec["navalPower"],
            "air_power": rec["airPower"],
            "happy": rec["happy"],
            "happy_all": rec["happyAll"],
            "production": rec["production"],
            "spaceship_part": rec["spaceshipPart"] >= 0,
            "gain_in_every_city": resolved["gainInEveryCity"] or "",
            "gain_on_continent": resolved["gainOnContinent"] or "",
            "flags": flags,
        })
    return out


def terrain_fixture(decoded: dict) -> list[dict]:
    return [{
        "name": t["name"], "food": t["food"], "shields": t["shields"],
        "commerce": t["commerce"], "irrigation_bonus": t["foodBonus"],
        "mining_bonus": t["shieldsBonus"], "road_bonus": t["commerceBonus"],
        "defense_bonus": t["defenceBonus"], "movement_cost": t["movementCost"],
        "allow_cities": bool(t["allowCities"]),
    } for t in decoded["terr"]]


def government_fixture(decoded: dict) -> list[dict]:
    return [{
        "name": g["name"],
        "prerequisite_technology": g["_resolved"]["prerequisiteTechnology"] or "",
        "corruption": g["_resolved"]["corruption"],
        "hurrying": g["_resolved"]["hurrying"],
        "war_weariness": g["warWeariness"],
        "draft_limit": g["draftLimit"],
        "military_police_limit": g["militaryPoliceLimit"],
        # Civilopedia "Worker efficiency": workerRate x 50%.
        "worker_rate": g["workerRate"],
        "science_cap": g["scienceCap"],
        "assimilation_chance": g["assimilationChance"],
        "tile_penalty": bool(g["tilePenalty"]),
        "commerce_bonus": bool(g["commerceBonus"]),
        "requires_maintenance": bool(g["requiresMaintenance"]),
        # Flat free units; -1 means every unit is free.
        "free_units": g["freeUnits"],
        "free_units_per_town": g["freeUnitsPerTown"],
        "free_units_per_city": g["freeUnitsPerCity"],
        "free_units_per_metropolis": g["freeUnitsPerMetropolis"],
        "cost_per_unit": g["costPerUnit"],
        "xenophobic": bool(g["xenophobic"]),
        "force_resettlement": bool(g["forceResettlement"]),
        # The forms of address in use: the first `rulerTitlePairsUsed` pairs.
        "male_ruler_titles": [g[f"maleRulerTitle{n}"]
                              for n in range(1, g["rulerTitlePairsUsed"] + 1)],
        "female_ruler_titles": [g[f"femaleRulerTitle{n}"]
                                for n in range(1, g["rulerTitlePairsUsed"] + 1)],
    } for g in decoded["govt"]]


def rule_fixture(decoded: dict) -> list[dict]:
    out = []
    for rec in decoded["rule"]:
        out.append({
            "town_name": rec["townName"],
            "city_name": rec["cityName"],
            "metropolis_name": rec["metropolisName"],
            "max_city1_size": rec["maxCity1Size"],
            "max_city2_size": rec["maxCity2Size"],
            "town_defence_bonus": rec["townDefenceBonus"],
            "city_defence_bonus": rec["cityDefenceBonus"],
            "metropolis_defence_bonus": rec["metropolisDefenceBonus"],
            "fortress_defence_bonus": rec["fortressDefenceBonus"],
            "fortifications_defence_bonus": rec["fortificationsDefenceBonus"],
            "river_defensive_bonus": rec["riverDefensiveBonus"],
            "building_defensive_bonus": rec["buildingDefensiveBonus"],
            "citizen_defensive_bonus": rec["citizenDefensiveBonus"],
            "food_consumption_per_citizen": rec["foodConsumptionPerCitizen"],
            "shield_cost_in_gold": rec["shieldCostInGold"],
            "shield_value_in_gold": rec["shieldValueInGold"],
            "citizen_value_in_shields": rec["citizenValueInShields"],
            "forest_value_in_shields": rec["forestValueInShields"],
            "turn_penalty_for_whip": rec["turnPenaltyForWhip"],
            "draft_turn_penalty": rec["draftTurnPenalty"],
            "cities_for_army": rec["citiesForArmy"],
            "chance_of_rioting": rec["chanceOfRioting"],
            "wltkd_minimum_pop": rec["WLTKDMinimumPop"],
            "default_difficulty_level": rec["defaultDifficultyLevel"],
            "road_movement_rate": rec["roadMovementRate"],
            "starting_treasury": rec["startingTreasury"],
            "chance_to_intercept_air_missions": rec["chanceToInterceptAirMissions"],
            "chance_to_intercept_stealth_missions": rec["chanceToInterceptStealthMissions"],
            "golden_age_duration": rec["goldenAgeDuration"],
            "minimum_research_time": rec["minimumResearchTime"],
            "maximum_research_time": rec["maximumResearchTime"],
            "future_tech_cost": rec["futureTechCost"],
            "upgrade_cost": rec["upgradeCost"],
            "border_factor": rec["borderFactor"],
            "border_expansion_multiplier": rec["borderExpansionMultiplier"],
            "cultural_level_names": rec["culturalLevelNames"],
            "spaceship_parts_required": rec["numberOfPartsRequired"],
            "units": {key: rec["_resolved"][key] for key in RULE_UNIT_FIELDS},
        })
    return out


def difficulty_fixture(decoded: dict) -> list[dict]:
    return [{
        "name": d["name"],
        "content_citizens": d["contentCitizens"],
        "max_government_transition": d["maxGovtTransition"],
        "ai_defence_start": d["AIDefenceStart"],
        "ai_offence_start": d["AIOffenceStart"],
        "extra_start_settlers": d["extraStart1"],
        "extra_start_workers": d["extraStart2"],
        "additional_free_support": d["additionalFreeSupport"],
        "bonus_for_each_city": d["bonusForEachCity"],
        "attack_barbarians_bonus": d["attackBarbariansBonus"],
        "cost_factor": d["costFactor"],
        "percent_optimal": d["percentOptimal"],
        "ai_to_ai_trade_rate": d["AIAITrade"],
        "corruption_percent": d["corruptionPercent"],
        "military_law": d["militaryLaw"],
    } for d in decoded["diff"]]


def world_size_fixture(decoded: dict) -> list[dict]:
    return [{
        "name": w["name"],
        "optimal_number_of_cities": w["optimalNumberOfCities"],
        "tech_rate": w["techRate"],
        "width": w["width"],
        "height": w["height"],
        "number_of_civs": w["numberOfCivs"],
        "distance_between_civs": w["distanceBetweenCivs"],
    } for w in decoded["wsiz"]]


def civilization_fixture(decoded: dict) -> list[dict]:
    # Record 0 is the barbarians, who have no leader to address.
    return [{
        "civilization": c["civilizationName"],
        "noun": c["noun"],
        "leader": c["leaderName"],
        "leader_title": c["leaderTitle"],
        # BIQ RACE `leaderGender`: 0 male, 1 female.
        "leader_gender": ["male", "female"][c["leaderGender"]],
        "aggression": c["aggressionLevel"],
        "favorite_government": c["_resolved"]["favoriteGovernment"],
        "shunned_government": c["_resolved"]["shunnedGovernment"],
        # What its cities prefer to build, one bit per governor category.
        "build_often": c["buildOften"],
        # The names of its Great Leaders, in the order they appear.
        "military_leaders": c["militaryLeaders"],
        "scientific_leaders": c["scientificLeaders"],
    } for c in decoded["race"][1:]]


def barbarian_fixture(decoded: dict) -> list[dict]:
    # script.txt: "BARBARIAN = a barbarian tribe (See the Races Tab, select
    # Barbarian Chiefdom, and look at the "city Names" list." That is RACE 0.
    return [{"tribes": decoded["race"][0]["cityNames"]}]


FIXTURES = {
    "civ3_building_records.json": building_fixture,
    "civ3_terrain_records.json": terrain_fixture,
    "civ3_government_records.json": government_fixture,
    "civ3_rule_records.json": rule_fixture,
    "civ3_difficulty_records.json": difficulty_fixture,
    "civ3_world_size_records.json": world_size_fixture,
    "civ3_civilization_records.json": civilization_fixture,
    "civ3_barbarian_records.json": barbarian_fixture,
}


def fixture_text(records: list[dict]) -> str:
    lines = ",\n".join(json.dumps(record, ensure_ascii=False) for record in records)
    return f"[\n{lines}\n]\n"


def load_biq(path: str) -> bytes:
    with open(path, "rb") as handle:
        data = handle.read()
    return data if data[:3] == b"BIC" else blast(data)


def main(argv: list[str]) -> int:
    root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("biq", help="path to conquests.biq (compressed or decompressed)")
    parser.add_argument("--out", default=os.path.join(root, "tests", "fixtures"),
                        help="fixture directory (default: tests/fixtures)")
    parser.add_argument("--check", action="store_true",
                        help="compare with the fixtures on disk instead of writing them")
    parser.add_argument("--raw-dir", help="also write every decoded field to DIR/<section>.json")
    args = parser.parse_args(argv)

    decoded = decode(load_biq(args.biq))
    if args.raw_dir:
        os.makedirs(args.raw_dir, exist_ok=True)
        for section in ["version", "names", "bldg", "diff", "govt", "prto", "rule", "terr",
                        "wsiz", "race"]:
            with open(os.path.join(args.raw_dir, f"{section}.json"), "w",
                      encoding="utf-8") as handle:
                json.dump(decoded[section], handle, indent=1, ensure_ascii=False)

    stale = []
    for filename, build in FIXTURES.items():
        text = fixture_text(build(decoded))
        path = os.path.join(args.out, filename)
        if args.check:
            try:
                with open(path, encoding="utf-8") as handle:
                    current = handle.read()
            except FileNotFoundError:
                current = None
            if current != text:
                stale.append(filename)
        else:
            with open(path, "w", encoding="utf-8") as handle:
                handle.write(text)
            print(f"wrote {path} ({len(build(decoded))} records)")
    if stale:
        print("fixtures differ from the BIQ: " + ", ".join(stale), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
