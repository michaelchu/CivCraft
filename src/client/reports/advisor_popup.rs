//! Civ III's advisor popups: a parchment box at the top right of the map with
//! the advisor's head above it, the words of a `script.txt` popup (links in
//! blue, the city governor's combo box where it asks for a choice) and round buttons.

use super::asset_error::AssetResult;
use super::media::MediaResolver;
use super::script_text::{HAPPY, Popup, Speaker};
use super::{
    Assets, Color, Rect, Texture2D, UiAction, Vec2, draw_line, draw_rectangle,
    draw_rectangle_lines, draw_text, screen_height, screen_width, vec2,
};
use crate::client::ui::{
    COMBO_ARROW, COMBO_HEIGHT, COMBO_ROW, INK, advisor_head, centred, choosing, combo_edge,
    combo_row, measure_cached,
};

/// The advisors who speak in popups, by the name `#advisor` lines give them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::client) enum Advisor {
    Domestic,
    Trade,
    Military,
    Foreign,
    Culture,
    Science,
}

impl Advisor {
    const ALL: [Self; 6] = [
        Self::Domestic,
        Self::Trade,
        Self::Military,
        Self::Foreign,
        Self::Culture,
        Self::Science,
    ];

    pub(in crate::client) fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|advisor| advisor.script_name().eq_ignore_ascii_case(name))
    }

    fn script_name(self) -> &'static str {
        match self {
            Self::Domestic => "Domestic",
            Self::Trade => "Trade",
            Self::Military => "Military",
            Self::Foreign => "Foreign",
            Self::Culture => "Culture",
            Self::Science => "Science",
        }
    }

    /// The popup's title, as Civ III heads it.
    pub(in crate::client) fn title(self) -> &'static str {
        match self {
            Self::Domestic => "Domestic Advisor",
            Self::Trade => "Trade Advisor",
            Self::Military => "Military Advisor",
            Self::Foreign => "Foreign Advisor",
            Self::Culture => "Cultural Advisor",
            Self::Science => "Science Advisor",
        }
    }

    fn sheet(self) -> &'static str {
        match self {
            Self::Domestic => "SmallHeads/popupDOMESTIC",
            Self::Trade => "SmallHeads/popupTRADE",
            Self::Military => "SmallHeads/popupMILITARY",
            Self::Foreign => "SmallHeads/popupFOREIGN",
            Self::Culture => "SmallHeads/popupCULTURE",
            Self::Science => "SmallHeads/popupSCIENCE",
        }
    }
}

/// Who speaks a popup and with what face: its `#advisor` line, or `fallback`
/// with a happy face when the line is missing or names someone unknown.
pub(in crate::client) fn speaker_of(popup: Option<&Popup>, fallback: Advisor) -> (Advisor, usize) {
    popup
        .and_then(|popup| popup.speaker.as_ref())
        .and_then(|Speaker { advisor, mood }| Advisor::named(advisor).map(|known| (known, *mood)))
        .unwrap_or((fallback, HAPPY))
}

/// The six advisors' popup portraits: eras are rows, moods columns.
pub(in crate::client) struct AdvisorHeads {
    sheets: Vec<Texture2D>,
}

impl AdvisorHeads {
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let sheets = Advisor::ALL
            .into_iter()
            .map(|advisor| crate::client::ui::art(media, advisor.sheet()))
            .collect::<AssetResult<_>>()?;
        Ok(Self { sheets })
    }

    fn draw(&self, advisor: Advisor, era: usize, mood: usize, at: Vec2) {
        let index = Advisor::ALL.iter().position(|known| *known == advisor);
        if let Some(sheet) = index.and_then(|index| self.sheets.get(index)) {
            advisor_head(sheet, era.min(3), mood.min(3), at);
        }
    }
}

/// A piece of a line: words, a link (blue and underlined) or the pull-down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::client) enum Span {
    Words(String),
    Link(String),
    Pulldown,
}

