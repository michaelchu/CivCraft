//! Civ III's diplomacy screen: talking with a leader, the negotiating table and
//! the standing agreements.

mod items;
mod speech;
pub(in crate::client) use speech::windows_1252;

use super::asset_error::{AssetError, AssetResult};
use super::leader_art::LeaderArt;
use super::leader_clips::LeaderFace;
use super::media::MediaResolver;
use super::view_text;
use super::{
    Assets, Color, DrawTextureParams, Game, HUMAN, MusicCue, Overlay, Rect, TalksCue, Texture2D,
    UiAction, Vec2, WHITE, draw_rectangle, draw_texture, draw_texture_ex, get_frame_time, get_time,
    measure_cached, text_in, ui_pointer, vec2,
};
use crate::client::reports::notices::advisor_says;
use crate::client::resources::script_text::{HAPPY, SAD};
use crate::client::ui::{DARK_INK, centred, screen_origin, sprite, wrap};
use crate::sim::{
    Attitude, BorderDemand, DealVerdict, DiplomacyMeetingView, Pact, TradeBarrier, TreatyOffer,
};
use items::{Group, clamp_amount, groups};
use speech::{Speaker, Speeches};

use items::Pick;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum DiplomacyPage {
    #[default]
    Talk,
    Table,
    Active,
}

/// What the leader has just answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Said {
    Accepted {
        war: bool,
    },
    Gift,
    Short,
    NeutralReject,
    StrongReject,
    Never,
    // None means the speaker was wronged. Otherwise a third nation reported it.
    BrokenDeal(Option<usize>),
    PassageViolation(Option<usize>),
    MilitaryRetract(Option<usize>),
    Price {
        war: bool,
        inquiry: Box<TreatyOffer>,
    },
    NoPrice {
        war: bool,
    },
    Thanks,
    Declined,
    /// They gave in to our threat, or called its bluff.
    Yielded,
    Defied,
    /// They promise to take their units off our land, or do it.
    WillRetreat,
    Returned,
    /// They take our word that our units will leave, or see them go.
    Trusts,
    Overlooks,
    /// Our own words, where Civ III has none.
    Words(String),
}

impl Said {
    /// Civ III's tag for the answer, and our line if it has none.
    fn line(&self) -> (&'static str, &str) {
        match self {
            Self::Accepted { war: true } => ("AIACCEPTWAR", "We agree. Let there be peace."),
            Self::Accepted { war: false } => ("AIACCEPTPEACE", "We have a deal."),
            Self::Gift => ("AIRECEIVEGIFT", "We thank you for the gift."),
            Self::Short => ("AIWEAKREJECT", "That is not quite enough."),
            Self::NeutralReject => ("AINEUTRALREJECT", "You will have to offer more."),
            Self::StrongReject => ("AISTRONGREJECT", "That offer is far too low."),
            Self::Never => ("AITOTALREJECT", "We cannot accept that."),
            Self::BrokenDeal(None) => ("AIREJECTBROKENDEAL", "You did not keep our agreement."),
            Self::BrokenDeal(Some(_)) => {
                ("AIREJECTINFORMEDOFBROKENDEAL", "We heard you broke a deal.")
            }
            Self::PassageViolation(None) => (
                "AIREJECTPASSAGEVIOLATION",
                "You violated our right of passage agreement.",
            ),
            Self::PassageViolation(Some(_)) => (
                "AIREJECTINFORMEDOFPASSAGEVIOLATION",
                "We heard you abused a right of passage.",
            ),
            Self::MilitaryRetract(None) => {
                ("AIREJECTMILITARYRETRACT", "You abandoned us in a war.")
            }
            Self::MilitaryRetract(Some(_)) => (
                "AIREJECTINFORMEDOFMILITARYRETRACT",
                "We heard you abandoned an ally.",
            ),
            Self::Price { war: true, .. } => ("AICOUNTERWAR", "That is what it would take."),
            Self::Price { war: false, .. } => ("AICOUNTERPEACE", "That is what it would take."),
            Self::NoPrice { war: true } => ("AINOCOUNTERWAR", "Nothing would persuade us."),
            Self::NoPrice { war: false } => {
                ("AINOCOUNTERPEACE", "Nothing you have would persuade us.")
            }
            Self::Thanks => ("AITHANKS", "It is agreed."),
            Self::Declined => ("AIREJECTRESPONSE", "As you wish."),
            Self::Yielded => (
                "AIGIVETRIBUTE",
                "Very well. We will give you what you ask, for now.",
            ),
            Self::Defied => ("AIREJECTTHREAT", "Your threats do not frighten us."),
            Self::WillRetreat => ("AIWILLRETREAT", "They will leave shortly."),
            Self::Returned => ("AIWILLRETURNHOME", "We will bring them home at once."),
            Self::Trusts => ("AIDONTTEST", "We trust that you will do as promised."),
            Self::Overlooks => ("AIOVERLOOK", "We shall overlook this, for now."),
            Self::Words(words) => ("", words),
        }
    }
}

/// An amount of gold being chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Amount {
    /// 0 is ours, 1 theirs.
    pub(in crate::client) side: usize,
    pub(in crate::client) per_turn: bool,
    pub(in crate::client) amount: i32,
    pub(in crate::client) max: i32,
}

#[derive(Default)]
pub(in crate::client) struct DiplomacyState {
    pub(in crate::client) target: Option<usize>,
    pub(in crate::client) page: DiplomacyPage,
    pub(in crate::client) draft: Option<(usize, TreatyOffer)>,
    /// The face of the leader we are talking to, by owner.
    face: LeaderFace<usize>,
    /// The leader we already told to withdraw in this talk.
    pub(in crate::client) warned: Option<usize>,
    /// The leader's answer to the last thing we said.
    pub(in crate::client) feedback: Option<(usize, Said)>,
    /// The open group in each column, ours first.
    pub(in crate::client) open: [Option<usize>; 2],
    /// First row shown in our column, theirs, our table side and theirs.
    pub(in crate::client) scroll: [usize; 4],
    pub(in crate::client) amount: Option<Amount>,
    /// The advisor's view of the draft.
    pub(in crate::client) verdict: Option<DealVerdict>,
    /// Whose remarks the advisor is on, and which one.
    pub(in crate::client) remark: Option<(usize, usize)>,
}

