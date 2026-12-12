//! The pieces every screen is built from: text, Civ III's pictures, buttons,
//! scrollbar and popups. Screens draw with these rather than their own copies.
//! The popup parchment, round button and O/X live on `MenuArt`.
//! All text bounds use measured pixels, including Unicode names.
use super::asset_error::{AssetError, AssetResult};
use super::main_menu::MenuArt;
use super::media::MediaResolver;
use super::{
    Color, DrawTextureParams, FilterMode, Image, MouseButton, Rect, TextDimensions, Texture2D,
    UiAction, Vec2, WHITE, draw_rectangle, draw_rectangle_lines, draw_text, draw_texture_ex, font,
    is_mouse_button_down, mouse_position, screen_dpi_scale, screen_height, screen_width, vec2,
};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
pub(super) const UI_PAD: f32 = 18.0;
/// Native size of Civ III's full-screen artwork (1024×768).
pub(super) const SCREEN_SIZE: Vec2 = Vec2::new(1024.0, 768.0);

/// Top-left of a fixed 1024×768 Civ III screen centered inside the window.
pub(super) fn screen_origin() -> Vec2 {
    ((vec2(screen_width(), screen_height()) - SCREEN_SIZE) * 0.5).floor()
}

/// Upper bound on cached strings; reaching it simply restarts the cache.
const TEXT_CACHE_LIMIT: usize = 4096;

#[derive(Default)]
struct TextMetricsCache {
    /// Screen size and DPI scale the metrics were measured at.
    surface: (f32, f32, f32),
    by_size: std::collections::HashMap<u16, std::collections::HashMap<String, TextDimensions>>,
    entries: usize,
}

thread_local! {
    static TEXT_METRICS: std::cell::RefCell<TextMetricsCache> = Default::default();
}

/// `measure_text` with the UI font and unit scale, memoized by (text, size).
/// The cache is cleared when the window size or DPI scale changes.
pub(super) fn measure_cached(text: &str, size: u16) -> TextDimensions {
    let surface = (screen_width(), screen_height(), screen_dpi_scale());
    TEXT_METRICS.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.surface != surface || cache.entries >= TEXT_CACHE_LIMIT {
            cache.by_size.clear();
            cache.entries = 0;
            cache.surface = surface;
        }
        if let Some(found) = cache.by_size.get(&size).and_then(|m| m.get(text)) {
            return *found;
        }
        let measured = font::measure_text_ui(text, size);
        cache
            .by_size
            .entry(size)
            .or_default()
            .insert(text.to_owned(), measured);
        cache.entries += 1;
        measured
    })
}

/// Reads cached metrics if present, or measures directly without inserting into
/// `TEXT_METRICS`. Used for transient binary-search / word-wrap probes so
/// temporary strings never evict hot UI labels.
fn measure_probe(text: &str, size: u16) -> TextDimensions {
    let surface = (screen_width(), screen_height(), screen_dpi_scale());
    let cached = TEXT_METRICS.with(|cell| {
        let cache = cell.borrow();
        if cache.surface == surface {
            cache.by_size.get(&size).and_then(|m| m.get(text)).copied()
        } else {
            None
        }
    });
    cached.unwrap_or_else(|| font::measure_text_ui(text, size))
}