/// One line of a popup. `^` starts a line in Civ III's text, and `^^` starts
/// one that stands apart in the middle, as links and pull-downs do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::client) struct Row {
    pub(in crate::client) centred: bool,
    pub(in crate::client) spans: Vec<Span>,
}

/// A popup's words as rows: each `$NAME` of `values` put in, brackets and
/// braces (Civ III's emphasis) dropped, `$LINK0` shown as `link` and
/// `$LINK<shown=entry>` as its shown words, `$DROPLINK0` as the pull-down.
pub(in crate::client) fn rows(words: &str, values: &[(&str, &str)], link: &str) -> Vec<Row> {
    let mut text = words.replace(['[', ']', '{', '}'], "");
    for (name, value) in values {
        text = text.replace(name, value);
    }
    let mut rows = Vec::new();
    let mut centre_next = false;
    for (index, piece) in text.split('^').enumerate() {
        let piece = piece.trim();
        if piece.is_empty() {
            // A second `^` in a row; a leading one only starts the first line.
            centre_next = index > 0;
            continue;
        }
        rows.push(Row {
            centred: std::mem::take(&mut centre_next),
            spans: spans(piece, link),
        });
    }
    rows
}

fn spans(mut text: &str, link: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let words = |spans: &mut Vec<Span>, part: &str| {
        if !part.trim().is_empty() {
            spans.push(Span::Words(part.to_owned()));
        }
    };
    while let Some(start) = text.find('$') {
        let rest = &text[start..];
        let (span, used) = if rest.starts_with("$DROPLINK0") {
            (Span::Pulldown, "$DROPLINK0".len())
        } else if rest.starts_with("$LINK0") {
            (Span::Link(link.to_owned()), "$LINK0".len())
        } else if let Some(inner) = rest.strip_prefix("$LINK<")
            && let Some(end) = inner.find('>')
        {
            let shown = inner[..end].split('=').next().unwrap_or_default();
            (Span::Link(shown.to_owned()), "$LINK<".len() + end + 1)
        } else {
            words(&mut spans, &text[..=start]);
            text = &text[start + 1..];
            continue;
        };
        words(&mut spans, &text[..start]);
        spans.push(span);
        text = &text[start + used..];
    }
    words(&mut spans, text);
    // Words split around a lone `$` join up again.
    let mut joined: Vec<Span> = Vec::new();
    for span in spans {
        match (joined.last_mut(), span) {
            (Some(Span::Words(before)), Span::Words(after)) => before.push_str(&after),
            (_, span) => joined.push(span),
        }
    }
    joined
}

/// The pull-down list a popup asks with: what it shows, its choices and
/// whether it is open, scrolled to `first`.
pub(in crate::client) struct Pulldown<'a> {
    pub(in crate::client) options: &'a [String],
    pub(in crate::client) picked: usize,
    pub(in crate::client) open: bool,
    pub(in crate::client) first: usize,
}

/// Choices an open pull-down shows at once; the wheel scrolls the rest.
pub(in crate::client) const PULLDOWN_ROWS: usize = 12;

/// Scripted size and position overrides (`#xs`, `#ys`, `#x`, `#y`, `#popup_center`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::client) struct PopupPlacement {
    pub(in crate::client) xs: Option<f32>,
    pub(in crate::client) ys: Option<f32>,
    pub(in crate::client) x: Option<f32>,
    pub(in crate::client) y: Option<f32>,
    pub(in crate::client) center: bool,
}