impl DiplomacyState {
    pub(in crate::client) fn opened(target: Option<usize>, page: DiplomacyPage) -> Self {
        Self {
            target,
            page,
            ..Self::default()
        }
    }

    pub(in crate::client) fn say(&mut self, owner: usize, said: Said) {
        self.feedback = Some((owner, said));
    }
}

pub(in crate::client) struct DiplomacyArt {
    talk: Texture2D,
    counter: Texture2D,
    consider: Texture2D,
    icons: Texture2D,
    up: Texture2D,
    down: Texture2D,
    leaders: LeaderArt,
    speeches: Speeches,
}

impl DiplomacyArt {
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let art = |name: &str| crate::client::ui::art(media, &format!("Diplomacy/{name}"));
        let text = match media.lookup("Conquests/Text/diplomacy.txt")? {
            Some(found) => found.path,
            None => media.resolve("Text/diplomacy.txt")?,
        };
        let speeches = Speeches::parse(
            &std::fs::read(&text).map_err(|error| AssetError::io("read asset", &text, error))?,
        );
        Ok(Self {
            speeches,
            talk: art("talk_offer")?,
            counter: art("counter")?,
            consider: art("consider")?,
            icons: art("diplo_icons")?,
            up: art("uparrow")?,
            down: art("downarrow")?,
            leaders: LeaderArt::load(media)?,
        })
    }
}

const FADED: Color = Color::new(0.55, 0.5, 0.42, 1.0);
const BLUE: Color = Color::new(0.08, 0.1, 0.75, 1.0);
const TEAL: Color = Color::new(0.02, 0.35, 0.35, 1.0);
const RED: Color = Color::new(0.75, 0.06, 0.04, 1.0);
const TEXT: u16 = 15;
const ROW: f32 = 21.0;
/// The columns' parchment: theirs on the left, ours on the right.
const COLUMNS: [f32; 2] = [791.0, 42.0];
const COLUMN_TOP: f32 = 230.0;
const COLUMN_WIDTH: f32 = 194.0;
const COLUMN_ROWS: usize = 17;
const TABLE_ROWS: usize = 4;

fn attitude_color(attitude: Attitude) -> Color {
    match attitude {
        Attitude::Gracious => Color::new(0.05, 0.45, 0.1, 1.0),
        Attitude::Polite => TEAL,
        Attitude::Cautious => DARK_INK,
        Attitude::Annoyed => Color::new(0.65, 0.28, 0.02, 1.0),
        Attitude::Furious => RED,
    }
}

fn speaker(owner: usize, view: &DiplomacyMeetingView) -> Speaker {
    Speaker {
        civilization: view.civilization_id.clone(),
        them: view.them.clone(),
        us: view.us.clone(),
        power: view.power,
        mood: match view.attitude {
            Attitude::Furious => 2,
            Attitude::Annoyed => 1,
            _ => 0,
        },
        // Steady through a turn, different from one turn or leader to the next.
        pick: view.turn.unsigned_abs() as usize * 7 + owner,
        give: String::new(),
        get: String::new(),
        city: view.border_city.clone(),
        witness: None,
    }
}

/// One of our own lines, quoted.
fn ours(
    art: &DiplomacyArt,
    owner: usize,
    view: &DiplomacyMeetingView,
    tag: &str,
    fallback: &str,
) -> String {
    let words = art.speeches.say(tag, &speaker(owner, view));
    format!("\"{}\"", words.as_deref().unwrap_or(fallback))
}

/// One frame of the screen: where it sits and what can be clicked.
struct Frame {
    origin: Vec2,
    mouse: Vec2,
    actions: Vec<(Rect, UiAction)>,
}

impl Frame {
    fn at(&self, x: f32, y: f32) -> Vec2 {
        self.origin + vec2(x, y)
    }

    /// A line the player can say.
    fn reply(&mut self, text: &str, y: f32, action: UiAction) {
        let at = self.at(316.0, y);
        let width = measure_cached(text, TEXT).width.min(400.0);
        let hit = Rect::new(at.x, at.y - 15.0, width, 20.0);
        let color = if hit.contains(self.mouse) {
            BLUE
        } else {
            DARK_INK
        };
        text_in(text, at.x, at.y, f32::from(TEXT), 400.0, color);
        self.actions.push((hit, action));
    }

    fn button(&mut self, text: &str, centre: Vec2, action: UiAction) {
        let width = measure_cached(text, TEXT).width + 16.0;
        let hit = Rect::new(centre.x - width * 0.5, centre.y - 16.0, width, 22.0);
        let color = if hit.contains(self.mouse) {
            BLUE
        } else {
            DARK_INK
        };
        centred(text, centre, TEXT, color);
        self.actions.push((hit, action));
    }

    fn lines(&self, text: &str, y: f32, color: Color, rows: usize) {
        // Long speeches are set smaller so that they are not cut off.
        let wrapped = wrap(text, TEXT, 410.0);
        let (size, step, lines) = if wrapped.len() > rows {
            (12, 13.0, wrap(text, 12, 420.0))
        } else {
            (TEXT, 17.0, wrapped)
        };
        for (row, line) in lines.iter().take(rows + 1).enumerate() {
            let at = self.at(516.0, y + row as f32 * step);
            centred(line, at, size, color);
        }
    }

    /// Up and down arrows for a list of `count` rows shown `shown` at a time.
    #[allow(clippy::too_many_arguments)]
    fn scroller(
        &mut self,
        art: &DiplomacyArt,
        list: usize,
        first: usize,
        count: usize,
        shown: usize,
        x: f32,
        ends: [f32; 2],
    ) {
        for (texture, y, to, show) in [
            (&art.up, ends[0], first.saturating_sub(shown), first > 0),
            (&art.down, ends[1], first + shown, first + shown < count),
        ] {
            if show {
                let at = self.at(x, y);
                draw_texture(texture, at.x, at.y, WHITE);
                self.actions.push((
                    Rect::new(at.x, at.y, 26.0, 24.0),
                    UiAction::DiplomacyScroll(list, to),
                ));
            }
        }
    }
}

