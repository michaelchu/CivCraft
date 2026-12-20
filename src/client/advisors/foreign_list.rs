//! The Foreign Advisor: the known leaders in a ring, joined by the chosen
//! leader's treaties.

use super::asset_error::AssetResult;
use super::media::MediaResolver;
use super::script_text::RACES;
use super::script_text::{self, HAPPY};
use super::{
    Assets, Color, DrawTextureParams, Game, HUMAN, Overlay, Rect, Texture2D, UiAction, Vec2, WHITE,
    YELLOW, clear_background, draw_circle, draw_line, draw_rectangle, draw_text, draw_texture,
    draw_texture_ex, measure_cached, mouse_position, vec2,
};
use crate::client::reports::notices::advisor_says;
use crate::client::ui::{
    INK, advisor_head, centred, exit_box, screen_origin, speech_bubble, sprite, wrap,
};
use crate::sim::{Attitude, Command, ForeignLeader, ForeignView, Pact, TreatyKind, TreatyLink};

/// The two a link joins.
fn pair(link: &TreatyLink) -> (usize, usize) {
    (link.a, link.b)
}
use std::collections::HashMap;

/// What the Foreign Advisor currently shows.
pub(in crate::client) struct ForeignScreen {
    /// Picked leaders, the latest last; none picked means our own.
    pub(in crate::client) picked: Vec<usize>,
    /// Rivals seated by swapping; empty to follow the page.
    pub(in crate::client) seats: Vec<usize>,
    pub(in crate::client) page: usize,
    /// A switch for each `TreatyKind` of line.
    pub(in crate::client) filters: [bool; 6],
    pub(in crate::client) tab: ForeignTab,
    /// The Trades tab's switch for lines between trading leaders.
    pub(in crate::client) deal_lines: bool,
}

impl Default for ForeignScreen {
    fn default() -> Self {
        Self {
            picked: Vec::new(),
            seats: Vec::new(),
            page: 0,
            filters: [true; 6],
            tab: ForeignTab::Treaties,
            deal_lines: true,
        }
    }
}

/// The tabs of the box, in the order of the art's cells.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ForeignTab {
    Treaties,
    Trades,
    Details,
}

pub(in crate::client) struct ForeignArt {
    screen: Texture2D,
    tabs: Texture2D,
    /// The gold disc behind the chosen leader.
    highlight: Texture2D,
    advisor: Texture2D,
    speech: Texture2D,
    exit: Texture2D,
    /// The round switches.
    orbs: Texture2D,
    /// Civ III's own words for this screen.
    labels: Vec<String>,
    /// The words on the button for the next page of leaders.
    more: Vec<String>,
    /// Round portraits by civilization id.
    heads: HashMap<&'static str, Texture2D>,
}

impl ForeignArt {
    pub(in crate::client) fn load(
        media: &MediaResolver,
        chrome: &super::assets::UiChrome,
    ) -> AssetResult<Self> {
        let texture =
            |path: &std::path::Path| crate::client::ui::pcx_texture(path, &crate::client::ui::KEYS);
        let art = |name: &str| texture(&media.resolve(&format!("Art/{name}.pcx"))?);
        let sections = super::script_text::pedia_sections(media)?;
        let mut heads = HashMap::new();
        for (id, race) in RACES {
            let key = format!("#RACE_{race}").to_ascii_uppercase();
            // The second line under a race is its round portraits. A missing
            // file leaves a plain disc.
            if let Some(path) = sections.get(&key).and_then(|lines| lines.get(1))
                && let Some(found) = media.lookup(&path.replace('\\', "/"))?
            {
                heads.insert(id, texture(&found.path)?);
            }
        }
        Ok(Self {
            screen: art("Advisors/foreign")?,
            tabs: art("Advisors/foreignTAB")?,
            highlight: art("Advisors/leader_highlight")?,
            advisor: art("SmallHeads/popupFOREIGN")?,
            speech: chrome.speech.clone(),
            exit: chrome.exit.clone(),
            orbs: art("buttonsFINAL")?,
            labels: script_text::labels(
                &script_text::read(media, "labels.txt")?,
                "FOREIGN_ADVISOR",
            ),
            more: script_text::labels(
                &script_text::read(media, "labels.txt")?,
                "FOREIGN_ADVISOR_BUTTONS",
            ),
            heads,
        })
    }
}

