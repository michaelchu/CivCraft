//! Optional registered catalog, definitions and construction helpers.

use super::{Check, Checks, Scenario, ScenarioRun};

mod ai_paradrops;
mod air_warfare;
mod border_offensive;
mod campaign_readiness;
mod city_governor;
mod combat_matrix;
mod competing_partners;
mod culture_border_cases;
mod culture_border_growth;
mod culture_borders;
mod culture_empire_victory;
mod culture_history;
mod culture_wide_tall;
mod culture_wonders;
mod diplomacy_parity;
mod diplomatic_needs;
mod expansion_balance;
mod government_situation;
mod great_leader;
mod harbor_trade;
mod lifecycle_history;
mod lost_cities;
mod modern_combined_arms;
mod naval;
mod nuclear_warfare;
mod peaceful_first_contact;
mod proactive_trade;
mod relationship_memory;
mod religion;
mod religion_campaigns;
mod religion_diplomacy;
mod religion_effectiveness;
mod religion_strategy;
mod research_history;
mod scripted_seat;
mod settlement_ferry;
mod shared_strategy;
mod sonata_air;
mod sonata_buildup;
mod sonata_campaign;
mod sonata_defense;
mod sonata_diplomacy;
mod sonata_economy;
mod sonata_home_guard;
mod sonata_naval;
mod sonata_siege;
mod sonata_sites;
mod sonata_strike;
mod space_victory;
mod state_presets;
mod trait_campaign;
mod unit_recovery;
mod upkeep_shock;
mod vassalage;
mod vassalage_ai;
mod war_preparation;
mod wartime_funding;

impl Checks {
    pub fn push(&mut self, (name, passed, detail): (&'static str, bool, String)) {
        self.0.push(Check {
            name,
            passed,
            detail,
        });
    }

    pub fn extend<I>(&mut self, checks: I)
    where
        I: IntoIterator<Item = (&'static str, bool, String)>,
    {
        for check in checks {
            self.push(check);
        }
    }
}

pub(super) const SCENARIOS: &[Scenario] = &[
    scripted_seat::SCENARIO,
    sonata_economy::SETTLE,
    sonata_sites::SITE_CHOICE,
    sonata_sites::SETTLER_WAR,
    sonata_economy::EXPLORE,
    sonata_economy::DISORDER,
    sonata_economy::RECOVER,
    sonata_economy::GOVERNMENT,
    sonata_economy::LEAVE_DESPOTISM,
    sonata_economy::ANARCHY_TAXMEN,
    sonata_economy::THIN_GAIN,
    sonata_economy::FOOD_FLOOR,
    sonata_defense::DEFEND,
    sonata_defense::HEAL,
    sonata_defense::HOLD,
    sonata_defense::OUTCLASSED,
    sonata_home_guard::HOME_GUARD,
    sonata_campaign::CAMPAIGN,
    sonata_campaign::WITHDRAW,
    sonata_campaign::EXPIRY,
    sonata_siege::SIEGE,
    sonata_siege::CONTROL,
    sonata_buildup::BUILDUP,
    sonata_buildup::BUILDUP_SIEGE,
    sonata_strike::STRIKE_FORCE,
    sonata_diplomacy::PEACE,
    sonata_diplomacy::GRUDGE,
    sonata_diplomacy::DEAL,
    sonata_diplomacy::PROVOKED,
    sonata_diplomacy::TRADE,
    sonata_air::STRIKE,
    sonata_air::COVER,
    sonata_air::RECON,
    sonata_naval::INVASION,
    sonata_naval::ESCORT,
    sonata_naval::ABORT,
    sonata_diplomacy::SUE_FOR_PEACE,
    religion_effectiveness::CULTURE,
    religion_effectiveness::SATURATED,
    religion_diplomacy::SHARED,
    religion_diplomacy::DIFFERENT,
    religion_diplomacy::TOLERANT,
    religion_diplomacy::WAR,
    religion_campaigns::RACE,
    religion_campaigns::CLAIMED,
    religion_campaigns::RECOVERY,
    religion_campaigns::SPREAD,
    religion_strategy::GOALS,
    religion_strategy::COALITION,
    religion::UNLOCKS,
    religion::SPREAD,
    religion::COMPETITION,
    religion::AI,
    vassalage::CAPITULATION,
    vassalage::VOLUNTARY,
    vassalage_ai::CAPITULATION,
    vassalage_ai::VOLUNTARY,
    vassalage_ai::WAR_PEACE,
    vassalage_ai::INDEPENDENCE,
    unit_recovery::SCENARIO,
    settlement_ferry::SCENARIO,
    state_presets::SCENARIO,
    campaign_readiness::SCENARIO,
    border_offensive::SCENARIO,
    border_offensive::REINFORCED,
    war_preparation::DISTANT_OFFENSIVE,
    war_preparation::OVERSEAS_OFFENSIVE,
    war_preparation::PROVOKED_REVENGE,
    city_governor::GOVERNED,
    city_governor::CONTROL,
    city_governor::FOOD_SHOCK,
    city_governor::FOOD_SHOCK_CONTROL,
    city_governor::UNREST_SHOCK,
    city_governor::UNREST_SHOCK_CONTROL,
    diplomatic_needs::AID,
    diplomatic_needs::MAPS,
    diplomatic_needs::RECOVERY,
    harbor_trade::SCENARIO,
    naval::ai_assault::SCENARIO,
    naval::ai_assault::SECOND_WAVE,
    naval::ship_combat::SCENARIO,
    expansion_balance::SCENARIO,
    lifecycle_history::SCENARIO,
    lost_cities::SCENARIO,
    modern_combined_arms::SCENARIO,
    air_warfare::WARFARE,
    air_warfare::COUNTER_DEFENSE,
    air_warfare::COUNTER_DEFENSE_CONTROL,
    nuclear_warfare::SCENARIO,
    great_leader::SCENARIO,
    great_leader::ARMY,
    great_leader::ARMY_COMBAT,
    research_history::SCENARIO,
    combat_matrix::SCENARIO,
    ai_paradrops::SCENARIO,
    diplomacy_parity::SCENARIO,
    government_situation::WAR,
    government_situation::PEACE,
    government_situation::CYCLE,
    government_situation::DISORDER,
    government_situation::LOCKED,
    peaceful_first_contact::SCENARIO,
    proactive_trade::SCENARIO,
    shared_strategy::SCENARIO,
    trait_campaign::SCENARIO,
    space_victory::SCENARIO,
    space_victory::INDUSTRIAL_LOSS,
    competing_partners::SCENARIO,
    upkeep_shock::SCENARIO,
    wartime_funding::SCENARIO,
    relationship_memory::SCENARIO,
    culture_history::SCENARIO,
    culture_borders::SCENARIO,
    culture_border_growth::SCENARIO,
    culture_border_cases::CONTESTS,
    culture_border_cases::LAND_CLAIMS,
    culture_border_cases::CITY_LOSS,
    culture_wonders::SCENARIO,
    culture_empire_victory::SCENARIO,
    culture_wide_tall::SCENARIO,
];
