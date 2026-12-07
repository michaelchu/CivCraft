//! Civ III's espionage screen: a civilization, a mission, a city and how
//! carefully to go about it. Missions run as commands.

use super::asset_error::{AssetError, AssetResult};
use super::city_list::{centred, sprite, wrap};
use super::media::MediaResolver;
use super::*;
use crate::sim::EspionageRivalView;

const SIZE: Vec2 = Vec2::new(1024.0, 768.0);
const INK: Color = Color::new(0.08, 0.07, 0.05, 1.0);
const GREYED: Color = Color::new(0.72, 0.7, 0.62, 0.75);
const RIVAL_ROWS: usize = 10;
const CITY_ROWS: usize = 13;
/// In the order Civ III lists them.
const MISSIONS: [EspionageMission; 9] = [
    EspionageMission::EstablishEmbassy,
    EspionageMission::InvestigateCity,
    EspionageMission::StealTechnology,
    EspionageMission::StealWorldMap,
    EspionageMission::PlantSpy,
    EspionageMission::StealMilitaryPlans,
    EspionageMission::InitiatePropaganda,
    EspionageMission::SabotageProduction,
    EspionageMission::ExposeEnemySpy,
];
const RISKS: [EspionageRisk; 3] = [
    EspionageRisk::Immediate,
    EspionageRisk::Carefully,
    EspionageRisk::Safely,
];

/// What has been picked so far.
#[derive(Default)]
pub(super) struct Choices {
    target: Option<usize>,
    pub(super) spy: bool,
    pub(super) mission: Option<EspionageMission>,
    pub(super) city: Option<u32>,
    pub(super) risk: Option<EspionageRisk>,
    pub(super) rivals_from: usize,
    pub(super) cities_from: usize,
    /// What the last mission reported, shown until dismissed.
    pub(super) report: Vec<String>,
}

impl Choices {
    pub(super) fn pick(&mut self, owner: usize) {
        self.target = Some(owner);
        self.city = None;
        self.cities_from = 0;
        self.drop_mission();
    }

    pub(super) fn drop_mission(&mut self) {
        self.mission = None;
        self.risk = None;
    }
}

/// Whether `mission` can be ordered against `rival` from the chosen list.
fn open(rival: &EspionageRivalView, spy_list: bool, mission: EspionageMission) -> bool {
    use EspionageMission::*;
    let diplomatic = matches!(
        mission,
        EstablishEmbassy | InvestigateCity | StealTechnology
    );
    if diplomatic == spy_list || (mission.needs_city() && rival.cities.is_empty()) {
        return false;
    }
    match mission {
        EstablishEmbassy => rival.can_establish_embassy,
        InvestigateCity => rival.embassy && !rival.at_war,
        PlantSpy => rival.can_plant_spy,
        StealTechnology | StealWorldMap | StealMilitaryPlans | SabotageProduction => {
            rival.espionage_ready && (rival.embassy || rival.spy)
        }
        InitiatePropaganda | ExposeEnemySpy => rival.espionage_ready && rival.spy,
    }
}

pub(super) struct EspionageArt {
    screen: Texture2D,
    /// Rows, icons and the dark and grey boxes.
    parts: Texture2D,
    /// The boxes under the pointer and picked.
    lit: Texture2D,
    scroll: Texture2D,
    /// Civ III's own words, from its ESPIONAGE heading on.
    words: Vec<String>,
}