impl PopupPlacement {
    /// Parses `#xs`, `#ys`, `#x`, `#y`, and `#popup_center` directives from a
    /// `script.txt` section's lines.
    #[allow(dead_code)]
    pub(in crate::client) fn parse<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut placement = Self::default();
        for raw in lines {
            let line = raw.trim();
            if let Some(val) = line.strip_prefix("#xs ") {
                placement.xs = val.trim().parse().ok();
            } else if let Some(val) = line.strip_prefix("#ys ") {
                placement.ys = val.trim().parse().ok();
            } else if let Some(val) = line.strip_prefix("#x ") {
                placement.x = val.trim().parse().ok();
            } else if let Some(val) = line.strip_prefix("#y ") {
                placement.y = val.trim().parse().ok();
            } else if line.starts_with("#popup_center") {
                placement.center = true;
            }
        }
        placement
    }

    fn width(self) -> f32 {
        self.xs.unwrap_or(WIDTH).max(160.0)
    }

    fn panel_rect(self, content_height: f32, screen_w: f32, screen_h: f32) -> Rect {
        let width = self.width().min(screen_w.max(160.0));
        let height = self.ys.map_or(content_height, |ys| content_height.max(ys));
        let head_h = 110.0;
        let max_x = (screen_w - width).max(0.0);
        let max_y = (screen_h - height).max(0.0);
        let x = if self.center {
            (screen_w - width) * 0.5
        } else if let Some(x) = self.x {
            x
        } else {
            screen_w - width - 24.0
        }
        .clamp(0.0, max_x)
        .floor();
        let y = if self.center {
            (screen_h - height) * 0.5
        } else if let Some(y) = self.y {
            y
        } else {
            head_h + 44.0
        }
        .clamp(0.0, max_y)
        .floor();
        Rect::new(x, y, width, height)
    }
}

/// Everything an advisor popup shows.
pub(in crate::client) struct AdvisorPopup<'a> {
    pub(in crate::client) advisor: Advisor,
    pub(in crate::client) mood: usize,
    pub(in crate::client) era: usize,
    pub(in crate::client) rows: &'a [Row],
    pub(in crate::client) pulldown: Option<Pulldown<'a>>,
    pub(in crate::client) labels: &'a [&'a str],
    pub(in crate::client) picked: usize,
}

const WIDTH: f32 = 380.0;
const TEXT: u16 = 16;
const LINE: f32 = 20.0;
const CHOICE: f32 = 27.0;
/// The step between the wrapped lines of one choice.
const CHOICE_LINE: f32 = 20.0;

/// Breaks a choice at spaces so each line fits `width` at the choice size.
fn wrap_choice(label: &str, width: f32) -> Vec<String> {
    let fits = |text: &str| measure_cached(text, 17).width <= width;
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in label.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || fits(&candidate) {
            line = candidate;
        } else {
            lines.push(std::mem::replace(&mut line, word.to_string()));
        }
    }
    lines.push(line);
    lines
}
/// Civ III's links and the chosen answer.
pub(in crate::client) const LINK: Color = Color::new(0.1, 0.35, 0.65, 1.0);
const BORDER: Color = Color::new(8.0 / 255.0, 73.0 / 255.0, 43.0 / 255.0, 1.0);
const BORDER_LIGHT: Color = Color::new(1.0, 247.0 / 255.0, 214.0 / 255.0, 1.0);
const SHADE: Color = Color::new(206.0 / 255.0, 198.0 / 255.0, 173.0 / 255.0, 1.0);

/// The width text inside the popup wraps to.
const TEXT_WIDTH: f32 = WIDTH - 40.0;

/// `popupborders.pcx`'s frame: dark green, a light line, dark green again and
/// a shaded edge inside.
fn border(rect: Rect) {
    for (inset, color) in [
        (0.0, BORDER),
        (1.0, BORDER_LIGHT),
        (2.0, BORDER),
        (3.0, SHADE),
        (4.0, SHADE),
    ] {
        draw_rectangle_lines(
            rect.x + inset,
            rect.y + inset,
            rect.w - inset * 2.0,
            rect.h - inset * 2.0,
            1.0,
            color,
        );
    }
}

fn span_width(span: &Span, pulldown: Option<&Pulldown>) -> f32 {
    match span {
        Span::Words(words) => measure_cached(words, TEXT).width,
        Span::Link(link) => measure_cached(link, TEXT).width,
        Span::Pulldown => pulldown.map_or(0.0, pulldown_width),
    }
}