impl Game {
    pub(in crate::client) fn draw_diplomacy(&self, assets: &Assets) -> Vec<(Rect, UiAction)> {
        let art = assets.diplomacy();
        let mut frame = Frame {
            origin: screen_origin(),
            mouse: ui_pointer(),
            actions: Vec::new(),
        };
        let target = self.diplomacy_target();
        let draft = self
            .screens
            .diplomacy
            .draft
            .as_ref()
            .filter(|(owner, _)| Some(*owner) == target)
            .map(|(_, offer)| offer.clone());
        let Some((owner, view)) =
            target.and_then(|owner| Some((owner, self.sim.diplomacy_meeting_view(owner, draft)?)))
        else {
            let at = frame.at(0.0, 0.0);
            draw_texture(&art.talk, at.x, at.y, WHITE);
            frame.lines("We have not met anyone to talk to.", 400.0, DARK_INK, 2);
            frame.reply("\"Very well.\"", 540.0, UiAction::ToggleDiplomacy);
            return frame.actions;
        };
        let page = self.screens.diplomacy.page;
        let at = frame.at(0.0, 0.0);
        let background = match page {
            DiplomacyPage::Talk => &art.talk,
            DiplomacyPage::Table => &art.counter,
            DiplomacyPage::Active => &art.consider,
        };
        draw_texture(background, at.x, at.y, WHITE);
        self.draw_leader(art, &mut frame, owner, &view);
        match page {
            DiplomacyPage::Talk => self.draw_talk(art, &mut frame, owner, &view),
            DiplomacyPage::Table => self.draw_table(assets, &mut frame, owner, &view),
            DiplomacyPage::Active => self.draw_agreements(&mut frame, owner, &view),
        }
        frame.actions
    }

    fn diplomacy_target(&self) -> Option<usize> {
        let target = self.screens.diplomacy.target;
        target.or_else(|| self.first_leader())
    }

    /// Whose music to play while the diplomacy screen is up, or a question over it.
    pub(crate) fn talks_cue(&self) -> Option<TalksCue> {
        let asked = &self.presentation.ceremonies.confirm;
        let screen = match (self.screens.overlay, asked) {
            (Overlay::Confirm, Some(question)) => question.behind(),
            (overlay, _) => overlay,
        };
        if screen != Overlay::Diplomacy {
            return None;
        }
        let owner = self.diplomacy_target()?;
        Some(TalksCue {
            leader: self.music_cue(owner)?,
            at_war: self.sim.pact(HUMAN, owner) == Pact::War,
        })
    }

    pub(crate) fn music_cue(&self, owner: usize) -> Option<MusicCue> {
        let view = self.sim.music_cue_view(owner)?;
        Some(MusicCue {
            era: view.era,
            culture_group: view.culture_group,
        })
    }

    /// The leader a bare "diplomacy" opens: one with an offer waiting, if any.
    pub(in crate::client) fn first_leader(&self) -> Option<usize> {
        let rivals = self.sim.diplomacy_overview_view();
        rivals
            .iter()
            .find(|rival| rival.treaty_offer.is_some())
            .or_else(|| rivals.first())
            .map(|rival| rival.owner)
    }

    fn draw_leader(
        &self,
        art: &DiplomacyArt,
        frame: &mut Frame,
        owner: usize,
        view: &DiplomacyMeetingView,
    ) {
        let at = frame.at(412.0, 60.0);
        let shown =
            self.screens
                .diplomacy
                .face
                .advance(owner, view.attitude, get_frame_time(), get_time());
        let drawn = view
            .civilization_id
            .as_deref()
            .is_some_and(|id| art.leaders.draw(id, view.era_index, shown, at));
        if !drawn {
            draw_rectangle(at.x, at.y, 200.0, 240.0, Color::from_rgba(90, 76, 56, 255));
            centred(&view.leader_name, at + vec2(100.0, 125.0), 20, WHITE);
        }
        // Arrows either side of the portrait step through the leaders.
        let place = view.others.iter().position(|&other| other == owner);
        if let Some(place) = place
            && view.others.len() > 1
        {
            let count = view.others.len();
            for (x, turn, to) in [
                (368.0, -std::f32::consts::FRAC_PI_2, place + count - 1),
                (630.0, std::f32::consts::FRAC_PI_2, place + 1),
            ] {
                let at = frame.at(x, 168.0);
                draw_texture_ex(
                    &art.up,
                    at.x,
                    at.y,
                    WHITE,
                    DrawTextureParams {
                        rotation: turn,
                        ..Default::default()
                    },
                );
                frame.actions.push((
                    Rect::new(at.x, at.y, 26.0, 24.0),
                    UiAction::OpenDiplomacyWith(view.others[to % count]),
                ));
            }
        }
        frame.lines(
            &format!("{} ({})", view.civ_name, view_text::attitude(view.attitude)),
            345.0,
            attitude_color(view.attitude),
            1,
        );
    }

