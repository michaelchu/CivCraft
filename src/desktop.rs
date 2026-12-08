//! Application entry point and runtime coordinator for CivCraft.
//!
//! Startup parses command-line options, chooses the map topology and
//! tileset, then either creates a new [`sim::Simulation`] or restores one from
//! a campaign save. The same frame loop serves interactive play, screenshots,
//! and UI review captures; automated modes disable ordinary
//! input and autosaving so a run has reproducible side effects.
//!
//! Keep mode validation and shared initialization here. Gameplay rules belong
//! in `sim`, while rendering and user interaction belong in `client`.

use crate::{client, mapgen, paths::ensure_parent, sim, visual_test, world_setup::WorldSetup};

use crate::client::{Assets, Game, MusicPlayer, UiAction, UnitSoundPlayer};
use macroquad::prelude::*;
use std::{env, path::Path};

/// Reads the value following `flag`, reporting an error when the flag has no value.
fn parsed_argument(args: &[String], flag: &str) -> Result<Option<String>, String> {
    let Some(index) = args.iter().position(|arg| arg == flag) else {
        return Ok(None);
    };
    args.get(index + 1)
        .filter(|value| !value.starts_with("--"))
        .cloned()
        .map(Some)
        .ok_or_else(|| format!("{flag} requires a value"))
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
    client::UI_REVIEW_SCENES
        .iter()
        .position(|known| *known == name)
        .map(Some)
        .ok_or_else(|| format!("Unknown UI scene: {name}"))
}

/// Keeps what Play Last World starts again.
fn remember_world(chosen: &client::NewGame) {
    if let Err(error) = chosen.save(Path::new(crate::paths::LAST_WORLD_PATH)) {
        eprintln!("Could not remember this world. {error}");
    }
}

fn parsed_autosave(args: &[String]) -> Result<bool, String> {
    match parsed_argument(args, "--autosave")?.as_deref() {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        Some(_) => Err("--autosave accepts true or false".to_owned()),
    }
}

/// Reads one command-line option and exits with a usage error if it is malformed.
fn argument_value(flag: &str) -> Option<String> {
    match parsed_argument(&env::args().collect::<Vec<_>>(), flag) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    }
}