pub(super) fn fit_text<'a>(text: &'a str, size: f32, width: f32) -> Cow<'a, str> {
    let font_size = size as u16;
    if measure_cached(text, font_size).width <= width {
        return Cow::Borrowed(text);
    }
    if width < measure_cached("...", font_size).width {
        return Cow::Borrowed("");
    }
    let boundaries: Vec<usize> = text.char_indices().map(|(idx, _)| idx).collect();
    let mut probe = String::with_capacity(text.len() + 3);
    let (mut lo, mut hi) = (0, boundaries.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let end = boundaries.get(mid).copied().unwrap_or(text.len());
        probe.clear();
        probe.push_str(&text[..end]);
        probe.push_str("...");
        if measure_probe(&probe, font_size).width <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let end = boundaries.get(lo).copied().unwrap_or(text.len());
    probe.clear();
    probe.push_str(&text[..end]);
    probe.push_str("...");
    Cow::Owned(probe)
}
pub(super) fn text_in(text: &str, x: f32, y: f32, size: f32, width: f32, color: Color) {
    draw_text(fit_text(text, size, width), x, y, size, color);
}
pub(super) fn panel_frame(panel: Rect) {
    draw_rectangle(
        panel.x,
        panel.y,
        panel.w,
        panel.h,
        Color::from_rgba(42, 44, 40, 255),
    );
    draw_rectangle_lines(
        panel.x,
        panel.y,
        panel.w,
        panel.h,
        2.0,
        Color::from_rgba(206, 165, 72, 255),
    );
}
pub(super) fn panel_close_rect(panel: Rect) -> Rect {
    Rect::new(panel.right() - 45.0, panel.y + 12.0, 32.0, 26.0)
}
/// Prose stays inside a modal and leaves room for its header controls.
pub(super) fn panel_text(panel: Rect) -> impl Fn(&str, f32, f32, f32, Color) {
    move |text, x, y, size, color| {
        let right = if y < panel.y + 40.0 {
            panel.right() - 108.0
        } else {
            panel.right() - UI_PAD
        };
        text_in(text, x, y, size, right - x, color);
    }
}

thread_local! {
    static REVIEW_POINTER: std::cell::Cell<Option<Vec2>> = const { std::cell::Cell::new(None) };
}
pub(super) fn ui_pointer() -> Vec2 {
    REVIEW_POINTER
        .with(|pointer| pointer.get())
        .unwrap_or_else(|| {
            let (x, y) = mouse_position();
            vec2(x, y)
        })
}
#[cfg(any(test, feature = "ui-review"))]
pub(crate) fn set_review_pointer(pointer: Option<Vec2>) {
    REVIEW_POINTER.with(|value| value.set(pointer));
}

/// Text on Civ III's parchment.
pub(super) const INK: Color = Color::new(0.17, 0.11, 0.05, 1.0);
/// Near-black text for the busier backgrounds.
pub(super) const DARK_INK: Color = Color::new(0.1, 0.08, 0.05, 1.0);
/// The palette entries Civ III leaves see-through.
pub(super) const KEYS: [u8; 2] = [254, 255];

/// A Civ III picture's pixels, with `keys` made transparent.
pub(super) fn pcx_image(path: &Path, keys: &[u8]) -> AssetResult<Image> {
    let bytes = std::fs::read(path).map_err(|error| AssetError::io("read asset", path, error))?;
    super::tileset::decode_pcx(&bytes, keys).map_err(|error| AssetError::decode(path, error))
}

/// A picture ready to draw pixel for pixel.
pub(super) fn upload(image: &Image) -> Texture2D {
    let texture = Texture2D::from_image(image);
    texture.set_filter(FilterMode::Nearest);
    texture
}

/// The texture of a picture file. Screens that share a file share one texture.
pub(super) fn pcx_texture(path: &Path, keys: &[u8]) -> AssetResult<Texture2D> {
    type Loaded = HashMap<(PathBuf, Vec<u8>), Texture2D>;
    thread_local!(static LOADED: RefCell<Loaded> = RefCell::default());
    let key = (path.to_owned(), keys.to_vec());
    if let Some(texture) = LOADED.with_borrow(|loaded| loaded.get(&key).cloned()) {
        return Ok(texture);
    }
    let texture = upload(&pcx_image(path, keys)?);
    LOADED.with_borrow_mut(|loaded| loaded.insert(key, texture.clone()));
    Ok(texture)
}

/// `Art/<name>.pcx` with its see-through entries.
pub(super) fn art(media: &MediaResolver, name: &str) -> AssetResult<Texture2D> {
    art_keyed(media, name, &KEYS)
}

/// `Art/<name>.pcx` with `keys` see-through; none draws it whole.
pub(super) fn art_keyed(media: &MediaResolver, name: &str, keys: &[u8]) -> AssetResult<Texture2D> {
    pcx_texture(&media.resolve(&format!("Art/{name}.pcx"))?, keys)
}

/// The corner button that leaves an advisor screen, for [`exit_box`].
pub(super) fn exit_art(media: &MediaResolver) -> AssetResult<Texture2D> {
    art(media, "exitBox-backgroundStates")
}