impl ForeignArt {
    /// A heading as Civ III names it, or `ours` if its file lacks it.
    fn label<'a>(&'a self, index: usize, ours: &'a str) -> &'a str {
        self.labels.get(index).map_or(ours, String::as_str)
    }

    /// A leader's content face, shrunk into `at`; false without their art.
    pub(in crate::client) fn small_head(
        &self,
        civilization: Option<&str>,
        era: usize,
        at: Rect,
    ) -> bool {
        let Some(head) = civilization.and_then(|id| self.heads.get(id)) else {
            return false;
        };
        draw_texture_ex(
            head,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                source: Some(Rect::new(
                    1.0 + era as f32 * 115.0,
                    116.0,
                    PORTRAIT,
                    PORTRAIT,
                )),
                dest_size: Some(at.size()),
                ..Default::default()
            },
        );
        true
    }

    fn switch(&self, on: bool, centre: Vec2) {
        let column = if on { 2.0 } else { 0.0 };
        sprite(
            &self.orbs,
            Rect::new(1.0 + column * 21.0, 1.0, 20.0, 20.0),
            centre - vec2(10.0, 10.0),
        );
    }

    /// The advisor in the top right with something to say. `mood` is 0 when
    /// content and 1 when not.
    pub(in crate::client) fn draw_advice(
        &self,
        advice: &str,
        mood: usize,
        era: usize,
        origin: Vec2,
    ) {
        advisor_head(&self.advisor, era, mood, origin + vec2(860.0, 0.0));
        // Shorter than the art, to stay clear of the diplomacy columns.
        let at = origin + vec2(808.0, 103.0);
        speech_bubble(&self.speech, at, 104.0, &[advice], 16.0);
    }
}

const PARCHMENT: Color = Color::new(0.96, 0.9, 0.74, 1.0);
const EDGE: [(f32, f32); 8] = [
    (-2.0, 0.0),
    (2.0, 0.0),
    (0.0, -2.0),
    (0.0, 2.0),
    (-1.5, -1.5),
    (1.5, -1.5),
    (-1.5, 1.5),
    (1.5, 1.5),
];
/// Each of the box's tabs.
const TAB_WIDTH: f32 = 74.0;
/// The oval the portraits sit on.
const RING_CENTRE: Vec2 = Vec2::new(420.0, 393.0);
const RING_RADIUS: Vec2 = Vec2::new(250.0, 243.0);
/// The most portraits the ring holds.
const RING_SIZE: usize = 8;
/// Lines of deals the Details box holds.
const DEAL_ROWS: usize = 12;
/// Rivals shown at once.
const SEATS: usize = RING_SIZE - 1;
const PORTRAIT: f32 = 114.0;
const BOX: Vec2 = Vec2::new(737.0, 300.0);
/// The treaty filters, in the order of `TreatyKind::ALL`: where `labels.txt`
/// names each, our word for it and the colour of its line.
const KINDS: [(usize, &str, Color); 6] = [
    (22, "War", Color::new(0.85, 0.2, 0.15, 1.0)),
    (23, "Peace", Color::new(0.2, 0.25, 0.75, 1.0)),
    (24, "Mutual Protection", Color::new(0.5, 0.15, 0.6, 1.0)),
    (25, "Right of Passage", Color::new(0.2, 0.55, 0.2, 1.0)),
    (12, "Military Alliance", Color::new(0.85, 0.45, 0.2, 1.0)),
    (13, "Trade embargo", Color::new(0.45, 0.3, 0.1, 1.0)),
];
/// Pixels between the lines of one pair's treaties.
const LINE_GAP: f32 = 6.0;

/// The centre of portrait `place` of `count`, spaced evenly and clockwise
/// from the top, where the human sits.
fn ring_centre(place: usize, count: usize) -> Vec2 {
    let angle = std::f32::consts::TAU * place as f32 / count as f32;
    RING_CENTRE + RING_RADIUS * vec2(angle.sin(), -angle.cos())
}

