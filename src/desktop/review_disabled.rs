//! Stands in for `review` in builds without the `ui-review` feature: the
//! review flags are refused, and no review can run.

use crate::client::{AssetContext, Assets, Game, UiAction, UnitSoundPlayer};
use macroquad::prelude::Rect;

const REVIEW_FLAGS: [&str; 5] = [
    "--ui-review",
    "--ui-watch",
    "--ui-scene",
    "--ui-baseline",
    "--ui-min-similarity",
];

pub(super) struct ReviewRequest;

#[allow(
    dead_code,
    reason = "the frame loop matches the same outcomes as in review builds"
)]
pub(super) enum Start {
    Play,
    Watched,
    Gallery(Box<ReviewRun>),
}

/// No gallery can run, so there is never one of these.
pub(super) enum ReviewRun {}

impl ReviewRequest {
    pub(super) fn parse(
        args: &[String],
        _smoke_test: bool,
        _screenshot: bool,
    ) -> Result<Self, String> {
        match REVIEW_FLAGS
            .iter()
            .find(|flag| args.iter().any(|arg| arg == *flag))
        {
            Some(flag) => Err(format!(
                "{flag} needs a build with the ui-review feature, such as cargo build --release --features desktop-audio,ui-review"
            )),
            None => Ok(Self),
        }
    }

    pub(super) fn automated(&self) -> bool {
        false
    }

    pub(super) fn captures(&self) -> bool {
        false
    }

    pub(super) async fn capture_title(&self, _context: &AssetContext) -> bool {
        false
    }

    pub(super) async fn start(
        self,
        _game: &mut Game,
        _assets: &Assets,
        _unit_sounds: &mut UnitSoundPlayer,
    ) -> Start {
        Start::Play
    }
}

impl ReviewRun {
    pub(super) fn turn_failed(&mut self) {
        match *self {}
    }

    pub(super) fn turn_completed(&mut self, _game: &Game) {
        match *self {}
    }

    pub(super) fn before_draw(
        &mut self,
        _frame: u32,
        _game: &mut Game,
        _buttons: &[(Rect, UiAction)],
        _assets: &Assets,
    ) {
        match *self {}
    }

    pub(super) fn after_draw(
        &mut self,
        _game: &Game,
        _buttons: &[(Rect, UiAction)],
        _assets: &Assets,
    ) {
        match *self {}
    }

    pub(super) fn after_frame(&mut self, _frame: u32, _game: &Game) -> bool {
        match *self {}
    }
}