/// The arrows and thumb that lists and settings step through.
pub(super) fn scroll_art(media: &MediaResolver) -> AssetResult<Texture2D> {
    art(media, "scroll")
}

/// The advisor's speech bubble, for [`speech_bubble`].
pub(super) fn speech_art(media: &MediaResolver) -> AssetResult<Texture2D> {
    art(media, "Advisors/dialogbox")
}

/// An advisor's head in the era's dress, wearing one of the sheet's moods.
pub(super) fn advisor_head(sheet: &Texture2D, era: usize, mood: usize, at: Vec2) {
    sprite(
        sheet,
        Rect::new(
            1.0 + mood as f32 * 150.0,
            era as f32 * 150.0 + 40.0,
            149.0,
            110.0,
        ),
        at,
    );
}

/// What an advisor says: a bubble `height` tall at `at`, each of `sentences`
/// wrapped inside it with its lines `step` apart.
pub(super) fn speech_bubble(
    bubble: &Texture2D,
    at: Vec2,
    height: f32,
    sentences: &[&str],
    step: f32,
) {
    draw_texture_ex(
        bubble,
        at.x,
        at.y,
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(0.0, 0.0, 207.0, 132.0)),
            dest_size: Some(vec2(207.0, height)),
            ..Default::default()
        },
    );
    // A long remark steps down a size, so that it stays in the bubble.
    let fits = |size: u16, step: f32| {
        let lines: Vec<String> = sentences
            .iter()
            .flat_map(|text| wrap(text, size, 185.0))
            .collect();
        (22.0 + (lines.len() as f32 - 1.0) * step + 6.0 <= height).then_some(lines)
    };
    let (size, step, lines) = fits(15, step)
        .map(|lines| (15_u16, step, lines))
        .or_else(|| fits(13, 14.0).map(|lines| (13, 14.0, lines)))
        .unwrap_or_else(|| {
            let lines = sentences
                .iter()
                .flat_map(|text| wrap(text, 12, 185.0))
                .collect();
            (12, 13.0, lines)
        });
    for (row, line) in lines.iter().enumerate() {
        let y = at.y + 22.0 + row as f32 * step;
        draw_text(line, at.x + 11.0, y, f32::from(size), INK);
    }
}

/// A 19 pixel arrow from the scroll sheet: `rest` is its place there and
/// `lit` the step to its pointed-at copy.
pub(super) fn arrow_button(
    sheet: &Texture2D,
    at: Vec2,
    rest: Vec2,
    lit: Vec2,
    action: UiAction,
    actions: &mut Vec<(Rect, UiAction)>,
) {
    let button = Rect::new(at.x, at.y, 19.0, 19.0);
    let from = if button.contains(ui_pointer()) {
        rest + lit
    } else {
        rest
    };
    sprite(sheet, Rect::new(from.x, from.y, 19.0, 19.0), at);
    actions.push((button, action));
}

/// A three-state button's look: 0 at rest, 1 pointed at, 2 pressed.
pub(super) fn button_state(button: Rect) -> usize {
    match button.contains(ui_pointer()) {
        true if is_mouse_button_down(MouseButton::Left) => 2,
        true => 1,
        false => 0,
    }
}

/// Civ III's combo boxes, as the city governor draws them: the field from
/// `interface/comboTopBar.pcx` with the arrow of `interface/comboButtons.pcx`,
/// and a cream list that lights up under the pointer.
const COMBO_LIST: Color = Color::new(1.0, 0.96, 0.86, 1.0);
const COMBO_LIT: Color = Color::new(0.98, 0.76, 0.43, 1.0);
/// The height of a closed combo box (its art's) and of each row of its list.
pub(super) const COMBO_HEIGHT: f32 = 24.0;
pub(super) const COMBO_ROW: f32 = 19.0;
/// Room the arrow takes at the right of a combo box.
pub(super) const COMBO_ARROW: f32 = 23.0;
/// The size of a combo box's words; its list's rows are one smaller.
const COMBO_TEXT: u16 = 16;
/// `comboTopBar.pcx` holds three 84 pixel pieces between magenta guide
/// columns: the bevelled left end, a plain middle and the bevelled right end.
const COMBO_PIECE: f32 = 84.0;
const COMBO_PIECES: [f32; 3] = [1.0, 86.0, 171.0];