/// A combo box as wide as its longest choice, and never narrower than the
/// city governor's.
fn pulldown_width(pulldown: &Pulldown) -> f32 {
    let widest = pulldown
        .options
        .iter()
        .map(|option| measure_cached(option, TEXT).width)
        .fold(0.0, f32::max);
    (widest + COMBO_ARROW + 12.0).clamp(199.0, TEXT_WIDTH - 12.0)
}

/// Lines a popup's rows take once wrapped: a plain row wraps word by word,
/// links included; a centred one stays on one line.
#[cfg(test)]
#[allow(dead_code)]
fn lines(rows: &[Row]) -> Vec<(bool, Vec<Span>)> {
    lines_in(rows, TEXT_WIDTH)
}

fn lines_in(rows: &[Row], text_width: f32) -> Vec<(bool, Vec<Span>)> {
    let mut lines = Vec::new();
    for row in rows {
        if row.centred {
            lines.push((true, row.spans.clone()));
            continue;
        }
        let mut line: Vec<Span> = Vec::new();
        let mut width = 0.0;
        for (word, gap) in words_of(&row.spans) {
            let text = match &word {
                Span::Words(text) | Span::Link(text) => text.clone(),
                Span::Pulldown => String::new(),
            };
            let spaced = if gap && !line.is_empty() {
                format!(" {text}")
            } else {
                text.to_owned()
            };
            let added = measure_cached(&spaced, TEXT).width;
            if !line.is_empty() && width + added > text_width {
                lines.push((false, std::mem::take(&mut line)));
                width = 0.0;
                push_word(&mut line, word, false);
                width += measure_cached(&text, TEXT).width;
            } else {
                push_word(&mut line, word, gap);
                width += added;
            }
        }
        if !line.is_empty() {
            lines.push((false, line));
        }
    }
    lines
}

/// A row's words one by one, each with whether a space came before it.
fn words_of(spans: &[Span]) -> Vec<(Span, bool)> {
    let mut words = Vec::new();
    let mut gap = false;
    for span in spans {
        match span {
            Span::Words(text) | Span::Link(text) => {
                let link = matches!(span, Span::Link(_));
                gap |= text.starts_with(char::is_whitespace);
                for word in text.split_whitespace() {
                    let word = if link {
                        Span::Link(word.to_owned())
                    } else {
                        Span::Words(word.to_owned())
                    };
                    words.push((word, gap));
                    gap = true;
                }
                gap = text.ends_with(char::is_whitespace);
            }
            Span::Pulldown => {
                words.push((Span::Pulldown, gap));
                gap = false;
            }
        }
    }
    words
}

/// Adds a word to a line, joining it to a last span of the same kind.
fn push_word(line: &mut Vec<Span>, word: Span, gap: bool) {
    let space = if gap && !line.is_empty() { " " } else { "" };
    match (line.last_mut(), word) {
        (Some(Span::Words(before)), Span::Words(after)) => {
            before.push_str(space);
            before.push_str(&after);
        }
        (Some(Span::Link(before)), Span::Link(after)) => {
            before.push_str(space);
            before.push_str(&after);
        }
        (_, Span::Words(after)) => line.push(Span::Words(format!("{space}{after}"))),
        (Some(Span::Words(before)), word) => {
            before.push_str(space);
            line.push(word);
        }
        (_, word) => line.push(word),
    }
}

