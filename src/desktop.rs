//! Application entry point and runtime coordinator for CivCraft.
//!
//! Startup parses command-line options, chooses the map topology and
//! tileset, then either creates a new [`sim::ClientSimulation`] or restores one from
//! a campaign save. The same frame loop serves interactive play, screenshots,
//! and UI review captures; automated modes disable ordinary
//! input and autosaving so a run has reproducible side effects.
//!
//! Keep mode validation and shared initialization here. Gameplay rules belong
//! in `sim`, while rendering and user interaction belong in `client`.

use crate::world_setup::WorldSetup;
use crate::{client, mapgen, paths::ensure_parent, sim, visual_test};

#[cfg(any(test, feature = "ui-review"))]
mod review;
#[cfg(not(any(test, feature = "ui-review")))]
mod review_disabled;
#[cfg(not(any(test, feature = "ui-review")))]
use review_disabled as review;

use crate::client::{Assets, EffectsPlayer, Game, Mixer, MusicPlayer, UiAction};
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

/// Starts the game chosen in the menus, and keeps what Play Last World starts
/// again.
fn new_campaign(chosen: &client::NewGame, computers: Computers) -> Game {
    if let Err(error) = chosen.save(Path::new(crate::paths::LAST_WORLD_PATH)) {
        eprintln!("Could not remember this world. {error}");
    }
    let rules = chosen.rules;
    let map = chosen
        .world
        .generate_for(chosen.seed, &chosen.roster, rules.barbarians);
    computers.start(sim::ClientSimulation::new_chosen(
        map,
        &chosen.roster,
        rules,
    ))
}

/// Who plays the computer nations of the games this run starts (`--ai`).
/// A loaded save keeps its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Computers {
    #[default]
    Classic,
    /// Sonata with its Director.
    Sonata,
}

impl Computers {
    fn parse(args: &[String]) -> Result<Self, String> {
        let Some(name) = parsed_argument(args, "--ai")? else {
            return Ok(Self::Classic);
        };
        if args.iter().any(|arg| arg == "--load") {
            return Err("--ai is for new games; a loaded save keeps its own AI".to_owned());
        }
        match name.as_str() {
            "classic" => Ok(Self::Classic),
            "sonata" => Ok(Self::Sonata),
            _ => Err("--ai accepts classic or sonata".to_owned()),
        }
    }