/// How far each of a pair's `count` lines sits from the straight one.
fn line_offset(from: Vec2, to: Vec2, index: usize, count: usize) -> Vec2 {
    let along = (to - from).normalize_or_zero();
    vec2(-along.y, along.x) * (index as f32 - (count as f32 - 1.0) * 0.5) * LINE_GAP
}

fn dashed_line(from: Vec2, to: Vec2, color: Color) {
    let length = from.distance(to);
    let along = (to - from).normalize_or_zero();
    for step in (0..(length / 10.0).ceil() as usize).map(|step| step as f32 * 10.0) {
        let start = from + along * step;
        let end = from + along * (step + 6.0).min(length);
        draw_line(start.x, start.y, end.x, end.y, 3.0, color);
    }
}

const DEAL_LINE: Color = Color::new(0.1, 0.45, 0.2, 1.0);
/// Where `labels.txt` keeps each of this screen's words.
const TREATIES: usize = 14;
const TRADES: usize = 15;
const DETAILS: usize = 16;
const ACTIVE: usize = 18;
const PICK_OPPONENT: usize = 40;
const NO_DEALS: usize = 41;

impl Game {
    pub(in crate::client) fn draw_foreign_list(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = &assets.foreign;
        let view = self.sim.foreign_view(HUMAN);
        let origin = screen_origin();
        let mouse = Vec2::from(mouse_position());
        let at = |x: f32, y: f32| origin + vec2(x, y);
        let mut actions = Vec::new();

        clear_background(Color::from_rgba(23, 19, 13, 255));
        draw_texture(&art.screen, origin.x, origin.y, WHITE);
        centred("FOREIGN ADVISOR", at(470.0, 43.0), 30, INK);

        let rivals = view.leaders.len() - 1;
        let pages = rivals.div_ceil(SEATS).max(1);
        let page = self.screens.foreign.page.min(pages - 1);
        let rival_owners: Vec<usize> = view.leaders[1..].iter().map(|l| l.owner).collect();
        let index_of = |owner: usize| view.leaders.iter().position(|l| l.owner == owner);
        let seated: Vec<usize> = std::iter::once(0)
            .chain(
                seating(&rival_owners, page, &self.screens.foreign.seats)
                    .into_iter()
                    .filter_map(index_of),
            )
            .collect();
        let mut picked: Vec<usize> = self
            .screens
            .foreign
            .picked
            .iter()
            .filter_map(|&owner| index_of(owner))
            .filter(|index| seated.contains(index))
            .collect();
        if picked.is_empty() {
            picked.push(0);
        }
        // The latest pick is the one reported on.
        let chosen = *picked.last().unwrap();
        let seat = |index: usize| {
            let place = seated.iter().position(|&other| other == index)?;
            Some(origin + ring_centre(place, seated.len()))
        };

        if self.screens.foreign.tab == ForeignTab::Treaties {
            let shown: Vec<_> = view
                .links
                .iter()
                .filter(|link| self.screens.foreign.filters[link.kind as usize])
                .filter(|link| picked.contains(&link.a) || picked.contains(&link.b))
                .collect();
            for (number, link) in shown.iter().enumerate() {
                let (Some(from), Some(to)) = (seat(link.a), seat(link.b)) else {
                    continue;
                };
                let same = |other: &&_| pair(other) == pair(link);
                let offset = line_offset(
                    from,
                    to,
                    shown[..number].iter().filter(|l| same(l)).count(),
                    shown.iter().filter(|l| same(l)).count(),
                );
                let color = KINDS[link.kind as usize].2;
                let (from, to) = (from + offset, to + offset);
                match link.against.and_then(seat) {
                    // As Civ III forks it: dashed from the two who agreed,
                    // solid on to the one it is against.
                    Some(target) => {
                        let joint = (from + to + target) / 3.0;
                        dashed_line(from, joint, color);
                        dashed_line(to, joint, color);
                        draw_line(joint.x, joint.y, target.x, target.y, 3.0, color);
                    }
                    None => draw_line(from.x, from.y, to.x, to.y, 3.0, color),
                }
            }
        } else if self.screens.foreign.deal_lines {
            for &(a, b) in &view.trades {
                if (picked.contains(&a) || picked.contains(&b))
                    && let (Some(from), Some(to)) = (seat(a), seat(b))
                {
                    draw_line(from.x, from.y, to.x, to.y, 3.0, DEAL_LINE);
                }
            }
        }
        // Names go over every line, edged so a line cannot strike them out.
        for &index in &seated {
            let leader = &view.leaders[index];
            let Some(centre) = seat(index) else { continue };
            let hit = Rect::new(
                centre.x - PORTRAIT * 0.5,
                centre.y - PORTRAIT * 0.5,
                PORTRAIT,
                PORTRAIT,
            );
            if picked.contains(&index) || hit.contains(mouse) {
                sprite(
                    &art.highlight,
                    Rect::new(1.0, 1.0, 126.0, 126.0),
                    vec2(hit.x - 6.0, hit.y - 6.0),
                );
            }
            let attitude = (leader.owner != HUMAN)
                .then(|| {
                    self.sim
                        .diplomacy_meeting_view(leader.owner, None)
                        .map(|m| m.attitude)
                })
                .flatten();
            draw_portrait(art, leader, attitude, hit);
            if leader.informed {
                let dot = vec2(hit.x + 4.0, hit.y + 4.0);
                draw_circle(dot.x, dot.y, 5.0, INK);
                draw_circle(dot.x, dot.y, 3.5, YELLOW);
            }
            let name = match attitude {
                Some(attitude) => format!(
                    "{} of {} ({})",
                    leader.leader,
                    leader.nation,
                    super::view_text::attitude(attitude)
                ),
                None => format!("{} of {}", leader.leader, leader.nation),
            };
            // The names sit under each portrait, but above the bottom one.
            let top = if centre.y - origin.y > 600.0 {
                hit.y - 24.0
            } else {
                hit.bottom() + 17.0
            };
            for (row, line) in wrap(&name, 15, 118.0).iter().enumerate() {
                let at = vec2(centre.x, top + row as f32 * 15.0);
                for (x, y) in EDGE {
                    centred(line, at + vec2(x, y), 15, PARCHMENT);
                }
                centred(line, at, 15, INK);
            }
            actions.push((hit, UiAction::ForeignClick(leader.owner)));
        }

        self.draw_foreign_advice(assets, art, &view, chosen, origin);
        self.draw_foreign_tabs(art, origin, &mut actions);
        match self.screens.foreign.tab {
            ForeignTab::Treaties => self.draw_treaty_filters(art, &view, origin, &mut actions),
            ForeignTab::Trades => self.draw_trade_filters(art, origin, &mut actions),
            ForeignTab::Details => {
                let opponent = (chosen != 0).then(|| &view.leaders[chosen]);
                draw_foreign_deals(art, opponent, origin);
            }
        }

        if pages > 1 {
            let button = Rect::new(origin.x + 770.0, origin.y + 560.0, 170.0, 28.0);
            let fill = if button.contains(mouse) {
                Color::from_rgba(240, 226, 170, 255)
            } else {
                Color::from_rgba(222, 232, 160, 255)
            };
            draw_rectangle(button.x, button.y, button.w, button.h, fill);
            centred(
                art.more.first().map_or("More leaders", String::as_str),
                button.center() + vec2(0.0, 5.0),
                15,
                INK,
            );
            actions.push((button, UiAction::ForeignPage((page + 1) % pages)));
        }

        exit_box(&art.exit, origin, UiAction::ToggleForeignList, &mut actions);
        actions
    }

