//! The UI review gallery (`--ui-review`) and scene watching (`--ui-watch`).
//!
//! Review scenes are staged by editing the simulation directly, outside
//! `Command`, so this module exists only in builds with the `ui-review`
//! feature (and in tests). Without it, `review_disabled` takes its place and
//! the flags are refused.

use crate::client::{self, AssetContext, Assets, Game, UiAction, UnitSoundPlayer, scenes};
use crate::visual_test;
use macroquad::prelude::{Rect, next_frame, screen_height, screen_width, vec2};
use std::{path::Path, time::Instant};

/// The review modes chosen on the command line.
pub(super) struct ReviewRequest {
    gallery: Option<GalleryOptions>,
    watch: Option<usize>,
}

struct GalleryOptions {
    dir: String,
    baseline: Option<String>,
    min_similarity: f64,
    scenes: Vec<usize>,
    /// Only the title screen, captured before any game.
    title: bool,
}

/// What to do once the game exists.
pub(super) enum Start {
    /// No review: play normally.
    Play,
    /// A watched scene ran and was closed.
    Watched,
    /// Step through the gallery from the frame loop.
    Gallery(Box<ReviewRun>),
}

impl ReviewRequest {
    /// Reads the review options. `smoke_test` and `screenshot` are the other
    /// automated modes, which cannot be combined with these.
    pub(super) fn parse(
        args: &[String],
        smoke_test: bool,
        screenshot: bool,
    ) -> Result<Self, String> {
        let argument = |flag| super::parsed_argument(args, flag);
        let dir = argument("--ui-review")?;
        let baseline = argument("--ui-baseline")?;
        let similarity_argument = argument("--ui-min-similarity")?;
        let min_similarity = similarity_argument
            .as_deref()
            .unwrap_or("0.99")
            .parse::<f64>()
            .ok()
            .filter(|score| (0.0..=1.0).contains(score))
            .ok_or("--ui-min-similarity must be a number from 0 to 1")?;
        let single_scene = argument("--ui-scene")?;
        if dir.is_some() && screenshot {
            return Err("--ui-review must run separately from --screenshot".into());
        }
        let watch = watched_scene(
            args.iter().any(|arg| arg == "--ui-watch"),
            single_scene.as_deref(),
            smoke_test || screenshot || dir.is_some(),
        )?;
        if single_scene.is_some() && dir.is_none() && watch.is_none() {
            return Err("--ui-scene requires --ui-review or --ui-watch".into());
        }
        if smoke_test && dir.is_some() {
            return Err("--smoke-test cannot be combined with --screenshot or --ui-review".into());
        }
        if (baseline.is_some() || similarity_argument.is_some()) && dir.is_none() {
            return Err("--ui-baseline and --ui-min-similarity require --ui-review".into());
        }
        let title = single_scene.as_deref() == Some("title-screen");
        let scenes = if title {
            Vec::new()
        } else if let Some(name) = &single_scene {
            vec![scene_index(name)?]
        } else {
            (0..client::UI_REVIEW_SCENES.len()).collect()
        };
        Ok(Self {
            gallery: dir.map(|dir| GalleryOptions {
                dir,
                baseline,
                min_similarity,
                scenes,
                title,
            }),
            watch,
        })
    }

    /// Whether a review mode runs, which keeps the player's settings untouched.
    pub(super) fn automated(&self) -> bool {
        self.gallery.is_some() || self.watch.is_some()
    }

    /// Whether frames are captured, which needs screen readback.
    pub(super) fn captures(&self) -> bool {
        self.gallery.is_some()
    }

    /// Captures the title screen when it is the only scene asked for, and
    /// reports whether it did.
    pub(super) async fn capture_title(&self, context: &AssetContext) -> bool {
        let Some(gallery) = self.gallery.as_ref().filter(|gallery| gallery.title) else {
            return false;
        };
        if let Err(error) = client::capture_title_screen(context, &gallery.dir).await {
            eprintln!("Could not capture the title screen. {error}");
            std::process::exit(1);
        }
        true
    }