impl EspionageArt {
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let texture = |name: &str| -> AssetResult<Texture2D> {
            let path = media.resolve(name)?;
            let bytes =
                std::fs::read(&path).map_err(|error| AssetError::io("read asset", &path, error))?;
            let image = super::tileset::decode_pcx(&bytes, &[254, 255])
                .map_err(|error| AssetError::decode(&path, error))?;
            let texture = Texture2D::from_image(&image);
            texture.set_filter(FilterMode::Nearest);
            Ok(texture)
        };
        let words = super::script_text::read(media, "labels.txt")?
            .lines()
            .map(str::trim)
            .skip_while(|line| *line != "ESPIONAGE")
            .take(18)
            .map(str::to_owned)
            .collect();
        Ok(Self {
            screen: texture("civ3PTW/Art/Espionage/X_ESPIONAGEbkg.pcx")?,
            parts: texture("civ3PTW/Art/Espionage/X_ESPIONAGE PARTS.PCX")?,
            lit: texture("civ3PTW/Art/Espionage/X_ESPIONAGE PARTS2.PCX")?,
            scroll: texture("Art/scroll.pcx")?,
            words,
        })
    }

    fn word<'a>(&'a self, index: usize, ours: &'a str) -> &'a str {
        self.words.get(index).map_or(ours, String::as_str)
    }

    /// A square box: grey when it cannot be picked.
    fn check(&self, at: Vec2, enabled: bool, picked: bool, hover: bool) {
        let size = vec2(24.0, 23.0);
        let (texture, left, top) = match (enabled, picked, hover) {
            (false, ..) => (&self.parts, 291.0, 283.0),
            (true, true, _) => (&self.lit, 0.0, 25.0),
            (true, false, true) => (&self.lit, 0.0, 0.0),
            (true, false, false) => (&self.parts, 291.0, 247.0),
        };
        sprite(texture, Rect::new(left, top, size.x, size.y), at);
    }

    /// The arrows at both ends of a list too long to show.
    fn arrows(
        &self,
        (x, top, bottom): (f32, f32, f32),
        (from, rows, len): (usize, usize, usize),
        to: fn(usize) -> UiAction,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        if len <= rows {
            return;
        }
        for (y, source_y, row) in [
            (top, 25.0, from.saturating_sub(1)),
            (bottom, 2.0, (from + 1).min(len - rows)),
        ] {
            let button = Rect::new(x, y, 19.0, 19.0);
            let lit = if button.contains(ui_pointer()) {
                23.0
            } else {
                0.0
            };
            sprite(
                &self.scroll,
                Rect::new(2.0 + lit, source_y, 19.0, 19.0),
                button.point(),
            );
            actions.push((button, to(row)));
        }
    }
}

impl Game {
    /// The civilizations met, and the one picked or else the first.
    fn espionage_met(&self) -> (Vec<EspionageRivalView>, Option<EspionageRivalView>) {
        let mut met = self.sim.espionage_rivals_view();
        met.retain(|rival| rival.contacted);
        let target = met
            .iter()
            .find(|rival| Some(rival.owner) == self.espionage.target)
            .or_else(|| met.first())
            .cloned();
        (met, target)
    }

    fn espionage_city(&self, rival: &EspionageRivalView) -> Option<u32> {
        self.espionage
            .city
            .filter(|id| rival.cities.iter().any(|(city, _)| city == id))
            .or_else(|| rival.cities.first().map(|(id, _)| *id))
    }

    /// The mission ready to run, once one and its care have been picked.
    pub(super) fn espionage_order(
        &self,
    ) -> Option<(usize, EspionageMission, Option<u32>, EspionageRisk)> {
        let rival = self.espionage_met().1?;
        let mission = self.espionage.mission?;
        let risk = self.espionage.risk?;
        let city = mission
            .needs_city()
            .then(|| self.espionage_city(&rival))
            .flatten();
        open(&rival, self.espionage.spy, mission).then_some((rival.owner, mission, city, risk))
    }

