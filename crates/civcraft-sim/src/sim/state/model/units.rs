//! Unit kinds and their ruleset-facing identity.

use crate::rules::Tech;
use crate::sim::unit_catalog;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct UnitKind(pub usize);

#[allow(dead_code, non_upper_case_globals)]
impl UnitKind {
    // Conquests campaign identities in `content/units.toml` order.
    pub const Settler: Self = Self(0);
    pub const Worker: Self = Self(1);
    pub const Scout: Self = Self(2);
    pub const Explorer: Self = Self(3);
    pub const Marine: Self = Self(4);
    pub const ModernParatrooper: Self = Self(5);
    pub const Warrior: Self = Self(6);
    pub const Archer: Self = Self(7);
    pub const Spearman: Self = Self(8);
    pub const Swordsman: Self = Self(9);
    pub const Chariot: Self = Self(10);
    pub const Horseman: Self = Self(11);
    pub const Pikeman: Self = Self(12);
    pub const Longbowman: Self = Self(13);
    pub const Musketman: Self = Self(14);
    pub const Knight: Self = Self(15);
    pub const Rifleman: Self = Self(16);
    pub const Cavalry: Self = Self(17);
    pub const Infantry: Self = Self(18);
    pub const Tank: Self = Self(19);
    pub const MechInfantry: Self = Self(20);
    pub const ModernArmor: Self = Self(21);
    pub const Catapult: Self = Self(22);
    pub const Cannon: Self = Self(23);
    pub const Artillery: Self = Self(24);
    pub const RadarArtillery: Self = Self(25);
    pub const CruiseMissile: Self = Self(26);
    pub const TacticalNuke: Self = Self(27);
    pub const ICBM: Self = Self(28);
    pub const Galley: Self = Self(29);
    pub const Caravel: Self = Self(30);
    pub const Frigate: Self = Self(31);
    pub const Galleon: Self = Self(32);
    pub const Ironclad: Self = Self(33);
    pub const Transport: Self = Self(34);
    pub const Carrier: Self = Self(35);
    pub const Submarine: Self = Self(36);
    pub const Destroyer: Self = Self(37);
    pub const Battleship: Self = Self(38);
    pub const AegisCruiser: Self = Self(39);
    pub const NuclearSubmarine: Self = Self(40);
    pub const Fighter: Self = Self(41);
    pub const Bomber: Self = Self(42);
    pub const Helicopter: Self = Self(43);
    pub const JetFighter: Self = Self(44);
    pub const StealthFighter: Self = Self(45);
    pub const StealthBomber: Self = Self(46);
    pub const Leader: Self = Self(47);
    pub const Army: Self = Self(48);
    pub const JaguarWarrior: Self = Self(49);
    pub const Bowman: Self = Self(50);
    pub const Hoplite: Self = Self(51);
    pub const Impi: Self = Self(52);
    pub const Legionary: Self = Self(53);
    pub const Immortals: Self = Self(54);
    pub const WarChariot: Self = Self(55);
    pub const Rider: Self = Self(56);
    pub const MountedWarrior: Self = Self(57);
    pub const Musketeer: Self = Self(58);
    pub const Samurai: Self = Self(59);
    pub const WarElephant: Self = Self(60);
    pub const Cossack: Self = Self(61);
    pub const Panzer: Self = Self(62);
    pub const ManOWar: Self = Self(63);
    pub const F15: Self = Self(64);
    pub const Privateer: Self = Self(65);
    pub const Keshik: Self = Self(66);
    pub const Conquistador: Self = Self(67);
    pub const Berserk: Self = Self(68);
    pub const Sipahi: Self = Self(69);
    pub const GallicSwordsman: Self = Self(70);
    pub const AnsarWarrior: Self = Self(71);
    pub const NumidianMercenary: Self = Self(72);
    pub const Hwacha: Self = Self(73);
    pub const MedievalInfantry: Self = Self(74);
    pub const Guerilla: Self = Self(75);
    pub const EnkiduWarrior: Self = Self(76);
    pub const ThreeManChariot: Self = Self(77);
    pub const Carrack: Self = Self(78);
    pub const SwissMercenary: Self = Self(79);
    pub const Trebuchet: Self = Self(80);
    pub const ChasquiScout: Self = Self(81);
    pub const JavelinThrower: Self = Self(82);
    pub const Dromon: Self = Self(83);
    pub const Cruiser: Self = Self(84);
    pub const Crusader: Self = Self(85);
    pub const AncientCavalry: Self = Self(86);
    pub const Curragh: Self = Self(87);
    pub const Paratrooper: Self = Self(88);
    pub const TOWInfantry: Self = Self(89);
    pub const Flak: Self = Self(90);
    pub const MobileSAM: Self = Self(91);

    pub const fn index(self) -> usize {
        self.0
    }

    pub fn count() -> usize {
        crate::rules::native::units().units.len()
    }

    pub fn all() -> impl DoubleEndedIterator<Item = Self> + ExactSizeIterator {
        (0..Self::count()).map(Self)
    }

