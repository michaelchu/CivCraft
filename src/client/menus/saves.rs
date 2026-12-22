//! The folder of saved games, and the popups that save into it and load from it.

use super::asset_error::AssetResult;
use super::main_menu::MenuArt;
use super::media::MediaResolver;
use super::script_text;
use super::{
    Color, KeyCode, Rect, UiAction, draw_line, draw_rectangle, draw_rectangle_lines, draw_text,
    get_char_pressed, is_key_pressed, measure_cached, mouse_wheel, vec2,
};
use crate::client::ui::{DARK_INK, centred, dotted, popup_panel, vertical_scrollbar};
use crate::sim::{ClientSimulation, SaveSummary};
use std::ops::Range;
use std::path::{Path, PathBuf};

pub(in crate::client) const SAVE_DIR: &str = "saves";
const NAMED: &str = "save";
const AUTOMATIC: &str = "autosave";
const AUTOSAVES_KEPT: usize = 5;
const NAME_LIMIT: usize = 60;
const ROWS: usize = 10;

pub(in crate::client) struct Entry {
    pub(in crate::client) name: String,
    path: PathBuf,
    modified: std::time::SystemTime,
}

/// Every saved game in `dir`, newest first.
pub(in crate::client) fn list(dir: &Path) -> Vec<Entry> {
    let Ok(files) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = files
        .flatten()
        .filter_map(|file| {
            let path = file.path();
            let kind = path.extension()?.to_str()?;
            if kind != NAMED && kind != AUTOMATIC {
                return None;
            }
            Some(Entry {
                name: path.file_stem()?.to_str()?.to_owned(),
                modified: file.metadata().ok()?.modified().ok()?,
                path,
            })
        })
        .collect();
    entries.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
    entries
}

pub(crate) fn has_saves() -> bool {
    let Ok(files) = std::fs::read_dir(Path::new(SAVE_DIR)) else {
        return false;
    };
    files.flatten().any(|file| {
        let path = file.path();
        matches!(
            path.extension().and_then(|ext| ext.to_str()),
            Some(NAMED | AUTOMATIC)
        ) && path.file_stem().and_then(|stem| stem.to_str()).is_some()
    })
}

/// Where the autosave of the turn in `year` goes.
pub(crate) fn autosave_path(year: &str) -> PathBuf {
    Path::new(SAVE_DIR).join(format!("Autosave {year}.{AUTOMATIC}"))
}

/// Removes all but the newest autosaves; named saves are never touched.
pub(crate) fn prune_autosaves(dir: &Path) {
    let old = list(dir)
        .into_iter()
        .filter(|entry| entry.path.extension().is_some_and(|kind| kind == AUTOMATIC))
        .skip(AUTOSAVES_KEPT);
    for entry in old {
        let _ = std::fs::remove_file(entry.path);
    }
}

/// A typed name as a file name: nothing that could lead out of the folder.
fn clean(name: &str) -> String {
    name.chars()
        .filter(|&key| !key.is_control() && !"/\\:*?\"<>|".contains(key))
        .collect::<String>()
        .trim()
        .trim_start_matches('.')
        .chars()
        .take(NAME_LIMIT)
        .collect()
}

enum Page {
    Save {
        name: String,
        /// The offered name is replaced by the first key typed.
        offered: bool,
        replacing: bool,
    },
    Load,
    /// The picked save and what it holds. Only the summary is kept: the
    /// campaign itself is read when the player confirms.
    Details(PathBuf, SaveSummary),
}

/// What the dialog asks of whoever is showing it.
pub(in crate::client) enum Outcome {
    Stay,
    Close,
    Save(PathBuf),
    Load(Box<ClientSimulation>),
}

pub(in crate::client) struct SaveDialog {
    dir: PathBuf,
    page: Page,
    entries: Vec<Entry>,
    picked: usize,
    first: usize,
    trouble: String,
    /// Set until the keys that opened the dialog have been thrown away.
    fresh: bool,
}

impl SaveDialog {
    fn new(dir: &Path, page: Page) -> Self {
        Self {
            dir: dir.to_owned(),
            page,
            entries: list(dir),
            picked: 0,
            first: 0,
            trouble: String::new(),
            fresh: true,
        }
    }