    pub(super) fn draw_espionage(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.espionage;
        let mouse = ui_pointer();
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        draw_rectangle(screen.x, screen.y, screen.w, screen.h, BLACK);
        let origin = ((vec2(screen.w, screen.h) - SIZE) * 0.5).floor();
        let at = |x: f32, y: f32| origin + vec2(x, y);
        let write = |text: &str, x: f32, y: f32, size: f32, color: Color| {
            draw_text(text, origin.x + x, origin.y + y, size, color);
        };
        let mut actions = vec![(screen, UiAction::BlockMapClick)];
        sprite(&art.screen, Rect::new(0.0, 0.0, SIZE.x, SIZE.y), origin);
        centred(art.word(0, "ESPIONAGE"), at(512.0, 38.0), 26, INK);
        let (met, target) = self.espionage_met();
        let picked = &self.espionage;

        let from = picked.rivals_from.min(met.len().saturating_sub(RIVAL_ROWS));
        for (row, rival) in met.iter().skip(from).take(RIVAL_ROWS).enumerate() {
            let y = 92.0 + 58.0 * row as f32;
            let hit = Rect::new(origin.x + 50.0, origin.y + y, 321.0, 48.0);
            let chosen = target.as_ref().is_some_and(|t| t.owner == rival.owner);
            let source_y = if chosen {
                56.0
            } else if hit.contains(mouse) {
                336.0
            } else {
                0.0
            };
            sprite(
                &art.parts,
                Rect::new(2.0, source_y, 321.0, 48.0),
                hit.point(),
            );
            let face = Rect::new(hit.x + 6.0, hit.y + 5.0, 38.0, 38.0);
            assets
                .foreign
                .small_head(rival.civilization_id.as_deref(), rival.era, face);
            write(&rival.name, 108.0, y + 30.0, 18.0, INK);
            for (held, x, source_y) in [(rival.embassy, 308.0, 121.0), (rival.spy, 340.0, 158.0)] {
                if held {
                    sprite(
                        &art.parts,
                        Rect::new(1.0, source_y, 24.0, 23.0),
                        at(x, y + 14.0),
                    );
                }
            }
            actions.push((hit, UiAction::EspionageOpponent(rival.owner)));
        }
        art.arrows(
            (origin.x + 16.0, origin.y + 96.0, origin.y + 664.0),
            (from, RIVAL_ROWS, met.len()),
            UiAction::EspionageRivalsFrom,
            &mut actions,
        );

        write(art.word(1, "Select Mission Type"), 395.0, 98.0, 20.0, WHITE);
        for (spy, x, label) in [(false, 402.0, "Diplomatic"), (true, 527.0, "Spy")] {
            let hit = Rect::new(origin.x + x, origin.y + 108.0, 110.0, 23.0);
            art.check(hit.point(), true, picked.spy == spy, hit.contains(mouse));
            write(label, x + 30.0, 125.0, 16.0, WHITE);
            actions.push((hit, UiAction::EspionageType(spy)));
        }
        write(art.word(2, "Select Mission"), 395.0, 151.0, 20.0, WHITE);
        for (row, mission) in MISSIONS.into_iter().enumerate() {
            let y = 162.0 + 32.0 * row as f32;
            let enabled = target
                .as_ref()
                .is_some_and(|rival| open(rival, picked.spy, mission));
            let hit = Rect::new(origin.x + 402.0, origin.y + y, 270.0, 23.0);
            let chosen = picked.mission == Some(mission);
            art.check(hit.point(), enabled, chosen, hit.contains(mouse));
            let color = if enabled { WHITE } else { GREYED };
            // Civ III words two of them differently on this screen.
            let name = match mission {
                EspionageMission::EstablishEmbassy => "Build an Embassy",
                EspionageMission::StealMilitaryPlans => "Steal Plans",
                _ => mission.name(),
            };
            write(name, 431.0, y + 17.0, 16.0, color);
            if enabled {
                actions.push((hit, UiAction::EspionageMission(mission)));
            }
        }

        // Stolen military plans take the place of the city list.
        let plans = target.as_ref().filter(|rival| {
            picked.mission == Some(EspionageMission::StealMilitaryPlans)
                && !rival.military_units.is_empty()
        });
        let heading = match plans {
            Some(_) => "Military Plans",
            None => art.word(3, "Select City"),
        };
        write(heading, 711.0, 98.0, 20.0, WHITE);
        let city = target.as_ref().and_then(|rival| self.espionage_city(rival));
        let rows: Vec<(Option<u32>, String)> = match (plans, &target) {
            (Some(rival), _) => rival
                .military_units
                .iter()
                .map(|(name, x, y)| (None, format!("{name} ({x},{y})")))
                .collect(),
            (None, Some(rival)) => rival
                .cities
                .iter()
                .map(|(id, name)| (Some(*id), name.clone()))
                .collect(),
            (None, None) => Vec::new(),
        };
        let from = picked.cities_from.min(rows.len().saturating_sub(CITY_ROWS));
        for (row, (id, name)) in rows.iter().skip(from).take(CITY_ROWS).enumerate() {
            let y = 106.0 + 24.0 * row as f32;
            let hit = Rect::new(origin.x + 718.0, origin.y + y, 256.0, 24.0);
            let source_y = if id.is_some() && *id == city {
                230.0
            } else {
                195.0
            };
            sprite(
                &art.parts,
                Rect::new(1.0, source_y, 256.0, 24.0),
                hit.point(),
            );
            write(name, 727.0, y + 17.0, 15.0, INK);
            if let Some(id) = id {
                actions.push((hit, UiAction::EspionageCity(*id)));
            }
        }
        art.arrows(
            (origin.x + 977.0, origin.y + 108.0, origin.y + 398.0),
            (from, CITY_ROWS, rows.len()),
            UiAction::EspionageCitiesFrom,
            &mut actions,
        );

        let holdings = self.sim.espionage_assets_view();
        let title = format!("{} - {}", holdings.nation, art.word(5, "Assets"));
        write(&title, 395.0, 513.0, 20.0, WHITE);
        write("Treasury", 403.0, 537.0, 16.0, WHITE);
        let treasury = format!("{} Gold", holdings.treasury);
        write(&treasury, 410.0, 567.0, 17.0, INK);
        let yes = |held: bool| match held {
            true => art.word(17, "Yes"),
            false => art.word(16, "No"),
        };
        let experience = match target.as_ref().and_then(|rival| rival.spy_veteran) {
            Some(true) => "Veteran",
            Some(false) => "Regular",
            None => "-",
        };
        for (row, (index, ours, value)) in [
            (6, "Diplomatic Advance:", yes(holdings.diplomatic_advance)),
            (7, "Espionage Advance:", yes(holdings.espionage_advance)),
            (8, "Intelligence Center:", yes(holdings.intelligence_agency)),
            (9, "Spy Experience:", experience),
        ]
        .into_iter()
        .enumerate()
        {
            let line = format!("{} {value}", art.word(index, ours));
            write(&line, 403.0, 598.0 + 25.0 * row as f32, 16.0, WHITE);
        }

        write(art.word(4, "Operational Costs"), 711.0, 513.0, 20.0, WHITE);
        let mission = target
            .as_ref()
            .zip(picked.mission)
            .filter(|(rival, mission)| open(rival, picked.spy, *mission));
        for (row, risk) in RISKS.into_iter().enumerate() {
            let y = 527.0 + 32.0 * row as f32;
            let hit = Rect::new(origin.x + 718.0, origin.y + y - 4.0, 275.0, 31.0);
            let mut label = art.word(12 + row, risk.name()).to_owned();
            if let Some((rival, mission)) = mission {
                let city = mission.needs_city().then_some(city).flatten();
                let cost = self.sim.espionage_quote(rival.owner, mission, city, risk);
                label = format!("{label} ({cost} Gold)");
                actions.push((hit, UiAction::EspionageRisk(risk)));
            }
            art.check(
                at(729.0, y),
                mission.is_some(),
                picked.risk == Some(risk),
                hit.contains(mouse),
            );
            let color = if mission.is_some() {
                INK
            } else {
                Color::new(0.27, 0.25, 0.2, 1.0)
            };
            write(&label, 757.0, y + 17.0, 15.0, color);
        }
        let ready = self.espionage_order().is_some();
        for (x, label, enabled, action) in [
            (
                728.0,
                art.word(15, "Execute"),
                ready,
                UiAction::ExecuteEspionage,
            ),
            (
                858.0,
                "Cancel",
                picked.mission.is_some(),
                UiAction::CancelEspionage,
            ),
        ] {
            let hit = Rect::new(origin.x + x, origin.y + 640.0, 110.0, 23.0);
            art.check(hit.point(), enabled, false, hit.contains(mouse));
            let color = if enabled { WHITE } else { GREYED };
            write(label, x + 29.0, 657.0, 16.0, color);
            if enabled {
                actions.push((hit, action));
            }
        }
        if !picked.report.is_empty() {
            return draw_report(assets, &picked.report);
        }
        // O runs what is ready and X leaves.
        let accept = match ready {
            true => UiAction::ExecuteEspionage,
            false => UiAction::ToggleEspionage,
        };
        assets.menu.ok_cancel(
            Rect::new(origin.x, origin.y, 1022.0, 763.0),
            accept,
            Some(UiAction::ToggleEspionage),
            &mut actions,
        );
        actions
    }
}