    fn start(self, mut campaign: sim::ClientSimulation) -> Game {
        if self == Self::Sonata {
            campaign
                .seat_computers(civcraft_agents::AGENTS, "sonata-director")
                .expect("Sonata is registered");
        }
        Game::from_client_simulation(campaign)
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
    let computers = Computers::parse(&args).unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    let load = argument_value("--load");
    let tileset_name = argument_value("--tileset").unwrap_or_else(|| "civ3".to_owned());
    let map_generator = argument_value("--map-generator").map(|value| {
        value
            .parse::<mapgen::MapGenerator>()
            .unwrap_or_else(|error| {
                eprintln!("{error}");
                std::process::exit(2);
            })
    });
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
    let profile_path = argument_value("--desktop-profile");
    let screenshot_path = argument_value("--screenshot");
    if smoke_test && screenshot_path.is_some() {
        eprintln!("--smoke-test cannot be combined with --screenshot or --ui-review");
        std::process::exit(2);
    }
    let review = review::ReviewRequest::parse(&args, smoke_test, screenshot_path.is_some())
        .unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(2);
        });
    // Watching counts too: it must not read or write what the player has set.
    let automated = smoke_test || screenshot_path.is_some() || review.automated();
    if screenshot_path.is_some() || review.captures() {
        // Configure readback on the render thread before any screenshot frame.
        unsafe { get_internal_gl().quad_context.enable_screen_readback() };
    }
    let asset_context = client::AssetContext::from_env(!automated).unwrap_or_else(|error| {
        eprintln!("Could not configure assets: {error}");
        std::process::exit(2);
    });
    if review.capture_title(&asset_context).await {
        return;
    }
    let tileset = asset_context
        .select_tileset(&tileset_name)
        .unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(2);
        });
    let assets = Assets::new(&tileset, &asset_context).unwrap_or_else(|error| {
        eprintln!("Could not load {} tileset. {error}", tileset.name());
        std::process::exit(2);
    });
    let mut world = WorldSetup::default_for(if smoke_test {
        mapgen::MapSize::Tiny
    } else {
        mapgen::MapSize::Small
    });
    if let Some(generator) = map_generator {
        world.generator = generator;
    }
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
    let mut mixer = Mixer::open(&asset_context);
    let mut music = MusicPlayer::new(&asset_context, &mut mixer);
    let mut effects = EffectsPlayer::new(&asset_context, &mut mixer);
    let mut loaded = load.is_some();
    let mut game = if let Some(path) = load.as_deref() {
        let simulation =
            sim::ClientSimulation::load_campaign(Path::new(path), civcraft_agents::AGENTS)
                .unwrap_or_else(|error| {
                    eprintln!("Could not load campaign. {error}");
                    std::process::exit(1);
                });
        Game::from_client_simulation(simulation)
    } else if automated {
        computers.start(sim::ClientSimulation::new(world.generate(42)))
    } else {
        let choice = client::title_screen(
            &asset_context,
            mapgen::random_seed(),
            &mut preferences,
            &mut music,
            &mut effects,
        )
        .await
        .unwrap_or_else(|error| {
            eprintln!("Could not load the title screen. {error}");
            std::process::exit(2);
        });
        match choice {
            client::TitleChoice::Exit => return,
            client::TitleChoice::Load(simulation) => {
                loaded = true;
                Game::from_client_simulation(*simulation)
            }
            client::TitleChoice::New(chosen) => {
                world = chosen.world;
                new_campaign(&chosen, computers)
            }
        }
    };
    game.shell.preferences = preferences;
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
    // Declared before autosaves so the writer drains first at shutdown.
    let mut profile = profile_path.map(|path| {
        client::performance::Session::start(Path::new(&path)).unwrap_or_else(|error| {
            eprintln!("Could not start desktop profile at {path}. {error}");
            std::process::exit(2);
        })
    });
    // Started at the first save, since Preferences can turn auto-save on.
    let mut autosaves: Option<client::AutosaveWriter> = None;
    let mut buttons: Vec<(Rect, UiAction)> = Vec::new();
    let mut frame = 0_u32;
    let mut review = match review.start(&mut game, &assets, &mut effects).await {
        review::Start::Play => None,
        review::Start::Watched => return,
        review::Start::Gallery(run) => Some(run),
    };
    let mut saved_preferences = game.shell.preferences;
    let mut completed_smoke_turns = 0;
    let mut smoke_final_frame_pending = false;

    loop {
        if let Some(profile) = &mut profile {
            profile.frame(&mut game, Some(&assets));
        }
        let was_processing_turn = game.turn_busy();
        let completed_turn = match game.poll_background_turn(&assets) {
            Ok(completed) => completed,
            Err(error) => {
                if automated {
                    if let Some(review) = review.as_mut() {
                        review.turn_failed();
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
        if completed_turn && let Some(review) = review.as_mut() {
            review.turn_completed(&game);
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
                Some(writer) => {
                    writer.enqueue(game.autosave_path(), payload, game.autosave_timing())
                }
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
        if review.is_some() && was_processing_turn {
            game.update(&assets);
            buttons = game.draw(&assets);
            next_frame().await;
            continue;
        }
        if !automated {
            game.handle_keyboard();
            game.handle_mouse(&buttons);
        }
        match game.shell.app_request.take() {
            Some(client::AppRequest::Quit) => return,
            Some(client::AppRequest::NewGame) => {
                if let Some(profile) = &mut profile {
                    profile.pause();
                }
                match client::choose_new_game(
                    &asset_context,
                    mapgen::random_seed(),
                    &mut music,
                    &mut effects,
                    &game.shell.preferences,
                )
                .await
                {
                    Ok(Some(chosen)) => {
                        game.replace_campaign(new_campaign(&chosen, computers));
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
                if let Some(profile) = &mut profile {
                    profile.pause();
                }
                let seed = mapgen::random_seed();
                match client::title_screen(
                    &asset_context,
                    seed,
                    &mut game.shell.preferences,
                    &mut music,
                    &mut effects,
                )
                .await
                {
                    Ok(client::TitleChoice::Exit) => return,
                    Ok(client::TitleChoice::Load(simulation)) => {
                        game.replace_campaign(Game::from_client_simulation(*simulation));
                    }
                    Ok(client::TitleChoice::New(chosen)) => {
                        game.replace_campaign(new_campaign(&chosen, computers));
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
            .music_cue(sim::HUMAN)
            .expect("human player has a music cue");
        music.update(music_cue, game.talks_cue(), game.shell.preferences.music());

        if let Some(review) = review.as_mut() {
            review.before_draw(frame, &mut game, &buttons, &assets);
        }
        game.update(&assets);
        buttons = game.draw(&assets);
        if !automated {
            game.end_turn_if_done();
            // Written once the screen is closed, so X leaves the file alone.
            if !game.menu_open() && game.shell.preferences != saved_preferences {
                saved_preferences = game.shell.preferences;
                if let Err(error) = saved_preferences.save(preferences_path) {
                    game.notify_important(format!("Could not save preferences. {error}"));
                }
            }
        }
        game.play_sounds(&assets, &mut effects);
        if let Some(review) = review.as_mut() {
            review.after_draw(&game, &buttons, &assets);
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
        if let Some(review) = review.as_mut()
            && review.after_frame(frame, &game)
        {
            break;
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

#[cfg(test)]
mod argument_tests {
    use super::*;

    #[test]
    fn the_ai_flag_picks_who_plays_new_games() {
        let parse = |line: &str| {
            let args: Vec<_> = line.split(' ').map(str::to_owned).collect();
            Computers::parse(&args)
        };
        assert_eq!(parse("game"), Ok(Computers::Classic));
        assert_eq!(parse("game --ai classic"), Ok(Computers::Classic));
        assert_eq!(parse("game --ai sonata"), Ok(Computers::Sonata));
        for wrong in ["game --ai", "game --ai nobody", "game --ai sonata --load a"] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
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
            vec!["game", "--autosave", "--tileset", "civ3"],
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
            ("tiny", (30, 60)),
            ("small", (40, 80)),
            ("standard", (50, 100)),
            ("large", (65, 130)),
            ("huge", (80, 160)),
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
        for invalid in ["80", "80x61", "8x60", "513x60", "80xno", "giant"] {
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
            vec!["game", "--ui-review", "--tileset", "civ3"],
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