    /// The leader's side of the talk, in Civ III's words where it has them.
    fn leader_words(
        &self,
        art: &DiplomacyArt,
        owner: usize,
        view: &DiplomacyMeetingView,
    ) -> String {
        let mut speaker = speaker(owner, view);
        if let Some((_, said)) = self
            .screens
            .diplomacy
            .feedback
            .as_ref()
            .filter(|(to, _)| *to == owner)
        {
            if let Said::BrokenDeal(Some(witness))
            | Said::PassageViolation(Some(witness))
            | Said::MilitaryRetract(Some(witness)) = said
            {
                speaker.witness = Some(self.sim.nation_name(*witness));
            }
            let (tag, ours) = said.line();
            return art
                .speeches
                .say(tag, &speaker)
                .unwrap_or_else(|| ours.to_owned());
        }
        if !view.can_negotiate && view.ai_offer.is_none() {
            return "Our envoys have lost touch. Meet us again to negotiate.".to_owned();
        }
        let war = view.pact == Pact::War;
        if self.screens.diplomacy.page == DiplomacyPage::Talk
            && let Some(demand) = view.border_demand
        {
            let (tag, ours) = match demand {
                BorderDemand::Warning => (
                    "AIBORDERWARNING",
                    "Your units are on our land. We ask you to remove them.",
                ),
                BorderDemand::Final => (
                    "AIBORDERWAR",
                    "Remove your units from our land at once, or this means war!",
                ),
            };
            return art
                .speeches
                .say(tag, &speaker)
                .unwrap_or_else(|| ours.to_owned());
        }
        if let Some(offer) = view.ai_offer.as_ref().filter(|_| view.threatens) {
            let wanted = self.term_rows(offer, 0).into_iter().map(|(name, _)| name);
            speaker.get = wanted.collect::<Vec<_>>().join(", ");
        }
        if view.renewing_peace {
            return "Our old terms have expired. Shall we renew peace? Refusal means war."
                .to_owned();
        }
        let (tag, ours) = match &view.ai_offer {
            Some(_) if view.threatens => (
                "AIDEMANDTRIBUTE",
                "Give us what we want, and we will not crush you.",
            ),
            Some(offer) if war && offer.pact.is_some() => ("AIPEACETREATY", "Let us end this war."),
            Some(_) if war => ("AICOUNTERWAR", "We have a proposal for you."),
            Some(_) => ("AICOUNTERPEACE", "We have a proposal for you."),
            None if self.screens.diplomacy.page == DiplomacyPage::Table => {
                ("AIPROPOSALRESPONSE", "What do you propose?")
            }
            None if war => ("AIWARGREETINGS", "Have you come to talk peace?"),
            None if view.allied => ("AIALLIANCEGREETINGS", "What shall we discuss, friend?"),
            None => ("AIPEACEGREETINGS", "What shall we discuss?"),
        };
        art.speeches
            .say(tag, &speaker)
            .unwrap_or_else(|| ours.to_owned())
    }

    fn draw_talk(
        &self,
        art: &DiplomacyArt,
        frame: &mut Frame,
        owner: usize,
        view: &DiplomacyMeetingView,
    ) {
        let words = format!("\"{}\"", self.leader_words(art, owner, view));
        frame.lines(&words, 370.0, TEAL, 4);
        // What stands between us about our borders comes first.
        let border = match (view.border_demand, view.border_complaint) {
            (Some(BorderDemand::Warning), _) => Some((
                "USERWILLRETREAT",
                "We will move our troops.",
                UiAction::AnswerBorderDemand(owner, true),
            )),
            (Some(BorderDemand::Final), _) => Some((
                "USERWILLRETURNHOME",
                "Our mistake. Our units will leave at once.",
                UiAction::AnswerBorderDemand(owner, true),
            )),
            (None, Some(BorderDemand::Warning)) if self.screens.diplomacy.warned != Some(owner) => {
                Some((
                    "USERBORDERWARNING",
                    "Your forces are within our borders! You must withdraw them.",
                    UiAction::DemandWithdrawal(owner),
                ))
            }
            (None, Some(BorderDemand::Final)) => Some((
                "USERBORDERWAR",
                "Remove your forces from our territory or declare WAR!",
                UiAction::DemandWithdrawal(owner),
            )),
            _ => None,
        };
        if let Some((tag, fallback, action)) = border {
            // One line is followed by a note outside its quotation marks.
            let words = ours(art, owner, view, tag, fallback);
            let words = words
                .strip_suffix(">\"")
                .map_or(words.clone(), |note| format!("{note}>"));
            frame.reply(&words, 447.0, action);
        }
        if view.ai_offer.is_some() {
            frame.reply(
                "\"Let us hear your proposal.\"",
                470.0,
                UiAction::DiplomacyPage(DiplomacyPage::Table),
            );
        } else if view.can_negotiate {
            let propose = ours(
                art,
                owner,
                view,
                "USERPROPOSAL",
                "We'd like to propose a deal.",
            );
            frame.reply(&propose, 470.0, UiAction::ClearTable(owner));
        }
        frame.reply(
            "\"What agreements stand between us?\"",
            493.0,
            UiAction::DiplomacyPage(DiplomacyPage::Active),
        );
        let goodbye = ours(art, owner, view, "USEREXIT", "Goodbye.");
        frame.reply(&goodbye, 516.0, UiAction::ToggleDiplomacy);
    }