    pub(in crate::client) fn saving(dir: &Path, offered: String) -> Self {
        let page = Page::Save {
            name: clean(&offered),
            offered: true,
            replacing: false,
        };
        Self::new(dir, page)
    }

    pub(in crate::client) fn loading(dir: &Path) -> Self {
        Self::new(dir, Page::Load)
    }

    pub(in crate::client) fn type_char(&mut self, key: char) {
        if let Page::Save {
            name,
            offered,
            replacing,
        } = &mut self.page
        {
            if key.is_control() {
                return;
            }
            if std::mem::take(offered) {
                name.clear();
            }
            if name.chars().count() < NAME_LIMIT {
                name.push(key);
            }
            *replacing = false;
        }
    }

    pub(in crate::client) fn backspace(&mut self) {
        if let Page::Save {
            name,
            offered,
            replacing,
        } = &mut self.page
        {
            if std::mem::take(offered) {
                name.clear();
            } else {
                name.pop();
            }
            *replacing = false;
        }
    }

    #[cfg(test)]
    fn replacing(&self) -> bool {
        matches!(
            self.page,
            Page::Save {
                replacing: true,
                ..
            }
        )
    }

    #[cfg(test)]
    fn trouble(&self) -> &str {
        &self.trouble
    }

    pub(in crate::client) fn visible(&self) -> Range<usize> {
        self.first..self.entries.len().min(self.first + ROWS)
    }

    pub(in crate::client) fn pick(&mut self, index: usize) {
        self.picked = index.min(self.entries.len().saturating_sub(1));
        self.first = self
            .first
            .clamp((self.picked + 1).saturating_sub(ROWS), self.picked);
        self.trouble.clear();
    }

    pub(in crate::client) fn step(&mut self, by: i32) {
        self.pick(self.picked.saturating_add_signed(by as isize));
    }

    /// Moves the list under its scrollbar; the pick stays on screen.
    pub(in crate::client) fn scroll(&mut self, by: i32) {
        let last = self.entries.len().saturating_sub(ROWS);
        self.first = self.first.saturating_add_signed(by as isize).min(last);
        let bottom = self.visible().end.saturating_sub(1);
        self.picked = self.picked.clamp(self.first, bottom.max(self.first));
        self.trouble.clear();
    }

    /// The O button, or Enter.
    pub(in crate::client) fn accept(&mut self) -> Outcome {
        match &mut self.page {
            Page::Save {
                name,
                offered: _,
                replacing,
            } => {
                let name = clean(name);
                if name.is_empty() {
                    return Outcome::Stay;
                }
                let path = self.dir.join(format!("{name}.{NAMED}"));
                if path.exists() && !*replacing {
                    *replacing = true;
                    return Outcome::Stay;
                }
                Outcome::Save(path)
            }
            Page::Load => {
                let Some(entry) = self.entries.get(self.picked) else {
                    return Outcome::Close;
                };
                match ClientSimulation::load_save_summary(&entry.path, civcraft_agents::AGENTS) {
                    Ok(summary) => self.page = Page::Details(entry.path.clone(), summary),
                    Err(error) => {
                        self.trouble = format!("Could not load {}. {error}", entry.name);
                    }
                }
                Outcome::Stay
            }
            Page::Details(..) => match std::mem::replace(&mut self.page, Page::Load) {
                Page::Details(path, _) => {
                    match ClientSimulation::load_campaign(&path, civcraft_agents::AGENTS) {
                        Ok(game) => Outcome::Load(Box::new(game)),
                        // The file changed or vanished after it was described.
                        Err(error) => {
                            let name = path.file_stem().unwrap_or_default().to_string_lossy();
                            self.trouble = format!("Could not load {name}. {error}");
                            Outcome::Stay
                        }
                    }
                }
                _ => Outcome::Stay,
            },
        }
    }

    /// The X button, or Escape: back one step.
    pub(in crate::client) fn cancel(&mut self) -> Outcome {
        match &mut self.page {
            Page::Save { replacing, .. } if *replacing => *replacing = false,
            Page::Details(..) => self.page = Page::Load,
            _ => return Outcome::Close,
        }
        Outcome::Stay
    }