/// The mission's result over the screen; only its O answers.
fn draw_report(assets: &Assets, report: &[String]) -> Vec<(Rect, UiAction)> {
    let lines: Vec<_> = report
        .iter()
        .flat_map(|text| wrap(text, 17, 470.0))
        .collect();
    let size = vec2(520.0, 90.0 + 21.0 * lines.len() as f32);
    let screen = vec2(screen_width(), screen_height());
    let corner = ((screen - size) * 0.5).floor();
    let panel = Rect::new(corner.x, corner.y, size.x, size.y);
    assets.menu.frame(panel);
    for (row, line) in lines.iter().enumerate() {
        let y = panel.y + 36.0 + 21.0 * row as f32;
        draw_text(line, panel.x + 24.0, y, 17.0, INK);
    }
    let behind = Rect::new(0.0, 0.0, screen.x, screen.y);
    let mut actions = vec![(behind, UiAction::BlockMapClick)];
    assets
        .menu
        .ok_cancel(panel, UiAction::ToggleEspionage, None, &mut actions);
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mission_belongs_to_one_list_and_needs_what_the_rules_need() {
        let mut rival = EspionageRivalView {
            owner: 1,
            name: String::new(),
            contacted: true,
            at_war: false,
            embassy: true,
            spy: false,
            espionage_ready: true,
            can_establish_embassy: false,
            can_plant_spy: true,
            cities: vec![(1, String::new())],
            military_units: Vec::new(),
            civilization_id: None,
            era: 0,
            spy_veteran: None,
        };
        let offered = |rival: &EspionageRivalView, spy| {
            MISSIONS
                .into_iter()
                .filter(|&mission| open(rival, spy, mission))
                .collect::<Vec<_>>()
        };
        use EspionageMission::*;
        assert_eq!(offered(&rival, false), [InvestigateCity, StealTechnology]);
        assert_eq!(
            offered(&rival, true),
            [
                StealWorldMap,
                PlantSpy,
                StealMilitaryPlans,
                SabotageProduction
            ]
        );
        rival.cities.clear();
        assert_eq!(offered(&rival, false), [StealTechnology]);
    }

    #[test]
    fn every_mission_runs_from_the_screen_and_reports_back() {
        use EspionageMission::*;
        for mission in MISSIONS {
            let spy_list = !matches!(
                mission,
                EstablishEmbassy | InvestigateCity | StealTechnology
            );
            let embassy = mission != EstablishEmbassy;
            let spy = matches!(mission, InitiatePropaganda | ExposeEnemySpy);
            let sim = crate::sim::Simulation::espionage_ready_game(embassy, spy);
            let mut game = Game::from_simulation(sim);
            game.perform_action(UiAction::DismissIntro);
            game.perform_action(UiAction::ToggleEspionage);
            game.perform_action(UiAction::EspionageOpponent(1));
            game.perform_action(UiAction::EspionageType(spy_list));
            game.perform_action(UiAction::EspionageMission(mission));
            assert!(game.espionage_order().is_none(), "no care picked yet");
            game.perform_action(UiAction::EspionageRisk(EspionageRisk::Safely));
            let (owner, _, city, risk) = game
                .espionage_order()
                .unwrap_or_else(|| panic!("{}", mission.name()));
            let price = game.sim.espionage_quote(owner, mission, city, risk);
            let gold = game.sim.espionage_assets_view().treasury;
            game.perform_action(UiAction::ExecuteEspionage);
            let paid = gold - game.sim.espionage_assets_view().treasury;
            assert_eq!(paid, price, "{}", mission.name());
            assert!(!game.espionage.report.is_empty(), "{}", mission.name());
            game.perform_action(UiAction::ToggleEspionage);
            assert_eq!(game.overlay, Overlay::None);
        }
    }
}