/// The art of Civ III's combo boxes.
pub(in crate::client) struct ComboArt {
    bar: Texture2D,
    arrows: Texture2D,
}

impl ComboArt {
    pub(super) fn load(media: &MediaResolver) -> AssetResult<Self> {
        Ok(Self {
            bar: art(media, "interface/comboTopBar")?,
            arrows: art(media, "interface/comboButtons")?,
        })
    }

    /// The bar's ends at their own size and its middle stretched between
    /// them, so a box of any width keeps its bevelled edges.
    fn field(&self, hit: Rect) {
        let end = (hit.w / 2.0).min(COMBO_PIECE).floor();
        let piece = |left: f32, width: f32, at: f32, wide: f32| {
            draw_texture_ex(
                &self.bar,
                at,
                hit.y,
                WHITE,
                DrawTextureParams {
                    source: Some(Rect::new(left, 0.0, width, COMBO_HEIGHT)),
                    dest_size: Some(vec2(wide, hit.h)),
                    ..Default::default()
                },
            );
        };
        piece(COMBO_PIECES[0], end, hit.x, end);
        let middle = hit.w - end * 2.0;
        if middle > 0.0 {
            piece(COMBO_PIECES[1], COMBO_PIECE, hit.x + end, middle);
        }
        let right = COMBO_PIECES[2] + COMBO_PIECE - end;
        piece(right, end, hit.right() - end, end);
    }

    /// A closed combo box over `hit`: `shown` centred beside the arrow,
    /// which turns yellow under the pointer.
    pub(super) fn draw(&self, hit: Rect, shown: &str) {
        self.draw_sized(hit, shown, COMBO_TEXT);
    }

    /// The same with its words at `size`, for a screen whose own words are
    /// smaller.
    pub(super) fn draw_sized(&self, hit: Rect, shown: &str, size: u16) {
        self.field(hit);
        let room = hit.w - COMBO_ARROW - 6.0;
        let shown = fit_text(shown, f32::from(size), room);
        // 17 below the top at the usual size, rising half a pixel a size.
        let baseline = hit.y + 17.0 - f32::from(COMBO_TEXT - size) / 2.0;
        let centre = vec2(hit.x + (hit.w - COMBO_ARROW) / 2.0, baseline);
        centred(&shown, centre, size, DARK_INK);
        let column = if hit.contains(ui_pointer()) {
            21.0
        } else {
            1.0
        };
        let top = hit.y + ((hit.h - 20.0) / 2.0).floor();
        sprite(
            &self.arrows,
            Rect::new(column, 1.0, 19.0, 20.0),
            vec2(hit.right() - 22.0, top),
        );
    }
}

/// The thin dark edge round an open combo list, so it stands off what it
/// covers. Drawn before the list's rows.
pub(super) fn combo_edge(list: Rect) {
    // A thin edge just outside the rows, which cover the list's own area.
    let edge = Color::new(0.35, 0.33, 0.27, 1.0);
    draw_rectangle_lines(list.x - 1.0, list.y, list.w + 2.0, list.h + 1.0, 1.0, edge);
}

/// One row of an open combo list, lit under the pointer or when `picked`.
pub(super) fn combo_row(hit: Rect, label: &str, picked: bool) {
    combo_row_sized(hit, label, picked, COMBO_TEXT - 1);
}

/// The same with its words at `size`.
pub(super) fn combo_row_sized(hit: Rect, label: &str, picked: bool, size: u16) {
    let lit = picked || hit.contains(ui_pointer());
    let fill = if lit { COMBO_LIT } else { COMBO_LIST };
    draw_rectangle(hit.x, hit.y, hit.w, hit.h, fill);
    let size_f = f32::from(size);
    let label = fit_text(label, size_f, hit.w - 4.0);
    // 15 below the row's top at the usual size, as for the field above.
    let baseline = hit.y + 15.0 - f32::from(COMBO_TEXT - 1 - size) / 2.0;
    draw_text(&label, hit.x + 2.0, baseline, size_f, DARK_INK);
}

