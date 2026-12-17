use super::scenario::WorldProvenance;
use crate::{
    mapgen::MapSize,
    sim::{
        CityId, UnitId,
        trace::{Entity, ProfileSelection},
    },
    world_setup::{self, WorldSetup},
};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub struct Config {
    pub seed: u64,
    pub turns: u32,
    pub world: WorldSetup,
    pub checkpoint_every: usize,
    pub report: String,
    pub analyzers: Vec<String>,
    pub growth_stall_turns: u32,
    pub settlement_every: i32,
    pub report_detail: String,
    pub trace_domains: BTreeSet<String>,
    pub trace_entities: BTreeSet<Entity>,
    pub buffer_events: usize,
    pub max_events: usize,
    pub max_event_bytes: usize,
    pub providers: BTreeSet<String>,
    pub stop_on_finding: String,
    pub scenario: Option<String>,
    pub load_campaign: Option<PathBuf>,
    pub save_campaign: Option<PathBuf>,
    pub profile_turns: bool,
    pub profile_selection: ProfileSelection,
    /// `--seat-agent`: the agent name asked for each seat.
    pub seat_agents: BTreeMap<usize, String>,
    /// Optional policy files for seats assigned by flag, scenario or save.
    pub agent_profiles: BTreeMap<usize, String>,
    /// `--no-imagine`: agents may not play imagined games.
    pub no_imagine: bool,
}
fn list(text: &str) -> Vec<String> {
    if text == "none" {
        vec![]
    } else {
        text.split(',').map(str::to_owned).collect()
    }
}
/// Each flag's value. A flag in `repeatable` may be given any number of times;
/// its values come back in order, apart from the others. A flag in `switches`
/// takes no value and comes back with an empty one.
type Options<'a> = (BTreeMap<&'a str, &'a str>, Vec<(&'a str, &'a str)>);

pub(super) fn parse_options<'a>(
    args: &'a [String],
    accepts: impl Fn(&str) -> bool,
    repeatable: &[&str],
    switches: &[&str],
) -> Result<Options<'a>, String> {
    let mut values = BTreeMap::new();
    let mut repeated = vec![];
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        if !accepts(flag) {
            return Err(format!("unknown option {flag}; use --help"));
        }
        let value = if switches.contains(&flag.as_str()) {
            ""
        } else {
            iter.next()
                .filter(|v| !v.starts_with("--"))
                .ok_or_else(|| format!("{flag} requires a value"))?
        };
        if repeatable.contains(&flag.as_str()) {
            repeated.push((flag.as_str(), value));
        } else if values.insert(flag.as_str(), value).is_some() {
            return Err(format!("duplicate option {flag}"));
        }
    }
    Ok((values, repeated))
}

const SEAT_AGENT: &str = "--seat-agent";
const AGENT_PROFILE: &str = "--agent-profile";
const NO_IMAGINE: &str = "--no-imagine";

fn seat_options(
    given: &[(&str, &str)],
    flag: &str,
    item: &str,
) -> Result<BTreeMap<usize, String>, String> {
    let mut seats = BTreeMap::new();
    for &(_, text) in given.iter().filter(|(key, _)| *key == flag) {
        let (seat, name) = text
            .split_once('=')
            .filter(|(_, name)| !name.is_empty())
            .and_then(|(seat, name)| Some((seat.parse::<usize>().ok()?, name)))
            .ok_or_else(|| format!("{flag} takes SEAT={item}, got {text}"))?;
        if seats.insert(seat, name.to_owned()).is_some() {
            return Err(format!("{flag} names seat {seat} twice"));
        }
    }
    Ok(seats)
}

const FLAGS: &[&str] = &[
    SEAT_AGENT,
    AGENT_PROFILE,
    NO_IMAGINE,
    "--seed",
    "--turns",
    "--checkpoint-every",
    "--report",
    "--analytics",
    "--growth-stall-turns",
    "--settlement-check-every",
    "--trace-domains",
    "--report-detail",
    "--trace-entities",
    "--trace-buffer-events",
    "--trace-max-events",
    "--trace-max-bytes",
    "--snapshot-providers",
    "--stop-on-finding",
    "--scenario",
    "--load-campaign",
    "--save-campaign",
    "--profile-turns",
    "--profile-prefixes",
    "--profile-start-turn",
    "--profile-end-turn",
];