    pub(in crate::client) fn apply(&mut self, action: UiAction) -> Outcome {
        match action {
            UiAction::SavesPick(index) => self.pick(index),
            UiAction::SavesStep(by) => self.step(by),
            UiAction::SavesScroll(by) => self.scroll(by),
            UiAction::SavesAccept => return self.accept(),
            UiAction::SavesCancel => return self.cancel(),
            _ => {}
        }
        Outcome::Stay
    }

    /// This frame's typing and keys, as the dialog's action if they ask one.
    pub(in crate::client) fn read_keys(&mut self) -> Option<UiAction> {
        if std::mem::take(&mut self.fresh) {
            while get_char_pressed().is_some() {}
            return None;
        }
        while let Some(key) = get_char_pressed() {
            self.type_char(key);
        }
        if is_key_pressed(KeyCode::Backspace) {
            self.backspace();
        }
        const KEYS: [(KeyCode, UiAction); 4] = [
            (KeyCode::Up, UiAction::SavesStep(-1)),
            (KeyCode::Down, UiAction::SavesStep(1)),
            (KeyCode::Enter, UiAction::SavesAccept),
            (KeyCode::Escape, UiAction::SavesCancel),
        ];
        let wheel = mouse_wheel().1;
        if wheel != 0.0 {
            Some(UiAction::SavesScroll(if wheel > 0.0 { -1 } else { 1 }))
        } else {
            KEYS.iter()
                .find(|(key, _)| is_key_pressed(*key))
                .map(|(_, action)| action.clone())
        }
    }

    pub(in crate::client) fn draw(&self, art: &MenuArt) -> Vec<(Rect, UiAction)> {
        let rows = self.visible().len().max(1);
        let height = match &self.page {
            Page::Save { .. } => 150.0,
            Page::Load => 100.0 + rows as f32 * ROW,
            Page::Details(..) => 180.0,
        };
        let (panel, mut actions) = popup_panel(art, vec2(WIDTH, height));
        let words = &art.saves;
        let caption = match self.page {
            Page::Save { .. } => &words.save,
            Page::Load => &words.load,
            Page::Details(..) => &words.saved,
        };
        centred(
            caption,
            vec2(panel.center().x, panel.y + 30.0),
            24,
            DARK_INK,
        );
        let left = panel.x + 14.0;
        let line = |words: &str, y: f32| draw_text(words, left, panel.y + y, 17.0, DARK_INK);
        match &self.page {
            Page::Save {
                name,
                offered,
                replacing,
            } => {
                let field = Rect::new(left, panel.y + 48.0, WIDTH - 28.0, 28.0);
                draw_rectangle(field.x, field.y, field.w, field.h, FIELD);
                draw_rectangle_lines(field.x, field.y, field.w, field.h, 1.0, DARK_INK);
                let shown = fitted(name, field.w - 16.0);
                let width = measure_cached(&shown, 18).width;
                if *offered {
                    draw_rectangle(field.x + 5.0, field.y + 5.0, width + 6.0, 18.0, PICKED);
                }
                draw_text(&shown, field.x + 8.0, field.y + 20.0, 18.0, DARK_INK);
                if !*offered {
                    let caret = field.x + 10.0 + width;
                    draw_line(caret, field.y + 6.0, caret, field.y + 22.0, 1.0, DARK_INK);
                }
                if *replacing {
                    line("That game exists already. O replaces it.", 100.0);
                }
            }
            Page::Load => {
                if self.entries.is_empty() {
                    line("There are no saved games.", 62.0);
                }
                for (place, index) in self.visible().enumerate() {
                    let row = Rect::new(
                        panel.x + 8.0,
                        panel.y + 44.0 + place as f32 * ROW,
                        WIDTH - 36.0,
                        ROW - 2.0,
                    );
                    let name = fitted(&self.entries[index].name, row.w - 12.0);
                    draw_text(&name, row.x + 8.0, row.y + 18.0, 18.0, DARK_INK);
                    if index == self.picked {
                        dotted(row);
                    }
                    actions.push((row, UiAction::SavesPick(index)));
                }
                vertical_scrollbar(
                    art.scroll_sheet(),
                    vec2(panel.right() - 22.0, panel.y + 44.0),
                    rows as f32 * ROW - 2.0,
                    (self.first, self.entries.len(), ROWS),
                    &mut actions,
                    |up| UiAction::SavesScroll(if up { -1 } else { 1 }),
                );
                let foot = fitted(&self.trouble, WIDTH - 90.0);
                line(&foot, height - 18.0);
            }
            Page::Details(_, summary) => {
                for (index, words) in words.describe(summary).iter().enumerate() {
                    let y = panel.y + 70.0 + index as f32 * 28.0;
                    centred(words, vec2(panel.center().x, y), 18, DARK_INK);
                }
            }
        }
        art.ok_cancel(
            panel,
            UiAction::SavesAccept,
            Some(UiAction::SavesCancel),
            &mut actions,
        );
        actions
    }
}