/// Starts the game or one of its automated capture modes.
pub async fn run_desktop() {
    if env::args().any(|arg| arg == "--wrap") {
        eprintln!("--wrap has been removed; CivCraft uses the Civ III horizontal map topology.");
        std::process::exit(2);
    }
    if env::args().any(|arg| arg == "--tileset-theme") {
        eprintln!("--tileset-theme has been removed; choose a built-in tileset with --tileset.");
        std::process::exit(2);
    }
    let args: Vec<_> = env::args().collect();
    let autosave = parsed_autosave(&args).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    let world = WorldSetup::parse(mapgen::MapSize::Small, |flag| parsed_argument(&args, flag))
        .unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(2);
        });
    let load = argument_value("--load");
    if load.is_some() && world.specified {
        eprintln!("world setup options require a newly generated world");
        std::process::exit(2);
    }
    let tileset_name = argument_value("--tileset").unwrap_or_else(|| "civ3".to_owned());
    let smoke_test = env::args().any(|arg| arg == "--smoke-test");
    let smoke_turns = argument_value("--smoke-turns")
        .map(|value| {
            value
                .parse::<u32>()
                .ok()
                .filter(|turns| *turns > 0)
                .unwrap_or_else(|| {
                    eprintln!("--smoke-turns must be a positive integer");
                    std::process::exit(2);
                })
        })
        .unwrap_or(3);
    if argument_value("--smoke-turns").is_some() && !smoke_test {
        eprintln!("--smoke-turns requires --smoke-test");
        std::process::exit(2);
    }
    let screenshot_path = argument_value("--screenshot");
    let ui_review = argument_value("--ui-review");
    let ui_baseline = argument_value("--ui-baseline");
    let similarity_argument = argument_value("--ui-min-similarity");
    let ui_min_similarity = similarity_argument
        .as_deref()
        .unwrap_or("0.99")
        .parse::<f64>()
        .ok()
        .filter(|score| (0.0..=1.0).contains(score))
        .unwrap_or_else(|| {
            eprintln!("--ui-min-similarity must be a number from 0 to 1");
            std::process::exit(2);
        });
    let single_scene = argument_value("--ui-scene");
    if ui_review.is_some() && screenshot_path.is_some() {
        eprintln!("--ui-review must run separately from --screenshot");
        std::process::exit(2);
    }
    let watched = watched_scene(
        env::args().any(|arg| arg == "--ui-watch"),
        single_scene.as_deref(),
        smoke_test || screenshot_path.is_some() || ui_review.is_some(),
    )
    .unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    if single_scene.is_some() && ui_review.is_none() && watched.is_none() {
        eprintln!("--ui-scene requires --ui-review or --ui-watch");
        std::process::exit(2);
    }
    if smoke_test && (screenshot_path.is_some() || ui_review.is_some()) {
        eprintln!("--smoke-test cannot be combined with --screenshot or --ui-review");
        std::process::exit(2);
    }
    if (ui_baseline.is_some() || similarity_argument.is_some()) && ui_review.is_none() {
        eprintln!("--ui-baseline and --ui-min-similarity require --ui-review");
        std::process::exit(2);
    }
    let title_review = single_scene.as_deref() == Some("title-screen");
    let review_scenes: Vec<usize> = if title_review {
        Vec::new()
    } else if let Some(name) = single_scene {
        match client::UI_REVIEW_SCENES
            .iter()
            .position(|scene| *scene == name)
        {
            Some(scene) => vec![scene],
            None => {
                eprintln!("Unknown UI scene: {name}");
                std::process::exit(2);
            }
        }
    } else {
        (0..client::UI_REVIEW_SCENES.len()).collect()
    };
    // Watching counts too: it must not read or write what the player has set.
    let automated =
        smoke_test || screenshot_path.is_some() || ui_review.is_some() || watched.is_some();
    if screenshot_path.is_some() || ui_review.is_some() {
        // Configure readback on the render thread before any screenshot frame.
        unsafe { get_internal_gl().quad_context.enable_screen_readback() };
    }
    let asset_context = client::AssetContext::from_env(!automated).unwrap_or_else(|error| {
        eprintln!("Could not configure assets: {error}");
        std::process::exit(2);
    });
    if title_review && let Some(dir) = &ui_review {
        if let Err(error) = client::capture_title_screen(&asset_context, dir).await {
            eprintln!("Could not capture the title screen. {error}");
            std::process::exit(1);
        }
        return;
    }
    let tileset = asset_context
        .select_tileset(&tileset_name)
        .unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(2);
        });
    let seed = if let Some(index) = args.iter().position(|arg| arg == "--seed") {
        args.get(index + 1)
            .and_then(|arg| arg.parse::<u64>().ok())
            .unwrap_or_else(|| {
                eprintln!("--seed requires a nonnegative 64-bit integer");
                std::process::exit(1);
            })
    } else {
        mapgen::random_seed()
    };
    let assets = Assets::new(&tileset, &asset_context).unwrap_or_else(|error| {
        eprintln!("Could not load {} tileset. {error}", tileset.name());
        std::process::exit(2);
    });
    // Naming a world on the command line skips the setup screens.
    let named_world = load.is_some() || world.specified || args.iter().any(|arg| arg == "--seed");
    let mut world = world;
    // Review runs neither read nor write what the player has set.
    let preferences_path = Path::new(crate::paths::PREFERENCES_PATH);
    let mut preferences = if automated {
        client::Preferences::default()
    } else {
        client::Preferences::load(preferences_path)
    };
    if args.iter().any(|arg| arg == "--autosave") {
        preferences.autosave = autosave && !automated;
    }
    let mut loaded = load.is_some();
    let mut game = if let Some(path) = load.as_deref() {
        let simulation = sim::Simulation::load_campaign(Path::new(path)).unwrap_or_else(|error| {
            eprintln!("Could not load campaign. {error}");
            std::process::exit(1);
        });
        Game::from_simulation(simulation)
    } else if automated || named_world {
        Game::from_simulation(sim::Simulation::new(world.generate(seed)))
    } else {
        let choice = client::title_screen(&asset_context, seed, &mut preferences)
            .await
            .unwrap_or_else(|error| {
                eprintln!("Could not load the title screen. {error}");
                std::process::exit(2);
            });
        match choice {
            client::TitleChoice::Exit => return,
            client::TitleChoice::Load(simulation) => {
                loaded = true;
                Game::from_simulation(*simulation)
            }
            client::TitleChoice::New(chosen) => {
                remember_world(&chosen);
                world = chosen.world;
                let map = world.generate(chosen.seed);
                Game::from_simulation(sim::Simulation::new_chosen(
                    map,
                    &chosen.roster,
                    chosen.rules,
                ))
            }
        }
    };
    game.preferences = preferences;
    println!(
        "World seed: {} · map size: {} ({}×{}) · generator: {} · wrap: {} · renderer: Civ III · tileset: {}",
        game.world_seed(),
        if loaded {
            format!("{}x{}", game.map_wrap().width(), game.map_wrap().height())
        } else {
            world.size.to_string()
        },
        game.map_wrap().width(),
        game.map_wrap().height(),
        if loaded {
            "saved campaign"
        } else {
            world.generator.name()
        },
        game.map_wrap(),
        tileset.name()
    );
    // Started at the first save, since Preferences can turn auto-save on.
    let mut autosaves: Option<client::AutosaveWriter> = None;
    let mut music = MusicPlayer::new(&asset_context);
    let mut unit_sounds = UnitSoundPlayer::new(&asset_context);
    if ui_review.is_some() {
        client::set_review_pointer(Some(vec2(-1.0, -1.0)));
    }
    let mut buttons: Vec<(Rect, UiAction)> = Vec::new();
    let mut frame = 0_u32;
    let mut ui_profile = ui_review
        .as_ref()
        .map(|_| visual_test::UiReviewProfile::new(game.world_seed()));
    let sources = ui_review.as_ref().map(|dir| {
        visual_test::UiReviewProfile::prepare_output(
            dir,
            review_scenes.iter().map(|&i| client::UI_REVIEW_SCENES[i]),
        )
        .expect("Prepare visual review output");
        let started = std::time::Instant::now();
        let sources = game.ui_review_sources();
        ui_profile
            .as_mut()
            .unwrap()
            .baseline_setup(started.elapsed().as_secs_f64() * 1000.0);
        sources
    });
    if let Some(scene) = watched {
        let sources = game.ui_review_sources();
        game.prepare_ui_review(scene, &sources);
        // Give the scene the real mouse back.
        client::set_review_pointer(None);
        watch_scene(&mut game, &assets, &mut unit_sounds).await;
        return;
    }
    let mut saved_preferences = game.preferences;
    let mut sequence = client::UiReviewSequence::default();
    let mut changed_page = false;
    let mut completed_smoke_turns = 0;
    let mut smoke_final_frame_pending = false;
    let review_duration = |scene: usize| if (13..=15).contains(&scene) { 120 } else { 10 };
    let review_total_frames = review_scenes
        .iter()
        .map(|&scene| review_duration(scene))
        .sum::<u32>();

    loop {
        let was_processing_turn = game.turn_busy();
        let completed_turn = match game.poll_background_turn(&assets) {
            Ok(completed) => completed,
            Err(error) => {
                if automated {
                    if let (Some(profile), Some(dir)) = (ui_profile.as_mut(), ui_review.as_ref()) {
                        profile.check(15, "background_turn_completed", false);
                        let _ = profile.finish(dir);
                    }
                    eprintln!("Background turn failed: {error}");
                    std::process::exit(1);
                }
                game.notify_important(format!("Turn failed. {error}"));
                false
            }
        };
        if completed_turn && smoke_test {
            completed_smoke_turns += 1;
            println!(
                "Smoke test: completed turn {completed_smoke_turns}/{smoke_turns} (game turn {})",
                game.turn_for_smoke_test()
            );
        }
        if completed_turn && let Some(expected) = sequence.pending_turn.take() {
            let passed = game.turn_for_smoke_test() == expected;
            ui_profile
                .as_mut()
                .unwrap()
                .check(15, "normal_turn_advanced", passed);
            if !passed {
                let _ = ui_profile
                    .as_mut()
                    .unwrap()
                    .finish(ui_review.as_ref().unwrap());
                eprintln!("UI scenario turn did not advance");
                std::process::exit(1);
            }
        }
        if let Some(payload) = game.take_autosave_payload() {
            if autosaves.is_none() {
                match client::AutosaveWriter::new() {
                    Ok(writer) => autosaves = Some(writer),
                    Err(error) => {
                        game.notify_important(format!("Could not start autosave writer. {error}"));
                    }
                }
            }
            let result = match autosaves.as_mut() {
                Some(writer) => writer.enqueue(game.autosave_path(), payload),
                None => Err("autosave writer is unavailable".to_owned()),
            };
            if let Err(error) = result {
                game.notify_important(format!("Autosave failed. {error}"));
            }
        }
        if let Some(writer) = autosaves.as_mut() {
            for error in writer.poll_errors() {
                game.notify_important(format!("Autosave failed. {error}"));
            }
        }
        // Review phases advance only once per scripted action. Keep rendering
        // while an asynchronous turn finishes, without repeating that action.
        if ui_review.is_some() && was_processing_turn {
            game.update(&assets);
            buttons = game.draw(&assets);
            if !automated {
                game.end_turn_if_done();
                // Written once the screen is closed, so X leaves the file alone.
                if !game.menu_open() && game.preferences != saved_preferences {
                    saved_preferences = game.preferences;
                    if let Err(error) = saved_preferences.save(preferences_path) {
                        game.notify_important(format!("Could not save preferences. {error}"));
                    }
                }
            }
            next_frame().await;
            continue;
        }
        if !automated {
            game.handle_keyboard();
            game.handle_mouse(&buttons);
        }
        match game.app_request.take() {
            Some(client::AppRequest::Quit) => return,
            Some(client::AppRequest::NewGame) => {
                match client::choose_new_game(&asset_context, mapgen::random_seed()).await {
                    Ok(Some(chosen)) => {
                        remember_world(&chosen);
                        let map = chosen.world.generate(chosen.seed);
                        let simulation =
                            sim::Simulation::new_chosen(map, &chosen.roster, chosen.rules);
                        game.replace_campaign(Game::from_simulation(simulation));
                        buttons.clear();
                    }
                    // Backing out of the setup screens keeps this game.
                    Ok(None) => {}
                    Err(error) => {
                        game.notify_important(format!("Could not start a new game. {error}"));
                    }
                }
            }
            // The finished game stays if the title screen cannot be shown.
            Some(client::AppRequest::MainMenu) => {
                let seed = mapgen::random_seed();
                match client::title_screen(&asset_context, seed, &mut game.preferences).await {
                    Ok(client::TitleChoice::Exit) => return,
                    Ok(client::TitleChoice::Load(simulation)) => {
                        game.replace_campaign(Game::from_simulation(*simulation));
                    }
                    Ok(client::TitleChoice::New(chosen)) => {
                        remember_world(&chosen);
                        let map = chosen.world.generate(chosen.seed);
                        let simulation =
                            sim::Simulation::new_chosen(map, &chosen.roster, chosen.rules);
                        game.replace_campaign(Game::from_simulation(simulation));
                    }
                    Err(error) => {
                        game.notify_important(format!("Could not open the main menu. {error}"));
                    }
                }
                buttons.clear();
            }
            // Handled by the game itself.
            Some(client::AppRequest::Retire) | None => {}
        }

        let music_cue = game
            .sim
            .music_cue_view(sim::HUMAN)
            .expect("human player has a music cue");
        music
            .update(
                music_cue.era,
                music_cue.culture_group,
                game.preferences.music().0,
                game.preferences.music().1,
            )
            .await;

        let review_position = ui_review.as_ref().and_then(|_| {
            let mut scene_start = 0;
            for &scene in &review_scenes {
                let duration = review_duration(scene);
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
        });
        let scene = review_position.map(|(scene, _, _)| scene);
        if let Some((scene, local_frame, phase)) = review_position {
            if local_frame == 0 {
                changed_page = false;
                sequence = client::UiReviewSequence::default();
                let started = std::time::Instant::now();
                game.prepare_ui_review(scene, sources.as_ref().unwrap());
                ui_profile.as_mut().unwrap().setup(
                    scene,
                    client::UI_REVIEW_SCENES[scene],
                    started.elapsed().as_secs_f64() * 1000.0,
                );
            } else {
                let started = std::time::Instant::now();
                let result = game.step_ui_review(scene, phase, &buttons, &assets, &mut sequence);
                let profile = ui_profile.as_mut().unwrap();
                profile.actions(scene, started.elapsed().as_secs_f64() * 1000.0);
                for (label, ok) in sequence.checks.drain(..) {
                    profile.check(scene, label, ok);
                }
                match result {
                    Ok(changed) => {
                        if phase == 6 || (phase == 7 && matches!(scene, 14 | 15)) {
                            changed_page = changed;
                        }
                    }
                    Err(error) => {
                        let _ = profile.finish(ui_review.as_ref().unwrap());
                        eprintln!(
                            "UI scenario {} failed: {error}",
                            client::UI_REVIEW_SCENES[scene]
                        );
                        std::process::exit(1);
                    }
                }
            }
        }
        let draw_started = ui_profile.as_ref().map(|_| std::time::Instant::now());
        game.update(&assets);
        buttons = game.draw(&assets);
        let sound_requests = game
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
                sound_requests,
                game.preferences.effects().0,
                game.preferences.effects().1,
            )
            .await;
        if let (Some(scene), Some(started)) = (scene, draw_started) {
            let profile = ui_profile.as_mut().unwrap();
            profile.draw(
                scene,
                started.elapsed().as_secs_f64() * 1000.0,
                game.border_cache_stats(&assets),
            );
            let valid = buttons.iter().all(|(rect, _)| {
                rect.x >= 0.0
                    && rect.y >= 0.0
                    && rect.right() <= screen_width() + 0.1
                    && rect.bottom() <= screen_height() + 0.1
            });
            profile.check(scene, "controls_inside_window", valid);
            if !valid {
                let _ = profile.finish(ui_review.as_ref().unwrap());
                eprintln!(
                    "UI controls outside window: {}",
                    client::UI_REVIEW_SCENES[scene]
                );
                std::process::exit(1);
            }
        }
        frame += 1;
        if smoke_test {
            if smoke_final_frame_pending {
                let result = if game.sim.is_over() {
                    "game over"
                } else {
                    "turn limit"
                };
                println!(
                    "Smoke test passed: rendered startup and post-turn state after processing {completed_smoke_turns} turn(s) ({result})"
                );
                break;
            }
            if !game.turn_busy() && !game.sim.is_over() && completed_smoke_turns < smoke_turns {
                game.perform_action(UiAction::EndTurn);
            }
            if completed_smoke_turns >= smoke_turns || game.sim.is_over() {
                smoke_final_frame_pending = true;
            }
        }
        if let Some(dir) = &ui_review {
            let (scene, _, phase) = review_position.expect("review scene is active");
            let next = phase == 8 && changed_page;
            let main_capture_phase = if scene == 13 { 8 } else { 5 };
            if phase == main_capture_phase || next {
                let started = std::time::Instant::now();
                let image = visual_test::capture_screen().unwrap_or_else(|error| {
                    let profile = ui_profile.as_mut().unwrap();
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
                let profile = ui_profile.as_mut().unwrap();
                let similarity = ui_baseline.as_ref().map(|baseline_dir| {
                    let baseline = Path::new(baseline_dir).join(&file);
                    let diff = Path::new(dir).join(format!(
                        "{}-diff.png",
                        file.strip_suffix(".png").unwrap_or(&file)
                    ));
                    visual_test::compare_capture(&output, &baseline, &diff).unwrap_or_else(
                        |error| {
                            profile.check(scene, "baseline_similarity", false);
                            let _ = profile.finish(dir);
                            eprintln!(
                                "Could not compare UI baseline for {}: {error}",
                                client::UI_REVIEW_SCENES[scene]
                            );
                            std::process::exit(1);
                        },
                    )
                });
                if let Some(score) = similarity {
                    let passed = score >= ui_min_similarity;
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
                            ui_min_similarity,
                            client::UI_REVIEW_SCENES[scene]
                        );
                        std::process::exit(1);
                    }
                }
                if matches!(scene, 31 | 32) {
                    let polar_edge_has_no_black_gaps =
                        game.ui_review_polar_edge_has_no_black_gaps(&image, scene == 31);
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
            if frame >= review_total_frames {
                if !ui_profile
                    .as_ref()
                    .unwrap()
                    .finish(dir)
                    .expect("Write visual review report")
                {
                    std::process::exit(1);
                }
                break;
            }
        }
        if let Some(path) = &screenshot_path
            && frame == 120
        {
            ensure_parent(path);
            visual_test::capture_screen()
                .unwrap_or_else(|error| {
                    eprintln!("Could not capture screenshot: {error}");
                    std::process::exit(1);
                })
                .export_png(path);
            break;
        }
        next_frame().await;
    }
}

/// Plays the scene on screen until the window or the game is closed.
async fn watch_scene(game: &mut Game, assets: &Assets, unit_sounds: &mut UnitSoundPlayer) {
    let mut buttons: Vec<(Rect, UiAction)> = Vec::new();
    loop {
        if let Err(error) = game.poll_background_turn(assets) {
            game.notify_important(format!("Turn failed. {error}"));
        }
        if !game.turn_busy() {
            game.handle_keyboard();
            game.handle_mouse(&buttons);
        }
        if let Some(client::AppRequest::Quit) = game.app_request.take() {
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
                game.preferences.effects().0,
                game.preferences.effects().1,
            )
            .await;
        next_frame().await;
    }
}

#[cfg(test)]
mod argument_tests {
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

    #[test]
    fn autosave_is_opt_in_and_requires_an_explicit_boolean() {
        for (values, expected) in [
            (vec!["game"], false),
            (vec!["game", "--autosave", "false"], false),
            (vec!["game", "--autosave", "true"], true),
        ] {
            let args: Vec<String> = values.into_iter().map(str::to_owned).collect();
            assert_eq!(parsed_autosave(&args).unwrap(), expected);
        }
        for values in [
            vec!["game", "--autosave"],
            vec!["game", "--autosave", "--seed", "42"],
            vec!["game", "--autosave", "yes"],
        ] {
            let args: Vec<String> = values.into_iter().map(str::to_owned).collect();
            assert!(parsed_autosave(&args).is_err());
        }
    }

    /// Mirrors Civ III behavior.
    #[test]
    fn map_size_argument_matches_native_presets_and_validates_custom_dimensions() {
        for (name, dimensions) in [
            ("tiny", (60, 60)),
            ("small", (80, 80)),
            ("standard", (100, 100)),
            ("large", (130, 130)),
            ("huge", (160, 160)),
        ] {
            let wrap = name.parse::<mapgen::MapSize>().unwrap().topology().unwrap();
            assert_eq!((wrap.width(), wrap.height()), dimensions);
        }
        assert_eq!(
            "80x60"
                .parse::<mapgen::MapSize>()
                .unwrap()
                .topology()
                .unwrap()
                .tile_count(),
            4800
        );
        for invalid in ["80", "81x60", "8x60", "513x60", "80xno", "giant"] {
            assert!(
                invalid.parse::<mapgen::MapSize>().is_err(),
                "accepted {invalid}"
            );
        }
    }

    #[test]
    fn automation_flags_cannot_silently_fall_back_to_interactive_play() {
        for values in [
            vec!["game", "--ui-review"],
            vec!["game", "--ui-review", "--seed", "42"],
        ] {
            let args: Vec<String> = values.into_iter().map(str::to_owned).collect();
            assert!(parsed_argument(&args, "--ui-review").is_err());
        }
        let args: Vec<String> = ["game", "--ui-review", "/tmp/review"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert_eq!(
            parsed_argument(&args, "--ui-review").unwrap(),
            Some("/tmp/review".into())
        );
    }

    #[test]
    fn smoke_turns_can_be_read_when_smoke_test_mode_is_selected() {
        let args: Vec<String> = ["game", "--smoke-test", "--smoke-turns", "3"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert_eq!(
            parsed_argument(&args, "--smoke-turns").unwrap(),
            Some("3".into())
        );
    }
}