/// A popup's text and choices are laid out by these.
const POPUP_WIDTH: f32 = 440.0;
const POPUP_LINE: f32 = 19.0;
const CHOICE_ROW: f32 = 34.0;

/// The width a popup's text has to wrap to.
pub(super) const POPUP_TEXT_WIDTH: f32 = POPUP_WIDTH - 24.0;

/// A parchment of this size in the middle of the window, and the actions it
/// starts with: clicks on the map behind it are swallowed.
pub(super) fn popup_panel(menu: &MenuArt, size: Vec2) -> (Rect, Vec<(Rect, UiAction)>) {
    let at = ((vec2(screen_width(), screen_height()) - size) / 2.0).floor();
    let panel = Rect::new(at.x, at.y, size.x, size.y);
    menu.frame(panel);
    let screen = Rect::new(0.0, 0.0, screen_width(), screen_height());
    (panel, vec![(screen, UiAction::BlockMapClick)])
}

/// A popup's words, under its title.
pub(super) fn popup_text(panel: Rect, lines: &[String]) {
    for (index, line) in lines.iter().enumerate() {
        let y = panel.y + 56.0 + index as f32 * POPUP_LINE;
        draw_text(line, panel.x + 12.0, y, 16.0, INK);
    }
}

/// The height of a list of choices.
pub(super) fn choices_height(count: usize) -> f32 {
    count as f32 * CHOICE_ROW
}

/// Civ III's round buttons and labels, `top` below the panel's edge, with the
/// picked one boxed.
pub(super) fn choice_rows(
    menu: &MenuArt,
    panel: Rect,
    top: f32,
    labels: &[&str],
    picked: Option<usize>,
    action: impl Fn(usize) -> UiAction,
    actions: &mut Vec<(Rect, UiAction)>,
) {
    for (index, label) in labels.iter().enumerate() {
        let row = Rect::new(
            panel.x + 8.0,
            panel.y + top + choices_height(index),
            panel.w - 16.0,
            28.0,
        );
        menu.orb(vec2(row.x + 16.0, row.center().y), picked == Some(index));
        draw_text(label, row.x + 34.0, row.y + 19.0, 18.0, INK);
        if picked == Some(index) {
            dotted(Rect::new(row.x + 30.0, row.y, row.w - 30.0, row.h));
        }
        actions.push((row, action(index)));
    }
}

/// A choice row's click: it picks, and a double click also accepts.
pub(super) fn choosing(row: usize, pick: UiAction, accept: UiAction) -> UiAction {
    UiAction::Choice {
        row,
        pick: Box::new(pick),
        accept: Box::new(accept),
    }
}

/// The usual popup: a title, some lines, choices and the O.
pub(super) fn choice_popup(
    menu: &MenuArt,
    title: &str,
    lines: &[String],
    labels: &[&str],
    picked: usize,
    pick: impl Fn(usize) -> UiAction,
    accept: UiAction,
) -> Vec<(Rect, UiAction)> {
    let top = 50.0 + lines.len() as f32 * POPUP_LINE + 8.0;
    let height = top + choices_height(labels.len()) + 44.0;
    let (panel, mut actions) = popup_panel(menu, vec2(POPUP_WIDTH, height));
    centred(title, vec2(panel.center().x, panel.y + 30.0), 24, INK);
    popup_text(panel, lines);
    choice_rows(
        menu,
        panel,
        top,
        labels,
        Some(picked),
        |index| choosing(index, pick(index), accept.clone()),
        &mut actions,
    );
    menu.ok_cancel(panel, accept, None, &mut actions);
    actions
}

pub(super) fn sprite(texture: &Texture2D, source: Rect, at: Vec2) {
    draw_texture_ex(
        texture,
        at.x,
        at.y,
        WHITE,
        DrawTextureParams {
            source: Some(source),
            ..Default::default()
        },
    );
}