impl AdvisorPopup<'_> {
    /// Draws the popup and returns its hit boxes: `pick` a choice, `accept`
    /// the O, `toggle` the pull-down and `choose` one of its options.
    pub(in crate::client) fn draw(
        &self,
        assets: &Assets,
        pick: impl Fn(usize) -> UiAction,
        accept: UiAction,
        toggle: UiAction,
        choose: impl Fn(usize) -> UiAction,
    ) -> Vec<(Rect, UiAction)> {
        self.draw_with_placement(
            assets,
            PopupPlacement::default(),
            pick,
            accept,
            toggle,
            choose,
        )
    }

    pub(in crate::client) fn draw_with_placement(
        &self,
        assets: &Assets,
        placement: PopupPlacement,
        pick: impl Fn(usize) -> UiAction,
        accept: UiAction,
        toggle: UiAction,
        choose: impl Fn(usize) -> UiAction,
    ) -> Vec<(Rect, UiAction)> {
        let (menu, heads) = (&assets.menu, assets.advisor_heads());
        let combo = &assets.city_screen.combo;
        let width = placement.width().min(screen_width().max(160.0));
        let lines = lines_in(self.rows, (width - 40.0).max(80.0));
        let text_top = 58.0;
        let choices_top = text_top + lines.len() as f32 * LINE + 6.0;
        // A long choice wraps onto further lines under its orb.
        let labels: Vec<Vec<String>> = self
            .labels
            .iter()
            .map(|label| wrap_choice(label, (width - 24.0 - 32.0 - 8.0).max(60.0)))
            .collect();
        let choice_height =
            |lines: &[String]| CHOICE + (lines.len().max(1) - 1) as f32 * CHOICE_LINE;
        let content_height =
            choices_top + labels.iter().map(|l| choice_height(l)).sum::<f32>() + 34.0;
        let head = vec2(149.0, 110.0);
        let panel = placement.panel_rect(content_height, screen_width(), screen_height());
        let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
        let mut actions = vec![(screen, UiAction::BlockMapClick)];
        heads.draw(
            self.advisor,
            self.era,
            self.mood,
            vec2(panel.right() - head.x - 6.0, panel.y - head.y),
        );
        menu.frame(panel);
        border(panel);
        centred(
            self.advisor.title(),
            vec2(panel.center().x, panel.y + 32.0),
            22,
            INK,
        );

        let mut pulldown_box = None;
        for (index, (centred_line, spans)) in lines.iter().enumerate() {
            let baseline = panel.y + text_top + index as f32 * LINE;
            let width: f32 = spans
                .iter()
                .map(|span| span_width(span, self.pulldown.as_ref()))
                .sum();
            let mut at = if *centred_line {
                (panel.center().x - width / 2.0).floor()
            } else {
                panel.x + 20.0
            };
            for span in spans {
                let span_w = span_width(span, self.pulldown.as_ref());
                match span {
                    Span::Words(words) => {
                        draw_text(words, at, baseline, f32::from(TEXT), INK);
                    }
                    Span::Link(link) => {
                        draw_text(link, at, baseline, f32::from(TEXT), LINK);
                        draw_line(at, baseline + 2.0, at + span_w, baseline + 2.0, 1.0, LINK);
                    }
                    Span::Pulldown => {
                        if let Some(pulldown) = &self.pulldown {
                            let field = Rect::new(at, baseline - 17.0, span_w, COMBO_HEIGHT);
                            let shown = pulldown.options.get(pulldown.picked);
                            combo.draw(field, shown.map_or("", String::as_str));
                            actions.push((field, toggle.clone()));
                            pulldown_box = Some(field);
                        }
                    }
                }
                at += span_w;
            }
        }

        let mut top = panel.y + choices_top;
        for (index, lines) in labels.iter().enumerate() {
            let row = Rect::new(
                panel.x + 12.0,
                top,
                panel.w - 24.0,
                choice_height(lines) - 2.0,
            );
            top += choice_height(lines);
            menu.orb(
                vec2(row.x + 14.0, row.y + (CHOICE - 2.0) / 2.0),
                index == self.picked,
            );
            let color = if index == self.picked { LINK } else { INK };
            for (line_index, line) in lines.iter().enumerate() {
                let baseline = row.y + 18.0 + line_index as f32 * CHOICE_LINE;
                draw_text(line, row.x + 32.0, baseline, 17.0, color);
            }
            actions.push((row, choosing(index, pick(index), accept.clone())));
        }
        menu.ok_cancel(panel, accept, None, &mut actions);

        if let (Some(pulldown), Some(field)) = (&self.pulldown, pulldown_box)
            && pulldown.open
        {
            // A click anywhere else closes the list.
            actions.push((screen, toggle));
            draw_open_list(pulldown, field, choose, &mut actions);
        }
        actions
    }
}