    /// Sets up the review on `game`. A watched scene runs here until closed.
    pub(super) async fn start(
        self,
        game: &mut Game,
        assets: &Assets,
        unit_sounds: &mut UnitSoundPlayer,
    ) -> Start {
        if let Some(scene) = self.watch {
            let sources = game.ui_review_sources();
            game.prepare_ui_review(scene, &sources);
            watch_scene(game, assets, unit_sounds).await;
            return Start::Watched;
        }
        let Some(options) = self.gallery else {
            return Start::Play;
        };
        client::set_review_pointer(Some(vec2(-1.0, -1.0)));
        let mut profile = visual_test::UiReviewProfile::new(game.world_seed());
        visual_test::UiReviewProfile::prepare_output(
            &options.dir,
            options.scenes.iter().map(|&i| client::UI_REVIEW_SCENES[i]),
        )
        .expect("Prepare visual review output");
        let started = Instant::now();
        let sources = game.ui_review_sources();
        profile.baseline_setup(started.elapsed().as_secs_f64() * 1000.0);
        let total_frames = options.scenes.iter().map(|&scene| duration(scene)).sum();
        Start::Gallery(Box::new(ReviewRun {
            options,
            profile,
            sources,
            sequence: client::UiReviewSequence::default(),
            changed_page: false,
            position: None,
            draw_started: None,
            total_frames,
        }))
    }
}

fn scene_index(name: &str) -> Result<usize, String> {
    client::UI_REVIEW_SCENES
        .iter()
        .position(|known| *known == name)
        .ok_or_else(|| format!("Unknown UI scene: {name}"))
}

/// The review scene `--ui-watch` leaves on screen to be watched and clicked.
fn watched_scene(
    watch: bool,
    scene: Option<&str>,
    other_mode: bool,
) -> Result<Option<usize>, String> {
    if !watch {
        return Ok(None);
    }
    if other_mode {
        return Err("--ui-watch must run without --ui-review, --screenshot or --smoke-test".into());
    }
    let name = scene.ok_or("--ui-watch requires --ui-scene")?;
    scene_index(name).map(Some)
}

/// Frames each scene is given.
fn duration(scene: usize) -> u32 {
    if matches!(
        scene,
        scenes::CAMPAIGN_CITY | scenes::CAMPAIGN_WORKED_TILES | scenes::CAMPAIGN_AFTER_TURN
    ) {
        120
    } else {
        10
    }
}

/// A gallery run in progress, driven once per frame.
pub(super) struct ReviewRun {
    options: GalleryOptions,
    profile: visual_test::UiReviewProfile,
    sources: client::UiReviewSources,
    sequence: client::UiReviewSequence,
    changed_page: bool,
    /// This frame's scene, the frame within it, and its phase.
    position: Option<(usize, u32, u32)>,
    draw_started: Option<Instant>,
    total_frames: u32,
}

impl ReviewRun {
    /// Records a failed background turn before the run exits.
    pub(super) fn turn_failed(&mut self) {
        self.profile.check(15, "background_turn_completed", false);
        let _ = self.profile.finish(&self.options.dir);
    }

    /// Checks that a turn a scene ended advanced the game.
    pub(super) fn turn_completed(&mut self, game: &Game) {
        let Some(expected) = self.sequence.pending_turn.take() else {
            return;
        };
        let passed = game.turn_for_smoke_test() == expected;
        self.profile.check(15, "normal_turn_advanced", passed);
        if !passed {
            let _ = self.profile.finish(&self.options.dir);
            eprintln!("UI scenario turn did not advance");
            std::process::exit(1);
        }
    }