    fn draw_table(
        &self,
        assets: &Assets,
        frame: &mut Frame,
        owner: usize,
        view: &DiplomacyMeetingView,
    ) {
        let art = assets.diplomacy();
        let offer = &view.offer;
        let theirs = view.ai_offer.as_ref() == Some(offer);
        // 511A41 sets +EE9 until the player edits this draft.
        let quoted = matches!(&self.screens.diplomacy.feedback,
            Some((leader, Said::Price { .. })) if *leader == owner)
            && !theirs
            && view.can_negotiate
            && !view.renewing_peace;
        // 520293 skips USERCOUNTER in message 6 (mode 2).
        let editable = view.can_negotiate && !view.renewing_peace;
        let words = format!("\"{}\"", self.leader_words(art, owner, view));
        frame.lines(&words, 366.0, TEAL, 4);
        for side in 0..2 {
            self.draw_column(art, frame, owner, view, side, editable);
        }

        match self.screens.diplomacy.amount.filter(|_| editable) {
            Some(amount) => self.draw_amount(frame, owner, offer, amount),
            None => {
                let headings = if theirs || quoted {
                    [
                        format!("{} Wants", view.civ_name),
                        format!("{} Offers", view.civ_name),
                    ]
                } else {
                    ["We Offer".to_owned(), "We Want".to_owned()]
                };
                for (side, heading) in headings.iter().enumerate() {
                    self.draw_terms(art, frame, owner, offer, side, heading, editable);
                }
            }
        }

        let notice = if let Some(terms) = offer.vassalage {
            Some(self.sim.vassal_war_preview(HUMAN, owner, terms))
        } else if offer.terms.iter().any(|terms| terms.has_per_turn()) {
            if offer.pact == Some(Pact::Peace) {
                Some("Canceling this deal after 20 turns also ends peace.".to_owned())
            } else {
                Some("This deal may be canceled peacefully after 20 turns.".to_owned())
            }
        } else if offer.pact.is_some() {
            Some("This deal will last until war is redeclared.".to_owned())
        } else {
            None
        };
        if let Some(notice) = notice {
            frame.lines(&notice, 576.0, RED, 3);
        }

        let empty = offer.pact.is_none() && !offer.bundled();
        let reply = |tag, fallback| ours(art, owner, view, tag, fallback);
        if theirs {
            let (accept, decline) = if view.renewing_peace {
                (
                    "Renew peace.".to_owned(),
                    "Refuse and declare war.".to_owned(),
                )
            } else if view.threatens {
                (
                    reply("USERWILLGIVETRIBUTE", "We agree to your demands. For now."),
                    reply(
                        "USERWILLNOTGIVETRIBUTE",
                        "Take your empty threats elsewhere.",
                    ),
                )
            } else {
                (
                    reply("USERACCEPT", "Very well, we accept."),
                    reply("USERREJECT", "No, we decline."),
                )
            };
            let accepting = UiAction::AcceptOffer(owner, offer.clone());
            frame.reply(&accept, 646.0, accepting);
            frame.reply(&decline, 668.0, UiAction::DeclineOffer(owner));
        } else if quoted {
            // The price inquiry lives only in this meeting. A refusal
            // discards the draft without declining any pending audience.
            frame.reply(
                &reply("USERACCEPT", "Very well, we accept."),
                646.0,
                UiAction::ProposeTreaty(owner, offer.clone()),
            );
            frame.reply(
                &reply("USERREJECT", "No, we decline."),
                668.0,
                UiAction::ClearTable(owner),
            );
        } else if editable && !empty {
            // Civ III lets us force anything we ask for, whatever they think of it.
            let threaten = offer.pact.is_none()
                && offer.vassalage.is_none()
                && offer.terms[1] != Default::default();
            let question = items::price_question(offer);
            // The replies sit in rows ending just above "Forget it".
            let rows = 1 + usize::from(question.is_some()) + usize::from(threaten);
            let mut y = 690.0 - 22.0 * rows as f32;
            let propose = reply("USEROFFER", "Will you accept this deal?");
            let proposing = UiAction::ProposeTreaty(owner, offer.clone());
            frame.reply(&propose, y, proposing);
            if let Some(tag) = question {
                y += 22.0;
                let wanted: Vec<_> = self
                    .term_rows(offer, 1)
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect();
                let mut speaker = speaker(owner, view);
                speaker.give = match offer.pact {
                    // Civ III's line reads "for a ...", so name the treaty.
                    Some(Pact::Peace) if wanted.len() == 1 => "Peace Treaty".to_owned(),
                    _ => wanted.join(", "),
                };
                speaker.get = self
                    .term_rows(offer, 0)
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect::<Vec<_>>()
                    .join(", ");
                let ask = art.speeches.say(tag, &speaker);
                let ask = if tag == "USERASKFOREXCHANGE" {
                    ask.as_deref().unwrap_or("What would you give us for this?")
                } else {
                    ask.as_deref().unwrap_or("What would you need for this?")
                };
                let asking = UiAction::AskPrice(owner, offer.clone());
                frame.reply(&format!("\"{ask}\""), y, asking);
            }
            if threaten {
                y += 22.0;
                let threat = reply("USERTHREAT", "Accept this deal or pay the consequences!");
                frame.reply(&threat, y, UiAction::DemandTreaty(owner, offer.clone()));
            }
        }
        let forget = reply("USERNEVERMIND", "Forget it.");
        let back = UiAction::DiplomacyPage(DiplomacyPage::Talk);
        frame.reply(&forget, 690.0, back);

        if editable {
            let clear = frame.at(404.0, 741.0);
            frame.button("Clear Table", clear, UiAction::ClearTable(owner));
            let new = frame.at(512.0, 741.0);
            frame.button("New", new, UiAction::ClearTable(owner));
        }
        let active = frame.at(620.0, 741.0);
        frame.button(
            "Active",
            active,
            UiAction::DiplomacyPage(DiplomacyPage::Active),
        );

        if shows_advisor_verdict(theirs, quoted, empty)
            && let Some(verdict) = self.screens.diplomacy.verdict
        {
            self.draw_verdict(assets, frame, verdict);
        } else if !theirs && !quoted && empty {
            self.draw_rival_advice(assets, frame, owner, view);
        }
    }