    /// A first click shows the screen from that leader's side; a second on the
    /// same rival asks them for talks. Our own portrait returns to our view.
    pub(in crate::client) fn click_foreign_leader(&mut self, owner: usize) {
        if owner == HUMAN {
            self.screens.foreign.picked.clear();
            return;
        }
        if self.screens.foreign.picked != [owner] {
            self.screens.foreign.picked = vec![owner];
            return;
        }
        let view = self.sim.foreign_view(HUMAN);
        let willing = view
            .leaders
            .iter()
            .any(|leader| leader.owner == owner && leader.can_negotiate)
            || self
                .sim
                .diplomacy_overview_view()
                .iter()
                .any(|rival| rival.owner == owner && rival.treaty_offer.is_some());
        if willing {
            self.perform_action(UiAction::OpenDiplomacyWith(owner));
        } else if self.sim.apply(Command::RequestTalks(owner)) {
            // Civ III: the leader will not see our envoy.
            self.screens.overlay = Overlay::None;
            self.open_advisor_prompt();
        }
    }

    pub(in crate::client) fn pick_foreign_leader(&mut self, owner: usize) {
        match self
            .screens
            .foreign
            .picked
            .iter()
            .position(|&other| other == owner)
        {
            Some(at) => {
                self.screens.foreign.picked.remove(at);
            }
            None => self.screens.foreign.picked.push(owner),
        }
    }