    /// Sets up or steps this frame's scene, before the game updates and draws.
    pub(super) fn before_draw(
        &mut self,
        frame: u32,
        game: &mut Game,
        buttons: &[(Rect, UiAction)],
        assets: &Assets,
    ) {
        self.position = self.position_at(frame);
        if let Some((scene, local_frame, phase)) = self.position {
            if local_frame == 0 {
                self.changed_page = false;
                self.sequence = client::UiReviewSequence::default();
                let started = Instant::now();
                game.prepare_ui_review(scene, &self.sources);
                self.profile.setup(
                    scene,
                    client::UI_REVIEW_SCENES[scene],
                    started.elapsed().as_secs_f64() * 1000.0,
                );
            } else {
                let started = Instant::now();
                let result = game.step_ui_review(scene, phase, buttons, assets, &mut self.sequence);
                self.profile
                    .actions(scene, started.elapsed().as_secs_f64() * 1000.0);
                for (label, ok) in self.sequence.checks.drain(..) {
                    self.profile.check(scene, label, ok);
                }
                match result {
                    Ok(changed) => {
                        if phase == 6
                            || (phase == 7
                                && matches!(
                                    scene,
                                    scenes::CAMPAIGN_WORKED_TILES | scenes::CAMPAIGN_AFTER_TURN
                                ))
                        {
                            self.changed_page = changed;
                        }
                    }
                    Err(error) => {
                        let _ = self.profile.finish(&self.options.dir);
                        eprintln!(
                            "UI scenario {} failed: {error}",
                            client::UI_REVIEW_SCENES[scene]
                        );
                        std::process::exit(1);
                    }
                }
            }
        }
        self.draw_started = Some(Instant::now());
    }

    fn position_at(&self, frame: u32) -> Option<(usize, u32, u32)> {
        let mut scene_start = 0;
        for &scene in &self.options.scenes {
            let duration = duration(scene);
            if frame < scene_start + duration {
                let local_frame = frame - scene_start;
                let phase_index = ((local_frame * 10) / duration).min(9);
                let phase = if (local_frame * 10).is_multiple_of(duration) {
                    phase_index
                } else {
                    0
                };
                return Some((scene, local_frame, phase));
            }
            scene_start += duration;
        }
        None
    }

    /// Records the draw time and checks every control is inside the window.
    pub(super) fn after_draw(
        &mut self,
        game: &Game,
        buttons: &[(Rect, UiAction)],
        assets: &Assets,
    ) {
        let (Some((scene, _, _)), Some(started)) = (self.position, self.draw_started) else {
            return;
        };
        self.profile.draw(
            scene,
            started.elapsed().as_secs_f64() * 1000.0,
            game.border_cache_stats(assets),
        );
        let valid = buttons.iter().all(|(rect, _)| {
            rect.x >= 0.0
                && rect.y >= 0.0
                && rect.right() <= screen_width() + 0.1
                && rect.bottom() <= screen_height() + 0.1
        });
        self.profile.check(scene, "controls_inside_window", valid);
        if !valid {
            let _ = self.profile.finish(&self.options.dir);
            eprintln!(
                "UI controls outside window: {}",
                client::UI_REVIEW_SCENES[scene]
            );
            std::process::exit(1);
        }
    }

    /// Captures the frame when its phase calls for it, once `frame` frames
    /// have been drawn. Returns whether the gallery has finished.
    pub(super) fn after_frame(&mut self, frame: u32, game: &Game) -> bool {
        let (scene, _, phase) = self.position.expect("review scene is active");
        let next = phase == 8 && self.changed_page;
        let main_capture_phase = if scene == scenes::CAMPAIGN_CITY { 8 } else { 5 };
        if phase == main_capture_phase || next {
            self.capture(scene, next, game);
        }
        if frame < self.total_frames {
            return false;
        }
        if !self
            .profile
            .finish(&self.options.dir)
            .expect("Write visual review report")
        {
            std::process::exit(1);
        }
        true
    }