    /// One side's tradeable groups, with the open group's items indented.
    fn draw_column(
        &self,
        art: &DiplomacyArt,
        frame: &mut Frame,
        owner: usize,
        view: &DiplomacyMeetingView,
        side: usize,
        editable: bool,
    ) {
        let list: Vec<Group> = groups(view, side, &view.offer, |terms| {
            self.sim.vassal_offer_label(terms)
        });
        let open = self.screens.diplomacy.open[side];
        // (label, indent, (icon, large), what a click does)
        type DealRow<'a> = (&'a str, f32, Option<(usize, bool)>, Option<UiAction>);
        let mut rows: Vec<DealRow<'_>> = Vec::new();
        for (index, group) in list.iter().enumerate() {
            let click = (!group.is_empty()).then_some(UiAction::DiplomacyGroup(side, index));
            let large = open == Some(index) && !group.is_empty();
            rows.push((&group.name, 0.0, Some((group.icon, large)), click));
            if open == Some(index) {
                for (label, pick) in &group.items {
                    let action = match pick {
                        Pick::Put(changed) => UiAction::EditTreatyDraft(owner, (**changed).clone()),
                        &Pick::Amount { per_turn, max } => {
                            UiAction::DiplomacyAmount(Some(Amount {
                                side,
                                per_turn,
                                amount: if per_turn { 1 } else { max.min(50) },
                                max,
                            }))
                        }
                    };
                    rows.push((label, 14.0, None, Some(action)));
                }
            }
        }
        let first = self.screens.diplomacy.scroll[side].min(rows.len().saturating_sub(COLUMN_ROWS));
        let x = COLUMNS[side];
        let count = rows.len();
        for (row, (label, indent, icon, action)) in
            rows.into_iter().skip(first).take(COLUMN_ROWS).enumerate()
        {
            let at = frame.at(x, COLUMN_TOP + row as f32 * ROW);
            let hit = Rect::new(at.x, at.y, COLUMN_WIDTH, ROW);
            let action = action.filter(|_| editable);
            let color = if action.is_none() {
                FADED
            } else if hit.contains(frame.mouse) {
                BLUE
            } else {
                DARK_INK
            };
            let icon_pad = if icon.is_some_and(|(_, large)| large) {
                40.0
            } else {
                24.0
            };
            text_in(
                label,
                at.x + indent,
                at.y + 16.0,
                f32::from(TEXT),
                COLUMN_WIDTH - indent - icon_pad,
                color,
            );
            if let Some((icon, large)) = icon {
                let (src, offset) = if large {
                    (
                        Rect::new(0.0, 1.0 + icon as f32 * 38.0, 37.0, 37.0),
                        vec2(COLUMN_WIDTH - 37.0, 0.0),
                    )
                } else {
                    (
                        Rect::new(231.0, 1.0 + icon as f32 * 19.0, 18.0, 18.0),
                        vec2(COLUMN_WIDTH - 20.0, 1.0),
                    )
                };
                sprite(&art.icons, src, at + offset);
            }
            if let Some(action) = action {
                frame.actions.push((hit, action));
            }
        }
        frame.scroller(
            art,
            side,
            first,
            count,
            COLUMN_ROWS,
            x + COLUMN_WIDTH * 0.5 - 13.0,
            [200.0, 592.0],
        );
    }

    /// One side of the table. A click takes a line back off it.
    #[allow(clippy::too_many_arguments)]
    /// One side of the table, each line with the offer that is left without it.
    fn term_rows(&self, offer: &TreatyOffer, side: usize) -> Vec<(String, TreatyOffer)> {
        let terms = &offer.terms[side];
        let mut rows: Vec<(String, TreatyOffer)> = Vec::new();
        let without = |change: &dyn Fn(&mut TreatyOffer)| {
            let mut changed = offer.clone();
            change(&mut changed);
            changed
        };
        if let Some(pact) = offer.pact {
            rows.push((pact.name().to_owned(), without(&|o| o.pact = None)));
        }
        if let Some(vassal) = offer.vassalage
            && side == 1
        {
            let label = self.sim.vassal_offer_label(vassal);
            rows.push((label, without(&|o| o.vassalage = None)));
        }
        if terms.gold > 0 {
            let changed = without(&|o| o.terms[side] = terms.set_gold(0));
            rows.push((format!("{} gold", terms.gold), changed));
        }
        if terms.gold_per_turn > 0 {
            let changed = without(&|o| o.terms[side] = terms.set_gold_per_turn(0));
            rows.push((format!("{} gold per turn", terms.gold_per_turn), changed));
        }
        for &resource in terms.resources() {
            let changed = without(&|o| o.terms[side] = terms.remove_resource(resource));
            rows.push((resource.name().to_owned(), changed));
        }
        for tech in terms.technologies() {
            let changed = without(&|o| o.terms[side] = terms.remove_technology(tech));
            rows.push((tech.name().to_owned(), changed));
        }
        for map in terms.maps() {
            let changed = without(&|o| o.terms[side] = terms.remove_map(map));
            rows.push((map.name().to_owned(), changed));
        }
        if terms.passage() {
            // 514284–5144A3. Removing an agreement, alliance or embargo clears both sides.
            let changed = offer.without_mutual_passage();
            rows.push(("Right of Passage".to_owned(), changed));
        }
        if terms.protection() {
            let changed = offer.without_mutual_protection();
            rows.push(("Mutual Protection Pact".to_owned(), changed));
        }
        for &target in terms.alliances() {
            let name = view_text::player_name(&self.sim, target);
            let changed = offer.without_mutual_alliance(target);
            rows.push((format!("Military Alliance against {name}"), changed));
        }
        for &target in terms.embargoes() {
            let name = view_text::player_name(&self.sim, target);
            let changed = offer.without_mutual_embargo(target);
            rows.push((format!("Joint embargo against {name}"), changed));
        }
        for &other in terms.contacts() {
            let name = view_text::player_name(&self.sim, other);
            let changed = without(&|o| o.terms[side] = terms.remove_contact(other));
            rows.push((format!("Contact with {name}"), changed));
        }
        for &unit in terms.workers() {
            let name = view_text::worker_name(&self.sim, unit);
            let changed = without(&|o| o.terms[side] = terms.remove_worker(unit));
            rows.push((name, changed));
        }
        for &city in terms.cities() {
            let name = self
                .sim
                .city_name_view(city)
                .unwrap_or_else(|| "Unavailable city".to_owned());
            let changed = without(&|o| o.terms[side] = terms.remove_city(city));
            rows.push((name, changed));
        }
        rows
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_terms(
        &self,
        art: &DiplomacyArt,
        frame: &mut Frame,
        owner: usize,
        offer: &TreatyOffer,
        side: usize,
        heading: &str,
        editable: bool,
    ) {
        // Ours reads on the right, theirs on the left, as in Civ III.
        let right = side == 0;
        let place = |text: &str, y: f32| {
            let width = measure_cached(text, TEXT).width.min(196.0);
            vec2(if right { 718.0 - width } else { 316.0 }, y)
        };
        let head = place(heading, 457.0);
        let at = frame.at(head.x, head.y);
        text_in(heading, at.x, at.y, f32::from(TEXT), 196.0, BLUE);

        let rows = self.term_rows(offer, side);

        let first =
            self.screens.diplomacy.scroll[2 + side].min(rows.len().saturating_sub(TABLE_ROWS));
        let count = rows.len();
        for (row, (label, changed)) in rows.into_iter().skip(first).take(TABLE_ROWS).enumerate() {
            let line = place(&label, 477.0 + row as f32 * 18.0);
            let at = frame.at(line.x, line.y);
            let width = measure_cached(&label, TEXT).width.min(196.0);
            let hit = Rect::new(at.x, at.y - 14.0, width, 18.0);
            let color = if editable && hit.contains(frame.mouse) {
                BLUE
            } else {
                DARK_INK
            };
            text_in(&label, at.x, at.y, f32::from(TEXT), 196.0, color);
            if editable {
                frame
                    .actions
                    .push((hit, UiAction::EditTreatyDraft(owner, changed)));
            }
        }
        frame.scroller(
            art,
            2 + side,
            first,
            count,
            TABLE_ROWS,
            if right { 520.0 } else { 478.0 },
            [458.0, 512.0],
        );
    }

    fn draw_amount(&self, frame: &mut Frame, owner: usize, offer: &TreatyOffer, amount: Amount) {
        let giver = if amount.side == 0 {
            "We give"
        } else {
            "They give"
        };
        let unit = if amount.per_turn {
            "gold per turn"
        } else {
            "gold"
        };
        frame.lines(
            &format!("{giver} {} {unit} (at most {})", amount.amount, amount.max),
            465.0,
            DARK_INK,
            1,
        );
        let steps: [i32; 4] = if amount.per_turn {
            [-5, -1, 1, 5]
        } else {
            [-100, -10, 10, 100]
        };
        for (index, step) in steps.into_iter().enumerate() {
            let changed = Amount {
                amount: clamp_amount(amount.amount.saturating_add(step), amount.max),
                ..amount
            };
            let at = frame.at(428.0 + index as f32 * 58.0, 495.0);
            frame.button(
                &format!("{step:+}"),
                at,
                UiAction::DiplomacyAmount(Some(changed)),
            );
        }
        let mut changed = offer.clone();
        let terms = &offer.terms[amount.side];
        changed.terms[amount.side] = if amount.per_turn {
            terms.set_gold_per_turn(amount.amount)
        } else {
            terms.set_gold(amount.amount)
        };
        let put = frame.at(462.0, 527.0);
        frame.button(
            "Put it on the table",
            put,
            UiAction::EditTreatyDraft(owner, changed),
        );
        let never = frame.at(600.0, 527.0);
        frame.button("Cancel", never, UiAction::DiplomacyAmount(None));
    }

    /// Before anything is on the table, the foreign advisor sizes them up:
    /// their army against ours, what stops our trade and their science,
    /// one at a time, in Civ III's words (`DIPLOADVICEMILITARY_*`,
    /// `DIPLOADVICETRADE_*`, `DIPLOADVICESCIENCE_*`).
    fn draw_rival_advice(
        &self,
        assets: &Assets,
        frame: &mut Frame,
        owner: usize,
        view: &DiplomacyMeetingView,
    ) {
        let military = [
            (
                "DIPLOADVICEMILITARY_LESSTHANUS",
                "Our forces outnumber the $CIVNOUN0. That's good...",
            ),
            (
                "DIPLOADVICEMILITARY_EQUALWITHUS",
                "The $CIVADJ0 military force is about the same size as ours.",
            ),
            (
                "DIPLOADVICEMILITARY_MORETHANUS",
                "The $CIVADJ0 military forces outnumber us! That's not good...",
            ),
        ];
        let science = [
            (
                "DIPLOADVICESCIENCE_LESSTHANUS",
                "The $CIVADJ0 scientists are not very advanced.",
            ),
            (
                "DIPLOADVICESCIENCE_EQUALWITHUS",
                "The $CIVADJ0 scientific achievements match our own.",
            ),
            (
                "DIPLOADVICESCIENCE_MORETHANUS",
                "The $CIVADJ0 people are technologically advanced!",
            ),
        ];
        let script = assets.standings();
        let values = [
            ("$CIVNOUN0", view.them.noun.clone()),
            ("$CIVADJ0", view.them.adjective.clone()),
        ];
        let say = |(tag, ours): (&str, &str), mood| {
            advisor_says(script.popup(tag), tag, ours, &values, "", mood)
        };
        let mood = |level: usize| if level == 2 { SAD } else { HAPPY };
        // What stops our trade, if anything (`DIPLOADVICETRADE_*`).
        let barrier = view.trade_barrier.map(|barrier| match barrier {
            TradeBarrier::OurEmbargo => (
                "DIPLOADVICETRADE_OUREMBARGO",
                "We have agreed not to trade with the $CIVNOUN0.",
            ),
            TradeBarrier::TheirEmbargo => (
                "DIPLOADVICETRADE_THEIREMBARGO",
                "The $CIVNOUN0 have a trade embargo against us.",
            ),
            TradeBarrier::NoRoad => (
                "DIPLOADVICETRADE_LAND",
                "We cannot trade goods with the $CIVNOUN0. We need a road to their capital.",
            ),
            TradeBarrier::NoSeaRoute => (
                "DIPLOADVICETRADE_WATER",
                "We cannot trade goods with the $CIVNOUN0 without a sea route.",
            ),
        });
        // One remark at a time: their army, what stops our trade, then
        // their science; a click on the advisor moves to the next.
        let mut remarks = vec![say(military[view.power.min(2)], mood(view.power))];
        if let Some(line) = barrier {
            remarks.push(say(line, SAD));
        }
        remarks.push(say(science[view.science.min(2)], mood(view.science)));
        let step = match self.screens.diplomacy.remark {
            Some((shown, step)) if shown == owner => step,
            _ => 0,
        };
        let (words, face) = &remarks[step % remarks.len()];
        let era = self.sim.foreign_view(HUMAN).era;
        assets.foreign.draw_advice(words, *face, era, frame.origin);
        frame.actions.push((
            Rect::new(frame.origin.x + 808.0, frame.origin.y, 207.0, 207.0),
            UiAction::NextRemark(owner),
        ));
    }

    /// The foreign advisor's word on the table, top right.
    fn draw_verdict(&self, assets: &Assets, frame: &Frame, verdict: DealVerdict) {
        let (tag, ours) = match verdict {
            DealVerdict::Acceptable => (
                "DIPLOADVICETRADE_DEAL_ACCEPT",
                "This deal will probably be acceptable.",
            ),
            DealVerdict::Insufficient => (
                "DIPLOADVICETRADE_DEAL_WEAKREJECT",
                "I doubt they will accept this.",
            ),
            DealVerdict::Neutral => (
                "DIPLOADVICETRADE_DEAL_NEUTRALREJECT",
                "We should offer more.",
            ),
            DealVerdict::Strong => (
                "DIPLOADVICETRADE_DEAL_STRONGREJECT",
                "Our offer is far too low.",
            ),
            // 5213BD uses one advisor response for all special refusals.
            DealVerdict::Never
            | DealVerdict::BrokenDeal(_)
            | DealVerdict::PassageViolation(_)
            | DealVerdict::MilitaryRetract(_) => (
                "DIPLOADVICETRADE_DEAL_TOTALREJECT",
                "They would never accept such a deal.",
            ),
        };
        let words = assets.trade.advisor_line(tag).unwrap_or(ours);
        let mood = if verdict == DealVerdict::Acceptable {
            0
        } else {
            1
        };
        let era = self.sim.foreign_view(HUMAN).era;
        assets.foreign.draw_advice(words, mood, era, frame.origin);
    }

    /// The standing treaty and deals, and what can be ended.
    fn draw_agreements(&self, frame: &mut Frame, owner: usize, view: &DiplomacyMeetingView) {
        let rivals = self.sim.diplomacy_overview_view();
        let rival = rivals.iter().find(|rival| rival.owner == owner);
        let mut status = view.pact.name().to_owned();
        if let Some(rival) = &rival {
            if let Some(vassal) = &rival.vassal_status {
                status = vassal.clone();
            }
            if rival.has_embassy {
                status.push_str(" · Embassy");
            }
        }
        frame.lines(&status, 368.0, TEAL, 1);

        let first = self.screens.diplomacy.scroll[0].min(view.deals.len().saturating_sub(1));
        let mut y = 458.0;
        if view.deals.is_empty() {
            frame.lines("No deals are running between us.", y + 30.0, DARK_INK, 1);
        }
        for deal in view.deals.iter().skip(first).take(3) {
            let side = |items: &[crate::sim::DealItem]| {
                if items.is_empty() {
                    "nothing".to_owned()
                } else {
                    view_text::items(items)
                }
            };
            frame.lines(
                &format!(
                    "We give {} · they give {}",
                    side(&deal.ours),
                    side(&deal.theirs)
                ),
                y,
                DARK_INK,
                1,
            );
            let at = frame.at(516.0, y + 17.0);
            if deal.turns_left > 0 {
                centred(&format!("{} turns left", deal.turns_left), at, TEXT, FADED);
            } else if deal.peace {
                frame.button("Cancel and declare war", at, UiAction::CancelPact(owner));
            } else {
                frame.button("Cancel this deal", at, UiAction::CancelDeal(deal.id));
            }
            y += 40.0;
        }
        if view.deals.len() > 3 {
            let next = (first + 3) % view.deals.len();
            let at = frame.at(690.0, 538.0);
            frame.button("More", at, UiAction::DiplomacyScroll(0, next));
        }

        let mut y = 590.0;
        if view.can_cancel_pact {
            frame.reply(
                &format!("\"We are ending our {}.\"", view.pact.name()),
                y,
                UiAction::CancelPact(owner),
            );
            y += 23.0;
        }
        if view.can_release {
            frame.reply(
                "\"We grant you your independence.\"",
                y,
                UiAction::ReleaseVassal(owner),
            );
        }
        if rival.is_some_and(|rival| rival.treaty_offer.is_some()) {
            frame.reply(
                "\"Let us see your proposal.\"",
                660.0,
                UiAction::DiplomacyPage(DiplomacyPage::Table),
            );
        }
        frame.reply(
            "\"Back.\"",
            683.0,
            UiAction::DiplomacyPage(DiplomacyPage::Talk),
        );
    }
}