/// The open list under the combo box, `PULLDOWN_ROWS` at a time, as the city
/// governor's lists open; above it when there is no room below.
fn draw_open_list(
    pulldown: &Pulldown,
    field: Rect,
    choose: impl Fn(usize) -> UiAction,
    actions: &mut Vec<(Rect, UiAction)>,
) {
    let shown = pulldown.options.len().min(PULLDOWN_ROWS);
    let first = pulldown
        .first
        .min(pulldown.options.len().saturating_sub(shown));
    let height = shown as f32 * COMBO_ROW;
    let y = if field.bottom() + height > screen_height() {
        (field.y - height).max(0.0)
    } else {
        field.bottom()
    };
    let list = Rect::new(field.x, y, field.w, height);
    combo_edge(list);
    actions.push((list, UiAction::BlockMapClick));
    for (row, index) in (first..first + shown).enumerate() {
        let hit = Rect::new(list.x, list.y + row as f32 * COMBO_ROW, list.w, COMBO_ROW);
        combo_row(hit, &pulldown.options[index], index == pulldown.picked);
        actions.push((hit, choose(index)));
    }
    if pulldown.options.len() > shown {
        // A thin bar says where in the list the window is.
        let thumb = height * shown as f32 / pulldown.options.len() as f32;
        let top = height * first as f32 / pulldown.options.len() as f32;
        draw_rectangle(list.right() - 4.0, list.y + top, 3.0, thumb, SHADE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Span {
        Span::Words(text.to_owned())
    }

    #[test]
    fn a_double_caret_centres_a_line_and_a_leading_one_does_not() {
        let text = "^$RULER_TITLE0, our $WISEMEN1 have learned the secret of \
                    ^^$LINK0. ^What shall we explore now? ^^$DROPLINK0.";
        let values = [("$RULER_TITLE0", "Sire"), ("$WISEMEN1", "Mystics")];
        assert_eq!(
            rows(text, &values, "Pottery"),
            [
                Row {
                    centred: false,
                    spans: vec![words("Sire, our Mystics have learned the secret of")]
                },
                Row {
                    centred: true,
                    spans: vec![Span::Link("Pottery".to_owned()), words(".")]
                },
                Row {
                    centred: false,
                    spans: vec![words("What shall we explore now?")]
                },
                Row {
                    centred: true,
                    spans: vec![Span::Pulldown, words(".")]
                },
            ]
        );
    }

    #[test]
    fn named_links_show_their_words_and_brackets_go() {
        let text = "[$CITY0] has $LINK<disease=GCON_Disease> and $5 left.";
        assert_eq!(
            rows(text, &[("$CITY0", "Veii")], ""),
            [Row {
                centred: false,
                spans: vec![
                    words("Veii has "),
                    Span::Link("disease".to_owned()),
                    words(" and $5 left."),
                ]
            }]
        );
    }

    #[test]
    fn words_rejoin_around_links_with_their_spaces() {
        let spans = [
            words("The people are dying of "),
            Span::Link("black plague".to_owned()),
            words(", sire."),
        ];
        let mut line = Vec::new();
        for (word, gap) in words_of(&spans) {
            push_word(&mut line, word, gap);
        }
        assert_eq!(
            line,
            [
                words("The people are dying of "),
                Span::Link("black plague".to_owned()),
                words(", sire."),
            ]
        );
    }

    #[test]
    fn the_advisor_comes_from_the_popup_or_the_fallback() {
        let popup = Popup {
            speaker: Some(Speaker {
                advisor: "Military".to_owned(),
                mood: 2,
            }),
            ..Popup::default()
        };
        assert_eq!(
            speaker_of(Some(&popup), Advisor::Domestic),
            (Advisor::Military, 2)
        );
        assert_eq!(
            speaker_of(None, Advisor::Science),
            (Advisor::Science, HAPPY)
        );
    }
}