    fn capture(&mut self, scene: usize, next: bool, game: &Game) {
        let dir = self.options.dir.as_str();
        let profile = &mut self.profile;
        let started = Instant::now();
        let image = visual_test::capture_screen().unwrap_or_else(|error| {
            profile.check(scene, "screen_capture", false);
            let _ = profile.finish(dir);
            eprintln!(
                "Could not capture {}: {error}",
                client::UI_REVIEW_SCENES[scene]
            );
            std::process::exit(1);
        });
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        image.bytes.hash(&mut hasher);
        let file = format!(
            "{}{}.png",
            client::UI_REVIEW_SCENES[scene],
            if next { "-next" } else { "" }
        );
        let output = Path::new(dir).join(&file);
        image.export_png(output.to_str().expect("UTF-8 gallery path"));
        let similarity = self.options.baseline.as_ref().map(|baseline_dir| {
            let baseline = Path::new(baseline_dir).join(&file);
            let diff = Path::new(dir).join(format!(
                "{}-diff.png",
                file.strip_suffix(".png").unwrap_or(&file)
            ));
            visual_test::compare_capture(&output, &baseline, &diff).unwrap_or_else(|error| {
                profile.check(scene, "baseline_similarity", false);
                let _ = profile.finish(dir);
                eprintln!(
                    "Could not compare UI baseline for {}: {error}",
                    client::UI_REVIEW_SCENES[scene]
                );
                std::process::exit(1);
            })
        });
        if let Some(score) = similarity {
            let passed = score >= self.options.min_similarity;
            profile.check(scene, "baseline_similarity", passed);
            if !passed {
                let _ = profile.capture(
                    scene,
                    file,
                    started.elapsed().as_secs_f64() * 1000.0,
                    hasher.finish(),
                    next,
                    Some(score),
                );
                let _ = profile.finish(dir);
                eprintln!(
                    "UI baseline similarity {:.6} is below {:.6}: {}",
                    score,
                    self.options.min_similarity,
                    client::UI_REVIEW_SCENES[scene]
                );
                std::process::exit(1);
            }
        }
        if matches!(scene, scenes::NORTH_POLE | scenes::SOUTH_POLE) {
            let polar_edge_has_no_black_gaps =
                game.ui_review_polar_edge_has_no_black_gaps(&image, scene == scenes::NORTH_POLE);
            profile.check(
                scene,
                "polar_edge_has_no_black_gaps",
                polar_edge_has_no_black_gaps,
            );
            if !polar_edge_has_no_black_gaps {
                let _ = profile.finish(dir);
                eprintln!(
                    "Polar edge contains black gaps: {}",
                    client::UI_REVIEW_SCENES[scene]
                );
                std::process::exit(1);
            }
        }
        if !profile.capture(
            scene,
            file,
            started.elapsed().as_secs_f64() * 1000.0,
            hasher.finish(),
            next,
            similarity,
        ) {
            let _ = profile.finish(dir);
            eprintln!(
                "UI page did not change pixels: {}",
                client::UI_REVIEW_SCENES[scene]
            );
            std::process::exit(1);
        }
    }
}

/// Plays the scene on screen until the window or the game is closed.
async fn watch_scene(game: &mut Game, assets: &Assets, unit_sounds: &mut UnitSoundPlayer) {
    // Give the scene the real mouse back.
    client::set_review_pointer(None);
    let mut buttons: Vec<(Rect, UiAction)> = Vec::new();
    loop {
        if let Err(error) = game.poll_background_turn(assets) {
            game.notify_important(format!("Turn failed. {error}"));
        }
        if !game.turn_busy() {
            game.handle_keyboard();
            game.handle_mouse(&buttons);
        }
        if let Some(client::AppRequest::Quit) = game.shell.app_request.take() {
            return;
        }
        game.update(assets);
        buttons = game.draw(assets);
        let sounds = game
            .take_unit_sound_requests()
            .into_iter()
            .filter_map(|request| {
                assets
                    .unit_sound_path(request.kind, request.dress, &request.action)
                    .map(|path| (path, request.delay_seconds))
            })
            .collect::<Vec<_>>();
        unit_sounds
            .update(
                sounds,
                game.shell.preferences.effects().0,
                game.shell.preferences.effects().1,
            )
            .await;
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watching_needs_one_scene_and_no_other_automated_mode() {
        assert_eq!(watched_scene(false, None, false), Ok(None));
        let first = client::UI_REVIEW_SCENES[0];
        assert_eq!(watched_scene(true, Some(first), false), Ok(Some(0)));
        assert!(watched_scene(true, None, false).is_err());
        assert!(watched_scene(true, Some("no-such-scene"), false).is_err());
        assert!(watched_scene(true, Some(first), true).is_err());
    }
}