fn shows_advisor_verdict(theirs: bool, quoted: bool, empty: bool) -> bool {
    !theirs && !quoted && !empty
}

#[cfg(test)]
mod remark_tests {
    use super::super::{Game, UiAction};
    use super::shows_advisor_verdict;
    use crate::sim::TreatyOffer;

    #[test]
    fn a_click_on_the_advisor_moves_to_the_next_remark_for_that_leader_only() {
        let mut game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        game.perform_action(UiAction::NextRemark(1));
        game.perform_action(UiAction::NextRemark(1));
        assert_eq!(game.screens.diplomacy.remark, Some((1, 2)));
        // Another leader starts again from the first remark.
        game.perform_action(UiAction::NextRemark(2));
        assert_eq!(game.screens.diplomacy.remark, Some((2, 1)));
    }

    #[test]
    fn mutual_pacts_appear_on_and_clear_both_sides_of_the_table() {
        let game = Game::new(crate::sim::Simulation::new(
            crate::test_support::seeded_map(),
        ));
        let cases = [
            TreatyOffer::default().with_mutual_passage(),
            TreatyOffer::default().with_mutual_protection(),
            TreatyOffer::default().with_mutual_alliance(2),
            TreatyOffer::default().with_mutual_embargo(2),
        ];
        for offer in cases {
            for side in 0..2 {
                let rows = game.term_rows(&offer, side);
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].1, TreatyOffer::default());
            }
        }
    }

    #[test]
    fn advisor_verdict_is_hidden_on_quoted_counteroffers() {
        assert!(shows_advisor_verdict(false, false, false));
        assert!(!shows_advisor_verdict(true, false, false));
        assert!(!shows_advisor_verdict(false, true, false));
        assert!(!shows_advisor_verdict(false, false, true));
    }
}