    pub(in crate::client) fn swap_foreign_seat(&mut self, owner: usize) {
        let view = self.sim.foreign_view(HUMAN);
        let rivals: Vec<usize> = view.leaders[1..].iter().map(|l| l.owner).collect();
        let mut seats = seating(
            &rivals,
            self.screens.foreign.page,
            &self.screens.foreign.seats,
        );
        swap_seat(&mut seats, &rivals, owner);
        self.screens.foreign.seats = seats;
    }

    fn draw_foreign_advice(
        &self,
        assets: &Assets,
        art: &ForeignArt,
        view: &ForeignView,
        chosen: usize,
        origin: Vec2,
    ) {
        let enemy = view.leaders.iter().find(|leader| leader.pact == Pact::War);
        let (mood, advice) = match enemy {
            Some(enemy) => (1, format!("We are at war with {}.", enemy.nation)),
            None if view.leaders.len() == 1 => (0, "We have not met anyone else yet.".to_owned()),
            None => (0, "We are not at war with anyone.".to_owned()),
        };
        let script = assets.standings();
        // At peace with everyone met: Civ III's rank advice.
        let advice = if enemy.is_none() && view.leaders.len() > 1 {
            let tag = "FOREIGNADVICERANK";
            advisor_says(script.popup(tag), tag, &advice, &[], "", HAPPY).0
        } else {
            advice
        };
        // Report on the chosen rival, or else on any an embassy covers.
        let report = std::iter::once(&view.leaders[chosen])
            .chain(&view.leaders)
            .find_map(|leader| {
                let unit = leader.best_unit?;
                // `FA_BEST_UNIT`, in Civ III's words.
                let tag = "FA_BEST_UNIT";
                let (words, _) = advisor_says(
                    script.popup(tag),
                    tag,
                    "The best unit the $CIVNOUN0 have, that we know of, is the $UNIT1.",
                    &[
                        ("$CIVNOUN0", leader.nation.clone()),
                        ("$UNIT1", unit.to_owned()),
                    ],
                    "",
                    HAPPY,
                );
                Some(words)
            });
        let advice = match report {
            Some(report) if enemy.is_none() || view.leaders[chosen].best_unit.is_some() => report,
            _ => advice,
        };
        art.draw_advice(&advice, mood, view.era, origin);
    }

    /// The box and its three tabs.
    fn draw_foreign_tabs(
        &self,
        art: &ForeignArt,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let corner = origin + BOX;
        let cell = self.screens.foreign.tab as usize as f32;
        sprite(
            &art.tabs,
            Rect::new(1.0 + cell * 224.0, 1.0, 223.0, 236.0),
            corner,
        );
        for (index, ours, which) in [
            (TREATIES, "Treaties", ForeignTab::Treaties),
            (TRADES, "Trades", ForeignTab::Trades),
            (DETAILS, "Details", ForeignTab::Details),
        ] {
            let color = if which == self.screens.foreign.tab {
                KINDS[1].2
            } else {
                INK
            };
            let left = which as usize as f32 * TAB_WIDTH;
            let tab = Rect::new(corner.x + left, corner.y, TAB_WIDTH, 20.0);
            centred(
                art.label(index, ours),
                vec2(tab.center().x - 2.0, corner.y + 16.0),
                15,
                color,
            );
            actions.push((tab, UiAction::ForeignTab(which)));
        }
    }