impl Config {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let (values, repeated) = parse_options(
            args,
            |flag| FLAGS.contains(&flag) || world_setup::FLAGS.contains(&flag),
            &[SEAT_AGENT, AGENT_PROFILE],
            &[NO_IMAGINE],
        )?;
        let value = |key, default| *values.get(key).unwrap_or(&default);
        let positive = |key, default| -> Result<usize, String> {
            value(key, default)
                .parse::<usize>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| format!("{key} must be a positive integer"))
        };
        let mut providers = BTreeSet::new();
        // Minimap PNG export requires the `minimap-png` (`image`) feature.
        let default_providers = if cfg!(feature = "minimap-png") {
            "cities,civilizations,units,lifecycle,research,governments,diplomacy,minimap"
        } else {
            "cities,civilizations,units,lifecycle,research,governments,diplomacy"
        };
        for name in list(value("--snapshot-providers", default_providers)) {
            if !crate::analytics::providers::IDS.contains(&name.as_str()) {
                return Err(format!("unknown snapshot provider {name}"));
            }
            providers.insert(name);
        }
        let mut entities = BTreeSet::new();
        let entity_text = value("--trace-entities", "all");
        if entity_text != "all" {
            for text in list(entity_text) {
                let (kind, id) = text
                    .split_once(':')
                    .ok_or("trace entities use city:N, unit:N, or civilization:N")?;
                let id = id
                    .parse::<u32>()
                    .map_err(|_| "entity ID must be a nonnegative integer")?;
                entities.insert(match kind {
                    "city" => Entity::City(CityId::new(id)),
                    "unit" => Entity::Unit(UnitId::new(id)),
                    "civilization" => Entity::Civilization(id as usize),
                    _ => return Err(format!("unknown entity kind {kind}")),
                });
            }
            if entities.is_empty() {
                return Err("--trace-entities must be all or a nonempty entity list".into());
            }
        }
        let stop = value("--stop-on-finding", "none");
        if !["none", "any", "invariant"].contains(&stop) {
            return Err("--stop-on-finding accepts none, any, invariant".into());
        }
        let profile_turns = match value("--profile-turns", "false") {
            "true" | "timing" => true,
            "false" => false,
            _ => return Err("--profile-turns accepts true, false, or timing".into()),
        };
        let profile_turn = |key| -> Result<Option<i32>, String> {
            values
                .get(key)
                .map(|value| {
                    value
                        .parse::<i32>()
                        .ok()
                        .filter(|turn| *turn >= 0)
                        .ok_or_else(|| format!("{key} must be a nonnegative campaign turn"))
                })
                .transpose()
        };
        let profile_selection = ProfileSelection {
            timing_only: value("--profile-turns", "false") == "timing",
            start_turn: profile_turn("--profile-start-turn")?,
            end_turn: profile_turn("--profile-end-turn")?,
            prefixes: values
                .get("--profile-prefixes")
                .map_or_else(Vec::new, |text| {
                    text.split(',').map(str::to_owned).collect()
                }),
        };
        if profile_selection
            .start_turn
            .zip(profile_selection.end_turn)
            .is_some_and(|(start, end)| start > end)
        {
            return Err("--profile-start-turn must not exceed --profile-end-turn".into());
        }
        if profile_selection.prefixes.iter().any(|p| {
            p.split('.').any(|part| {
                part.is_empty() || !part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            })
        }) {
            return Err("--profile-prefixes requires comma-separated dotted names (for example worker,city_manager)".into());
        }
        if values.keys().any(|key| {
            matches!(
                *key,
                "--profile-prefixes" | "--profile-start-turn" | "--profile-end-turn"
            )
        }) && (!profile_turns || profile_selection.timing_only)
        {
            return Err("detailed profile filters require --profile-turns true".into());
        }
        let scenario = values.get("--scenario").map(|value| (*value).to_owned());
        // Without --turns, a scenario written for a specific window runs that long.
        let turns = match scenario
            .as_deref()
            .and_then(crate::scenarios::find)
            .and_then(|scenario| scenario.default_turns)
        {
            Some(turns) if !values.contains_key("--turns") => turns,
            _ => {
                u32::try_from(positive("--turns", "30")?).map_err(|_| "turn count is too large")?
            }
        };
        let growth_stall_turns = u32::try_from(positive("--growth-stall-turns", "2")?)
            .map_err(|_| "growth threshold is too large")?;
        let settlement_every = i32::try_from(positive("--settlement-check-every", "10")?)
            .map_err(|_| "settlement interval is too large")?;
        let load_campaign = values
            .get("--load-campaign")
            .map(|value| PathBuf::from(*value));
        let save_campaign = values
            .get("--save-campaign")
            .map(|value| PathBuf::from(*value));
        if scenario.is_some() && load_campaign.is_some() {
            return Err("--scenario and --load-campaign are mutually exclusive".into());
        }
        let world = WorldSetup::parse(MapSize::Tiny, |flag| {
            Ok(values.get(flag).map(|&value| value.to_owned()))
        })?;
        if load_campaign.is_some() && world.specified {
            return Err("--map-size and other world setup options (--map-generator, --ocean-coverage, --climate, --world-age, --landform, --temperature) cannot be combined with --load-campaign; the saved world is used as-is".into());
        }
        let report_detail = value("--report-detail", "lean");
        if !["lean", "verbose"].contains(&report_detail) {
            return Err("--report-detail accepts lean or verbose".into());
        }
        Ok(Self {
            seed: value("--seed", "42")
                .parse()
                .map_err(|_| "--seed must be a nonnegative integer")?,
            turns,
            world,
            checkpoint_every: positive("--checkpoint-every", "10")?,
            report: value("--report", "headless-simulation.json").into(),
            analyzers: list(value(
                "--analytics",
                "growth,settlement,production,government,diplomacy,military",
            )),
            growth_stall_turns,
            settlement_every,
            trace_domains: list(value("--trace-domains", "all")).into_iter().collect(),
            trace_entities: entities,
            report_detail: report_detail.into(),
            buffer_events: positive("--trace-buffer-events", "10000")?,
            max_events: positive("--trace-max-events", "50000")?,
            max_event_bytes: positive("--trace-max-bytes", "16777216")?,
            providers,
            stop_on_finding: stop.into(),
            scenario,
            load_campaign,
            save_campaign,
            profile_turns,
            profile_selection,
            seat_agents: seat_options(&repeated, SEAT_AGENT, "NAME")?,
            agent_profiles: seat_options(&repeated, AGENT_PROFILE, "PATH")?,
            no_imagine: values.contains_key(NO_IMAGINE),
        })
    }
    pub fn retains(&self, event: &crate::sim::trace::Event) -> bool {
        (self.trace_domains.contains("all") || self.trace_domains.contains(&event.source))
            && (self.trace_entities.is_empty()
                || event
                    .entities
                    .iter()
                    .any(|e| self.trace_entities.contains(e)))
    }
    pub fn metadata(&self, world: &WorldProvenance) -> serde_json::Value {
        let mut configuration = json!({"seed":world.seed,"map_size":world.size.to_string(),"requested_turns":self.turns,
            "scenario":self.scenario,"load_campaign":self.load_campaign,"save_campaign":self.save_campaign,
            "map_generator":world.generator,
            "world_settings":world.settings,
            "checkpoint_every":self.checkpoint_every,"trace_domains":self.trace_domains,"trace_entities":self.trace_entities,
            "report_detail":self.report_detail,"trace_buffer_events":self.buffer_events,"trace_max_events":self.max_events,"trace_max_bytes":self.max_event_bytes,
            "snapshot_providers":self.providers,"stop_on_finding":self.stop_on_finding,
            "profile_turns":self.profile_turns,
            "profile_mode":if !self.profile_turns { "off" } else if self.profile_selection.timing_only { "timing" } else { "full" },
            "profile_start_turn":self.profile_selection.start_turn,"profile_end_turn":self.profile_selection.end_turn,
            "profile_prefixes":self.profile_selection.prefixes});
        // Listed only when off, so reports without the flag do not change.
        if self.no_imagine {
            configuration["imagining"] = false.into();
        }
        if !self.agent_profiles.is_empty() {
            configuration["agent_profile_files"] = json!(self.agent_profiles);
        }
        configuration
    }
}
pub(super) fn help(agents: super::AgentRegistry) -> String {
    let names = agents
        .entries()
        .iter()
        .map(|entry| entry.name)
        .collect::<Vec<_>>();
    let providers = crate::analytics::providers::IDS.join(",");
    let minimap = if cfg!(feature = "minimap-png") {
        "Selecting minimap exports one final PNG.\n"
    } else {
        ""
    };
    let registered = if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(", ")
    };
    format!("Headless AI simulator – headless_sim [OPTIONS]
--help Show this help
--seed 42 --turns 30 --report headless-simulation.json
--engine freeciv [--freeciv-server PATH] (uses seed, turns, map size, and report options)
--analytics growth,settlement,production,government,diplomacy,military (or none, add seats for per-seat play checks)
--list-analyzers
--growth-stall-turns 2 --settlement-check-every 10
--report-detail lean|verbose (default lean; analyzers always receive full observations)
--trace-domains all|none|DOMAIN[,DOMAIN...] (e.g. cities,production,settlement,lifecycle)
--trace-entities all|city:1,unit:7,civilization:0
--trace-buffer-events 10000 --trace-max-events 50000 --trace-max-bytes 16777216
--snapshot-providers {providers} (comma-separated selection or none, analyzer requirements are added)
{minimap}--stop-on-finding none|any|invariant --checkpoint-every 10
--profile-turns false|timing|true (off, total/phase timings only, full profiling)
--profile-prefixes worker,city_manager (full profiling; exact names and dotted descendants)
--profile-start-turn N --profile-end-turn N (inclusive campaign turns; limits details only)
--scenario NAME | --load-campaign PATH
--save-campaign PATH
--list-scenarios
--seat-agent SEAT=NAME (repeatable): registered agents are {registered}
--agent-profile SEAT=PATH (repeatable): set an agent seat's policy from a file
--no-imagine: agents may not play imagined games
(a scenario with an intended length runs that many turns unless --turns is given)
--map-size tiny|small|standard|large|huge|WIDTHxHEIGHT (default tiny)
--map-generator genesis (default)|civ3
--ocean-coverage 60|70|80 --climate arid|normal|wet --world-age 3|4|5
--landform archipelago|continents|pangaea --temperature cool|temperate|warm")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }
    #[test]
    fn help_lists_every_option() {
        let help = help(super::super::AgentRegistry::EMPTY);
        let shown: BTreeSet<_> = help
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .filter(|word| word.starts_with("--"))
            .collect();
        let expected: BTreeSet<_> = FLAGS
            .iter()
            .chain(world_setup::FLAGS)
            .chain(super::super::freeciv::FLAGS)
            .copied()
            .chain(["--help", "--list-analyzers", "--list-scenarios"])
            .collect();
        assert_eq!(shown, expected);
    }

    #[test]
    fn rejects_ambiguous_or_invalid_configuration() {
        for values in [
            vec!["--turns", "0"],
            vec!["--trace-entities", "unit:bad"],
            vec!["--turns", "1", "--turns", "2"],
            vec!["--missing", "x"],
            vec!["--snapshot-providers", "wrong"],
            vec!["--stop-on-finding", "oops"],
            vec!["--profile-turns", "sometimes"],
            vec!["--report-detail", "sometimes"],
            vec!["--seat-agent", "scripted"],
            vec!["--seat-agent", "one=scripted"],
            vec!["--agent-profile", "1="],
            vec!["--agent-profile", "sonata.toml"],
            vec!["--agent-profile", "1=a", "--agent-profile", "1=b"],
            vec![
                "--scenario",
                "generated-ai",
                "--load-campaign",
                "campaign.save",
            ],
        ] {
            assert!(Config::parse(&args(&values)).is_err(), "{values:?}");
        }
    }
    #[test]
    fn a_scenario_runs_its_intended_length_unless_turns_are_given() {
        let turns = |values: &[&str]| Config::parse(&args(values)).unwrap().turns;
        assert_eq!(turns(&[]), 30);
        assert_eq!(turns(&["--scenario", "generated-ai"]), 30);
        assert_eq!(turns(&["--scenario", "harbor-trade-route"]), 1);
        assert_eq!(turns(&["--scenario", "culture-wide-vs-tall"]), 40);
        assert_eq!(
            turns(&["--scenario", "harbor-trade-route", "--turns", "5"]),
            5
        );
        assert!(
            Config::parse(&args(&["--scenario", "harbor-trade-route", "--turns", "0"])).is_err()
        );
    }
    #[test]
    fn filters_match_any_participant_and_do_not_select_other_domains() {
        let config = Config::parse(&args(&[
            "--trace-domains",
            "combat",
            "--trace-entities",
            "unit:7",
        ]))
        .unwrap();
        let mut event = crate::sim::trace::Event {
            sequence: 1,
            turn: 1,
            phase: crate::sim::trace::Phase::Initial,
            source: "combat".into(),
            kind: "combat.resolved".into(),
            schema_version: 1,
            entities: vec![Entity::Unit(UnitId::new(1)), Entity::Unit(UnitId::new(7))],
            cause: None,
            payload: json!({}),
        };
        assert!(config.retains(&event));
        event.entities = vec![Entity::Unit(UnitId::new(1))];
        assert!(!config.retains(&event));
        event.entities = vec![Entity::Unit(UnitId::new(7))];
        event.source = "cities".into();
        assert!(!config.retains(&event));
    }
}