/// Civ III's words for these popups.
pub(in crate::client) struct SaveWords {
    save: String,
    load: String,
    saved: String,
    /// The lines of `#LOADGAME`, with its blanks.
    details: Vec<String>,
}

impl SaveWords {
    pub(in crate::client) fn load(media: &MediaResolver) -> AssetResult<Self> {
        let labels = script_text::labels(&script_text::read(media, "labels.txt")?, "LABELS");
        let popup = script_text::popup(&script_text::read(media, "script.txt")?, "LOADGAME");
        let or = |words: Option<&String>, ours: &str| {
            words
                .filter(|words| !words.is_empty())
                .map_or_else(|| ours.to_owned(), Clone::clone)
        };
        Ok(Self {
            save: or(labels.get(192), "Save Game"),
            load: or(labels.get(105), "Load Game"),
            saved: or(Some(&popup.caption), "Saved Game"),
            details: popup
                .words
                .split("^")
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_owned)
                .collect(),
        })
    }

    fn describe(&self, summary: &SaveSummary) -> Vec<String> {
        let ours = [
            "Difficulty Level: $DIFF0",
            "$LEADER2 of the $CIVNOUN3",
            "$DATE4",
        ];
        let lines: Vec<&str> = if self.details.is_empty() {
            ours.to_vec()
        } else {
            self.details.iter().map(String::as_str).collect()
        };
        lines
            .into_iter()
            .map(|line| {
                // CivCraft has no ruler titles to put before the name.
                line.replace("$TITLE1 ", "")
                    .replace("$DIFF0", summary.difficulty)
                    .replace("$LEADER2", &summary.leader)
                    .replace("$CIVNOUN3", &summary.noun)
                    .replace("$DATE4", &summary.date)
            })
            .collect()
    }
}

const WIDTH: f32 = 440.0;
const ROW: f32 = 30.0;
const FIELD: Color = Color::new(1.0, 0.97, 0.87, 1.0);
const PICKED: Color = Color::new(0.45, 0.62, 0.85, 0.55);