    /// The Trades box: the switch for the lines.
    fn draw_trade_filters(
        &self,
        art: &ForeignArt,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let corner = origin + BOX;
        let y = corner.y + 44.0;
        art.switch(self.screens.foreign.deal_lines, vec2(corner.x + 18.0, y));
        draw_line(corner.x + 36.0, y, corner.x + 76.0, y, 2.0, DEAL_LINE);
        centred(
            art.label(ACTIVE, "Active"),
            vec2(corner.x + 120.0, y + 5.0),
            15,
            DEAL_LINE,
        );
        draw_line(corner.x + 164.0, y, corner.x + 208.0, y, 2.0, DEAL_LINE);
        let row = Rect::new(corner.x + 8.0, y - 14.0, 206.0, 28.0);
        actions.push((row, UiAction::ToggleForeignDeals));
    }

    /// The Treaties box: a switch for each kind of line.
    fn draw_treaty_filters(
        &self,
        art: &ForeignArt,
        view: &ForeignView,
        origin: Vec2,
        actions: &mut Vec<(Rect, UiAction)>,
    ) {
        let corner = origin + BOX;
        for (index, (label, ours, color)) in KINDS.into_iter().enumerate() {
            // War and peace always have a row; the rest once one exists.
            let kind = TreatyKind::ALL[index];
            if index > 1 && !view.links.iter().any(|link| link.kind == kind) {
                continue;
            }
            let name = art.label(label, ours);
            let y = corner.y + 46.0 + index as f32 * 28.0;
            art.switch(
                self.screens.foreign.filters[index],
                vec2(corner.x + 18.0, y),
            );
            // The lines stop short of the longer names.
            let half = measure_cached(name, 15).width * 0.5 + 6.0;
            let (left, right) = (corner.x + 36.0, corner.x + 208.0);
            let middle = corner.x + 122.0;
            draw_line(left, y, (middle - half).max(left), y, 2.0, color);
            centred(name, vec2(middle, y + 5.0), 15, color);
            draw_line((middle + half).min(right), y, right, y, 2.0, color);
            let row = Rect::new(corner.x + 8.0, y - 14.0, 206.0, 28.0);
            actions.push((row, UiAction::ToggleForeignFilter(index)));
        }
        for (label, x, on) in [("Select All", 10.0, true), ("All Off", 158.0, false)] {
            let button = Rect::new(corner.x + x, corner.y + 200.0, 72.0, 22.0);
            draw_text(label, button.x, button.y + 16.0, 14.0, INK);
            actions.push((button, UiAction::SetForeignFilters(on)));
        }
    }
}

/// The Details box: our running deals with `opponent`.
fn draw_foreign_deals(art: &ForeignArt, opponent: Option<&ForeignLeader>, origin: Vec2) {
    let corner = origin + BOX;
    let mut text = Vec::new();
    match opponent {
        None => text.push(
            art.label(PICK_OPPONENT, "Choose a leader to see your deals.")
                .to_owned(),
        ),
        Some(leader) if leader.deals.is_empty() => text.push(
            art.label(NO_DEALS, "No running deals with them.")
                .to_owned(),
        ),
        Some(leader) => {
            for deal in &leader.deals {
                for (side, items) in [("We give", &deal.ours), ("We get", &deal.theirs)] {
                    if !items.is_empty() {
                        text.push(format!("{side}: {}", super::view_text::items(items)));
                    }
                }
                text.push(match deal.turns_left {
                    0 => "May be cancelled".to_owned(),
                    1 => "1 turn left".to_owned(),
                    turns => format!("{turns} turns left"),
                });
                text.push(String::new());
            }
        }
    }
    let rows: Vec<String> = text
        .iter()
        .flat_map(|line| {
            if line.is_empty() {
                vec![String::new()]
            } else {
                wrap(line, 15, 200.0)
            }
        })
        .collect();
    let shown = if rows.len() > DEAL_ROWS {
        DEAL_ROWS - 1
    } else {
        rows.len()
    };
    let cut = (shown < rows.len()).then(|| "More in talks...".to_owned());
    for (line, words) in rows[..shown].iter().chain(&cut).enumerate() {
        let y = corner.y + 48.0 + line as f32 * 15.0;
        draw_text(words, corner.x + 12.0, y, 15.0, INK);
    }
}