/// Civ III's close button in a 1024x768 screen's bottom right corner, from
/// `Art/exitBox-backgroundStates.pcx`: plain, pointed at and pressed.
pub(super) fn exit_box(
    states: &Texture2D,
    origin: Vec2,
    close: UiAction,
    actions: &mut Vec<(Rect, UiAction)>,
) {
    let exit = Rect::new(origin.x + 952.0, origin.y + 720.0, 72.0, 48.0);
    let column = match (
        exit.contains(ui_pointer()),
        is_mouse_button_down(MouseButton::Left),
    ) {
        (false, _) => 0.0,
        (true, false) => 72.0,
        (true, true) => 144.0,
    };
    sprite(states, Rect::new(column, 0.0, 72.0, 48.0), exit.point());
    actions.push((exit, close));
}

pub(super) fn centred(text: &str, at: Vec2, size: u16, color: Color) {
    let width = measure_cached(text, size).width;
    draw_text(
        text,
        (at.x - width * 0.5).floor(),
        at.y,
        f32::from(size),
        color,
    );
}

pub(super) fn wrap(text: &str, size: u16, width: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut probe = String::new();
    for word in text.split_whitespace() {
        if let Some(line) = lines.last_mut() {
            probe.clear();
            probe.push_str(line);
            probe.push(' ');
            probe.push_str(word);
            if measure_probe(&probe, size).width <= width {
                line.push(' ');
                line.push_str(word);
                continue;
            }
        }
        lines.push(word.to_owned());
    }
    lines
}

/// The dotted box around the chosen row.
pub(super) fn dotted(rect: Rect) {
    let mut x = rect.x;
    while x < rect.right() {
        for y in [rect.y, rect.bottom()] {
            draw_rectangle(x, y, 1.0, 1.0, INK);
        }
        x += 3.0;
    }
    let mut y = rect.y;
    while y < rect.bottom() {
        for x in [rect.x, rect.right()] {
            draw_rectangle(x, y, 1.0, 1.0, INK);
        }
        y += 3.0;
    }
}

/// The side of the scrollbar's arrows and thumb.
const ARROW: f32 = 10.0;

/// How far down its track the thumb sits.
fn thumb_offset(first: usize, count: usize, rows: usize, height: f32) -> f32 {
    let travel = height - 3.0 * ARROW;
    travel * first as f32 / count.saturating_sub(rows).max(1) as f32
}

/// Civ III's list scrollbar, for a list with more entries than rows. `list` is
/// the first row shown, the entries and the rows; `step` is what an arrow asks.
pub(super) fn vertical_scrollbar(
    sheet: &Texture2D,
    at: Vec2,
    height: f32,
    (first, count, rows): (usize, usize, usize),
    actions: &mut Vec<(Rect, UiAction)>,
    step: impl Fn(bool) -> UiAction,
) {
    if count <= rows {
        return;
    }
    let (x, top) = (at.x, at.y);
    let bottom = top + height - ARROW;
    // The track is tiled: stretching it turns its grain into stripes.
    let mut y = top + ARROW;
    while y < bottom {
        let height = (bottom - y).min(20.0);
        sprite(sheet, Rect::new(10.0, 139.0, ARROW, height), vec2(x, y));
        y += height;
    }
    draw_texture_ex(
        sheet,
        x,
        top + ARROW + thumb_offset(first, count, rows, height),
        WHITE,
        DrawTextureParams {
            source: Some(Rect::new(46.0, 139.0, 20.0, 20.0)),
            dest_size: Some(vec2(ARROW, ARROW)),
            ..Default::default()
        },
    );
    // The sheet holds the down arrows above the up arrows.
    for (y, source_y, up) in [(top, 15.0, true), (bottom, 2.0, false)] {
        let hit = Rect::new(x, y, ARROW, ARROW);
        let hover = hit.contains(Vec2::from(mouse_position()));
        let source_x = if hover { 131.0 } else { 118.0 };
        sprite(
            sheet,
            Rect::new(source_x, source_y, ARROW, ARROW),
            hit.point(),
        );
        actions.push((hit, step(up)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEIGHT: f32 = 300.0;

    #[test]
    fn the_thumb_runs_from_the_top_of_its_track_to_the_bottom() {
        assert_eq!(thumb_offset(0, 25, 21, HEIGHT), 0.0);
        let end = HEIGHT - 3.0 * ARROW;
        assert_eq!(thumb_offset(4, 25, 21, HEIGHT), end);
    }
}