/// `words`, cut short to go into `room`.
fn fitted(words: &str, room: f32) -> String {
    let mut shown = words.to_owned();
    while !shown.is_empty() && measure_cached(&shown, 18).width > room {
        shown.pop();
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("civcraft-saves-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(dir: &Path, file: &str, age: u64) {
        let file = std::fs::File::create(dir.join(file)).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(age))
            .unwrap();
    }

    #[test]
    fn saves_are_listed_newest_first_with_autosaves_among_them() {
        let dir = folder("list");
        write(&dir, "Old.save", 300);
        write(&dir, "Autosave 3000 BC.autosave", 200);
        write(&dir, "New.save", 100);
        write(&dir, "notes.txt", 1);
        write(&dir, "New.save.12.0.tmp", 1);
        let names: Vec<String> = list(&dir).into_iter().map(|entry| entry.name).collect();
        assert_eq!(names, ["New", "Autosave 3000 BC", "Old"]);
        assert!(list(&dir.join("missing")).is_empty());
    }

    #[test]
    fn only_the_last_five_autosaves_are_kept_and_no_named_save_is_touched() {
        let dir = folder("prune");
        write(&dir, "Autosave mine.save", 999);
        for age in 1..=7 {
            write(&dir, &format!("Autosave {age}.autosave"), age);
        }
        prune_autosaves(&dir);
        let names: Vec<String> = list(&dir).into_iter().map(|entry| entry.name).collect();
        assert_eq!(names.len(), 6);
        assert!(names.contains(&"Autosave mine".to_owned()));
        assert!(!names.contains(&"Autosave 6".to_owned()));
    }

    #[test]
    fn a_typed_name_cannot_leave_the_folder() {
        assert_eq!(clean(" ../a/b\\c:d "), "abcd");
        assert_eq!(clean("..."), "");
        assert_eq!(clean(&"x".repeat(99)).len(), NAME_LIMIT);
    }

    #[test]
    fn the_offered_name_gives_way_to_typing_and_an_existing_one_is_asked_about() {
        let dir = folder("replace");
        write(&dir, "Rome.save", 1);
        let mut dialog = SaveDialog::saving(&dir, "Caesar, 4000 BC".to_owned());
        for key in "Rome".chars() {
            dialog.type_char(key);
        }
        assert!(matches!(dialog.accept(), Outcome::Stay));
        assert!(dialog.replacing());
        let Outcome::Save(path) = dialog.accept() else {
            panic!("a second O replaces it");
        };
        assert_eq!(path, dir.join("Rome.save"));
    }

    #[test]
    fn an_unchanged_name_saves_at_once_and_an_empty_one_does_not() {
        let dir = folder("offered");
        let mut dialog = SaveDialog::saving(&dir, "Caesar, 4000 BC".to_owned());
        assert!(matches!(dialog.accept(), Outcome::Save(_)));
        dialog.backspace();
        assert!(matches!(dialog.accept(), Outcome::Stay));
    }

    #[test]
    fn a_picked_save_is_described_before_it_loads() {
        let dir = folder("load");
        let sim = ClientSimulation::new(crate::test_support::seeded_map());
        sim.save_campaign(&dir.join("Rome.save")).unwrap();
        write(&dir, "Broken.save", 500);
        let mut dialog = SaveDialog::loading(&dir);
        dialog.pick(1);
        assert!(matches!(dialog.accept(), Outcome::Stay));
        assert!(dialog.trouble().contains("Broken"));
        dialog.pick(0);
        assert!(matches!(dialog.accept(), Outcome::Stay));
        assert!(matches!(dialog.accept(), Outcome::Load(_)));
    }

    /// B1: the preview keeps only the save's summary, so the campaign is read
    /// again on confirmation; a save that vanished in between is reported
    /// rather than loaded.
    #[test]
    fn a_save_removed_after_its_description_is_reported_not_loaded() {
        let dir = folder("vanished");
        let path = dir.join("Rome.save");
        let sim = ClientSimulation::new(crate::test_support::seeded_map());
        sim.save_campaign(&path).unwrap();
        let mut dialog = SaveDialog::loading(&dir);
        dialog.pick(0);
        assert!(matches!(dialog.accept(), Outcome::Stay));
        assert!(matches!(&dialog.page, Page::Details(picked, _) if *picked == path));
        std::fs::remove_file(&path).unwrap();
        assert!(matches!(dialog.accept(), Outcome::Stay));
        assert!(matches!(dialog.page, Page::Load));
        assert!(dialog.trouble().contains("Rome"), "{}", dialog.trouble());
    }

    #[test]
    fn the_scrollbar_moves_the_list_and_takes_the_pick_along() {
        let dir = folder("bar");
        for age in 0..14 {
            write(&dir, &format!("{age:02}.save"), age + 1);
        }
        let mut dialog = SaveDialog::loading(&dir);
        dialog.scroll(2);
        assert_eq!((dialog.visible(), dialog.picked), (2..12, 2));
        dialog.scroll(99);
        assert_eq!((dialog.visible(), dialog.picked), (4..14, 4));
        dialog.scroll(-99);
        assert_eq!((dialog.visible(), dialog.picked), (0..10, 4));
    }

    #[test]
    fn the_list_scrolls_to_keep_the_pick_in_sight() {
        let dir = folder("scroll");
        for age in 0..14 {
            write(&dir, &format!("{age:02}.save"), age + 1);
        }
        let mut dialog = SaveDialog::loading(&dir);
        dialog.step(13);
        assert_eq!(dialog.visible(), 4..14);
        dialog.step(-13);
        assert_eq!(dialog.visible(), 0..10);
    }
}