    pub fn all_slice() -> &'static [Self] {
        static ALL: std::sync::OnceLock<Vec<UnitKind>> = std::sync::OnceLock::new();
        ALL.get_or_init(|| Self::all().collect())
    }

    /// Matching source identity in `content/units.toml`.
    pub fn conquests_id(self) -> Option<&'static str> {
        crate::rules::native::units()
            .units
            .get(self.0)
            .map(|unit| unit.id.as_str())
    }

    /// Looks up a unit by its Civ III catalog name.
    pub(crate) fn from_catalog_name(name: &str) -> Option<Self> {
        crate::rules::native::units()
            .units
            .iter()
            .position(|unit| unit.name == name)
            .map(Self)
    }

    pub(crate) fn from_conquests_id(id: &str) -> Option<Self> {
        crate::rules::native::units()
            .units
            .iter()
            .position(|unit| unit.id == id)
            .map(Self)
    }

    pub(in crate::sim) fn simple_military() -> Vec<Self> {
        Self::all()
            .filter(|kind| {
                let class = kind.unit_class();
                *kind != Self::Army
                    && !kind.is_civilian()
                    && !kind.is_missile()
                    && kind.fuel_capacity() == 0
                    && kind.transport_capacity() < 8
                    && (class.is_ground()
                        || matches!(
                            class,
                            unit_catalog::UnitClass::Air
                                | unit_catalog::UnitClass::Helicopter
                                | unit_catalog::UnitClass::Trireme
                        )
                        || class == unit_catalog::UnitClass::Sea
                            && kind.stats().attack > 0
                            && !kind.has_flag(unit_catalog::UnitFlag::OnlyNativeAttack))
            })
            .collect()
    }

    pub(in crate::sim) fn hp_loss_percent(self) -> i32 {
        // Civ2Civ3 Helicopter loses 10% away from base; fixed-wing aircraft
        // follow Civ III base-only rules and do not suffer field attrition.
        if self.unit_class() == unit_catalog::UnitClass::Helicopter {
            10
        } else {
            0
        }
    }

    /// The advance that unlocks the unit (PRTO `requiredTech`); `None` for
    /// a unit no advance gates.
    pub fn required_tech(self) -> Option<Tech> {
        self.metadata().tech
    }

    /// Whether every civilization may build the unit in a city: not a
    /// civilization's unique unit or limited to some civilizations, and
    /// not one that only a wonder, a battle or a Leader creates (`NoBuild`).
    pub fn is_common(self) -> bool {
        let rule = self.conquests_rule();
        rule.unique_civilization.is_empty()
            && rule.restricted_to.is_empty()
            && rule.category != "wonder_created"
            && !self.has_flag(unit_catalog::UnitFlag::NoBuild)
    }

    pub(in crate::sim) fn required_resources(self) -> Vec<crate::sim::Resource> {
        self.conquests_rule().resources()
    }

    pub fn name(self) -> &'static str {
        self.conquests_rule().name
    }

    pub fn is_naval(self) -> bool {
        matches!(
            self.unit_class(),
            unit_catalog::UnitClass::Sea | unit_catalog::UnitClass::Trireme
        )
    }

    /// Units it carries at once (PRTO `transportCapacity`); 0 for most.
    pub fn transport_capacity(self) -> usize {
        self.metadata().capacity
    }

    pub(crate) fn can_clean(self) -> bool {
        self.is_worker()
    }

    pub(in crate::sim) fn obsolete_by(self) -> Option<Self> {
        self.conquests_rule()
            .upgrade_target_id()
            .and_then(Self::from_conquests_id)
    }

    pub fn fuel_capacity(self) -> u8 {
        crate::sim::unit_lookups::unit_type_fuel_capacity(self).expect("native unit mission budget")
    }

    /// Whether a unit may start Automate. common/unit.c: ACTIVITY_EXPLORE
    /// excludes fuelled types and helicopter-class units that lose HP away
    /// from a base.
    pub(crate) fn can_automate(self) -> bool {
        self.fuel_capacity() == 0 && self != UnitKind::Helicopter
    }

    pub(in crate::sim) fn operational_range(self) -> i32 {
        self.conquests_rule().operational_range
    }

    pub fn is_fixed_wing_aircraft(self) -> bool {
        self.unit_class() == unit_catalog::UnitClass::Air
    }

    pub(in crate::sim) fn is_stealth_aircraft(self) -> bool {
        matches!(self, Self::StealthFighter | Self::StealthBomber)
    }

    pub(in crate::sim) fn air_defense(self) -> i32 {
        self.conquests_rule().air_defense
    }

    pub(in crate::sim) fn rebase_range(self) -> i32 {
        self.operational_range() * 6
    }

    /// Tiles from its base a fighter on patrol guards.
    pub(in crate::sim) fn patrol_range(self) -> i32 {
        (self.operational_range() / 2).max(1)
    }

    /// Whether it flies Recon missions (PRTO air missions): every aircraft
    /// but the Bombers.
    pub(in crate::sim) fn can_fly_recon(self) -> bool {
        self.is_air_domain()
            && self.operational_range() > 0
            && !matches!(self, Self::Bomber | Self::StealthBomber)
    }

    pub(in crate::sim) fn is_missile(self) -> bool {
        self.unit_class() == unit_catalog::UnitClass::Missile
    }

    pub(crate) fn is_nuclear_weapon(self) -> bool {
        self.has_flag(unit_catalog::UnitFlag::Nuclear)
    }

    pub(crate) fn is_aircraft(self) -> bool {
        self.fuel_capacity() > 0 || self.unit_class() == unit_catalog::UnitClass::Helicopter
    }

    pub(in crate::sim) fn can_attack_aircraft(self) -> bool {
        self.metadata().attacks_air
    }

    /// A unit that can answer aircraft or missiles: it shoots them down
    /// (Fighter, Flak, Mobile SAM, AEGIS) or carries anti-air defense.
    pub(in crate::sim) fn can_counter_air(self) -> bool {
        self.can_attack_aircraft() || self.air_defense() > 0
    }

    /// Conquests BIQ PRTO `unitType` 2 (Air): aircraft and helicopters. The
    /// BIQ records missiles as land-domain units, so this excludes them.
    pub(in crate::sim) fn is_air_domain(self) -> bool {
        self.conquests_rule().unit_type == 2
    }

    /// The Civ III air-type unit: the Air domain plus missiles. This one
    /// predicate drives fuel, targetability (only `AttackAir` units reach
    /// them), the Aerial class flag and anti-air counters.
    pub(in crate::sim) fn is_air_type(self) -> bool {
        self.is_air_domain() || self.is_missile()
    }

    /// Era of the technology that unlocks this unit; starting units are Ancient.
    pub(in crate::sim) fn era(self) -> crate::rules::TechEra {
        self.metadata()
            .tech
            .map_or(crate::rules::TechEra::Ancient, |tech| tech.era())
    }

    pub(in crate::sim) fn bombard_rate(self) -> i32 {
        self.conquests_rule().rate_of_fire
    }

    pub(in crate::sim) fn bombard_range(self) -> i32 {
        self.conquests_rule().bombard_range
    }

    pub(in crate::sim) fn bombard_strength(self) -> i32 {
        self.conquests_rule().bombard_strength
    }

    pub(in crate::sim) fn has_bombard_effects(self) -> bool {
        self.conquests_rule().bombard_effects > 0
    }

    /// Whether the unit's bombard can kill `target` (PRTO lethal land or sea
    /// bombard; any can kill an aircraft); otherwise its shots stop at one
    /// hit point.
    pub fn has_lethal_bombard_against(self, target: Self) -> bool {
        if target.is_air_domain() {
            true
        } else if target.is_naval() {
            self.conquests_rule().has_lethal_sea_bombard()
        } else {
            self.conquests_rule().has_lethal_land_bombard()
        }
    }

    pub(in crate::sim) fn can_occupy_city(self) -> bool {
        self.conquests_rule().can_occupy_city()
    }

    /// Whether it may carry `kind` (the transport rules the Civilopedia
    /// shows: a ship carries land units, a carrier aircraft).
    pub fn can_carry(self, kind: Self) -> bool {
        crate::sim::native_unit_rules::can_carry(self, kind)
    }

    pub(crate) fn has_hostile_action(self) -> bool {
        use unit_catalog::UnitFlag;
        !self.has_flag(UnitFlag::NonMil) || self.has_flag(UnitFlag::Capturer)
    }

    pub fn is_military(self) -> bool {
        self == Self::Army || self.attack_strength() > 0
    }

    /// Strength consumed by the retained combat-action engine. Ordinary attacks
    /// use PRTO attack; its Cruise Missile action consumes PRTO bombard strength.
    pub(crate) fn attack_strength(self) -> i32 {
        crate::sim::unit_lookups::missile_attack_strength(self)
            .unwrap_or_else(|| self.stats().attack)
    }

    /// Whether it calms a city under martial law (`0x5b4519`): anything with
    /// an attack or a defense, so no Worker and no Artillery.
    pub(in crate::sim) fn keeps_order(self) -> bool {
        let stats = self.stats();
        stats.attack > 0 || stats.defense > 0
    }

    /// Whether a mobilized nation's cities work harder to build it
    /// (`0x4c74b0`): anything with an attack but a ship for passengers.
    pub(in crate::sim) fn is_mobilization_unit(self) -> bool {
        let carries_passengers = self.transport_capacity() > 0
            && !matches!(self, Self::Carrier | Self::NuclearSubmarine);
        self.stats().attack > 0 && !carries_passengers
    }

    pub(crate) fn is_civilian(self) -> bool {
        self.has_flag(unit_catalog::UnitFlag::NonMil)
    }

    pub fn can_fortify(self) -> bool {
        self.conquests_rule().can_fortify()
    }
}

#[cfg(test)]
mod constant_tests {
    #[test]
    fn unit_index_constants_name_the_catalog_entry_at_their_index() {
        crate::test_support::assert_index_constants_match_catalog(
            include_str!("units.rs"),
            |index| {
                let unit = &crate::rules::native::units().units[index];
                vec![unit.id.clone(), unit.name.clone()]
            },
            90,
        );
    }
}