/// The rivals to seat: those swapped in, else the page's share.
fn seating(rivals: &[usize], page: usize, swapped: &[usize]) -> Vec<usize> {
    if !swapped.is_empty() && swapped.iter().all(|owner| rivals.contains(owner)) {
        return swapped.to_vec();
    }
    rivals
        .iter()
        .copied()
        .skip(page * SEATS)
        .take(SEATS)
        .collect()
}

/// Replaces `owner` with the next rival after them who has no seat.
fn swap_seat(seats: &mut [usize], rivals: &[usize], owner: usize) {
    let (Some(slot), Some(from)) = (
        seats.iter().position(|&seated| seated == owner),
        rivals.iter().position(|&rival| rival == owner),
    ) else {
        return;
    };
    let next = (1..rivals.len())
        .map(|step| rivals[(from + step) % rivals.len()])
        .find(|rival| !seats.contains(rival));
    if let Some(next) = next {
        seats[slot] = next;
    }
}

fn draw_portrait(art: &ForeignArt, leader: &ForeignLeader, attitude: Option<Attitude>, at: Rect) {
    let head = leader
        .civilization_id
        .as_deref()
        .and_then(|id| art.heads.get(id));
    // Rows are happy, neutral and angry.
    let mood = match attitude {
        Some(Attitude::Gracious | Attitude::Polite) => 0.0,
        Some(Attitude::Cautious) => 1.0,
        Some(Attitude::Annoyed | Attitude::Furious) => 2.0,
        None => match leader.pact {
            _ if leader.allied => 0.0,
            Pact::War => 2.0,
            Pact::Peace => 1.0,
        },
    };
    match head {
        Some(head) => sprite(
            head,
            Rect::new(
                1.0 + leader.era as f32 * 115.0,
                1.0 + mood * 115.0,
                PORTRAIT,
                PORTRAIT,
            ),
            at.point(),
        ),
        None => {
            let centre = at.center();
            draw_circle(
                centre.x,
                centre.y,
                PORTRAIT * 0.5,
                Color::from_rgba(150, 130, 100, 255),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaders_are_spaced_evenly_round_the_ring() {
        for count in 1..=RING_SIZE {
            let centres: Vec<Vec2> = (0..count).map(|place| ring_centre(place, count)).collect();
            assert_eq!(centres[0], vec2(420.0, 150.0), "the human is at the top");
            let middle = centres.iter().copied().sum::<Vec2>() / count as f32;
            if count > 1 {
                assert!(middle.distance(RING_CENTRE) < 0.01, "{count}: {middle}");
            }
        }
        let opposite = ring_centre(1, 2);
        assert!(opposite.distance(vec2(420.0, 636.0)) < 0.01);
    }

    #[test]
    fn a_swapped_seat_takes_the_next_leader_not_already_seated() {
        let rivals: Vec<usize> = (1..=9).collect();
        let mut seats = seating(&rivals, 0, &[]);
        assert_eq!(seats, [1, 2, 3, 4, 5, 6, 7]);
        swap_seat(&mut seats, &rivals, 2);
        assert_eq!(seats, [1, 8, 3, 4, 5, 6, 7]);
        swap_seat(&mut seats, &rivals, 8);
        assert_eq!(seats, [1, 9, 3, 4, 5, 6, 7]);
        swap_seat(&mut seats, &rivals, 9);
        assert_eq!(seats, [1, 2, 3, 4, 5, 6, 7], "round to the first again");
        assert_eq!(seating(&rivals, 1, &[]), [8, 9]);
        assert_eq!(seating(&rivals, 0, &[1, 8]), [1, 8]);
        assert_eq!(seating(&[1], 0, &[1, 8]), [1], "a lost leader unseats all");
    }
}
