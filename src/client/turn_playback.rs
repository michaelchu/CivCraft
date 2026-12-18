//! Plays a finished turn out before the player gets the map back (owner's
//! order, 2026-12-15): our own go-to and automated units, which moved as our
//! turn ended, then each rival move and battle in view and in its own time,
//! with what is said over the map right after the event it describes, then the
//! new turn's popups one at a time, then the next unit to order. That unit
//! becomes active only when it can take orders.

use super::presentation::{
    Cue,
    pacing::{self, POPUP_GAP},
};
use super::{
    Assets, Game, HUMAN, PresentationEventView, Rect, Vec2, map_view, modes::Overlay,
    native_to_map, vec2, world,
};
use std::collections::VecDeque;

/// The view on its way to another tile.
#[derive(Clone, Copy)]
pub(super) struct Glide {
    from: Vec2,
    by: Vec2,
    began: f64,
    seconds: f64,
}

impl Glide {
    /// Where the view is at `now`, and whether it has arrived.
    fn at(&self, now: f64) -> (Vec2, bool) {
        let t = ((now - self.began) / self.seconds.max(0.001)).clamp(0.0, 1.0) as f32;
        let eased = t * t * (3.0 - 2.0 * t);
        (self.from + self.by * eased, t >= 1.0)
    }
}

/// The way from `from` to `to` in map coordinates, the short way round a map
/// `width` tiles wide.
fn way_round(from: Vec2, to: Vec2, width: f32) -> Vec2 {
    let delta = to - from;
    let across = map_view::shortest_wrapped_delta(delta.x - delta.y, width * 2.0);
    let down = delta.x + delta.y;
    vec2((across + down) * 0.5, (down - across) * 0.5)
}

/// The part of the window where an event is easy to see, clear of the panels.
fn comfortable(viewport: Rect) -> Rect {
    let (side, top, bottom) = (viewport.w * 0.1, viewport.h * 0.12, viewport.h * 0.24);
    Rect::new(
        viewport.x + side,
        viewport.y + top,
        viewport.w - side * 2.0,
        viewport.h - top - bottom,
    )
}

impl Game {
    /// Whether the map is closed to orders because a turn is still playing
    /// out. Its popups and the city screens they open take input as usual.
    pub(super) fn controls_locked(&self) -> bool {
        self.presentation.turn_flow.playing
            && self.screens.overlay == Overlay::None
            && self.play.selection.city.is_none()
    }

    /// Whether the last event or screen is too recent for the next popup, or
    /// for the turn to end by itself.
    pub(super) fn settling(&self) -> bool {
        self.presentation.turn_flow.playing || self.presentation.turn_flow.unsettled
    }

    /// Goes on to the next event of the turn playing out.
    pub(super) fn skip_event(&mut self) {
        self.presentation.playback.skip_current();
        self.presentation.unit_audio.cancel_scheduled = true;
    }

    /// Ends everything the turn still has to show on the map.
    pub(super) fn skip_events(&mut self) {
        self.presentation.playback.skip_all();
        self.presentation.unit_audio.cancel_scheduled = true;
    }

    /// Brings the view to a unit once what is playing has finished.
    pub(super) fn focus_after_playback(&mut self, x: i32, y: i32) {
        if self.presentation.playback.is_idle() && !self.settling() && !self.sim.has_visual_events()
        {
            self.focus_camera_on(x, y);
        } else {
            self.presentation.turn_flow.pending_focus = Some((x, y));
        }
    }

    /// Plays events by the stage clock, which stops while a screen is open.
    /// `own` is what our units did as the turn ended, and `turn` what the rest
    /// of it brought, which follows.
    pub(super) fn play_events(
        &mut self,
        mut own: VecDeque<PresentationEventView>,
        mut turn: VecDeque<PresentationEventView>,
        mut events: VecDeque<PresentationEventView>,
        now: f64,
        sound_unit: Option<crate::sim::UnitId>,
        assets: &Assets,
    ) {
        let said = |notice| self.caption_takes_time(notice);
        for moved in [&mut own, &mut turn] {
            pacing::pace(moved, said);
        }
        pacing::pace(&mut events, said);
        let paused = self.screens.overlay != Overlay::None || self.play.selection.city.is_some();
        let clock = self.presentation.stage_clock.tick(now, paused);
        let mut playback = std::mem::take(&mut self.presentation.playback);
        if !(own.is_empty() && turn.is_empty()) {
            playback.stage_turn(own, turn, clock);
        }
        // Show war declarations before rival moves and attacks begin playing.
        let hold_for_war_declaration = !paused
            && !self.turn_busy()
            && !playback.pending()
            && playback.holding()
            && self.has_urgent_war_declaration_news();
        if !hold_for_war_declaration {
            playback.release_next(clock);
        }
        playback.enqueue(events, clock);
        if !paused {
            playback.advance(clock, sound_unit, |event| self.cue(assets, event, clock));
        }
        self.presentation.playback = playback;
        self.glide_camera(clock);
    }

    /// Opens the next popup after a short quiet, and hands the map back once
    /// none is left.
    /// Returns whether the map has been quiet long enough for either.
    pub(super) fn follow_up(&mut self, now: f64) -> bool {
        let city_open = self.play.selection.city.is_some();
        let showing = self.presentation.playback.pending()
            || self.presentation.playback.holding()
            || self.screens.overlay != Overlay::None;
        let held = showing || self.turn_busy();
        // Working out the turn shows nothing, so no quiet has to follow it.
        if showing || city_open {
            self.presentation.turn_flow.quiet_since = now;
        }
        // The stage clock stops under an open city, so the gap is not waited
        // for there: a captured city's fate is asked over it.
        // Nor does a city we just founded keep its screen waiting.
        let quiet = now - self.presentation.turn_flow.quiet_since >= self.popup_gap()
            || self.play.city_panel.pending_city_view.is_some();
        self.presentation.turn_flow.unsettled = held || !quiet;
        let urgent_now = !city_open
            && !self.turn_busy()
            && self.screens.overlay == Overlay::None
            && ((self.has_urgent_war_declaration_news()
                && !(self.presentation.playback.pending()
                    && self.presentation.playback.holding()))
                || (self.has_urgent_city_loss_news()
                    && !self.presentation.playback.has_pending_rival_capture())
                || (!showing && self.has_immediate_feedback_news()));
        if urgent_now || (!held && (quiet || city_open)) {
            self.open_due_popup(now);
            if self.screens.overlay == Overlay::None {
                self.show_new_spaceship_parts();
            }
        }
        let open = self.screens.overlay != Overlay::None || self.play.selection.city.is_some();
        if open {
            self.presentation.turn_flow.unsettled = true;
        }
        let playing = self.presentation.turn_flow.playing;
        if playing && !held && quiet && !open {
            // A unit picked from a city's screen meanwhile keeps the focus.
            if let Some(unit) = self.presentation.turn_flow.opening_unit.take()
                && self.play.selection.active_unit().is_none()
            {
                self.activate_unit(unit);
            }
            self.presentation.turn_flow.playing = false;
            if let Some((x, y)) = self.presentation.turn_flow.pending_focus.take() {
                self.glide_to(x, y, pacing::PAN, self.presentation.stage_clock.time());
            }
        } else if !playing
            && !self.turn_busy()
            && self.presentation.playback.is_idle()
            && let Some((x, y)) = self.presentation.turn_flow.pending_focus.take()
        {
            self.focus_camera_on(x, y);
        }
        !held && quiet
    }

    /// The quiet before each popup: none in a UI review, which counts frames.
    fn popup_gap(&self) -> f64 {
        #[cfg(any(test, feature = "ui-review"))]
        if self.presentation.ceremonies.fixed_rolls {
            return 0.0;
        }
        POPUP_GAP
    }

    /// Brings the view to `event` if it is out of sight. Our own steps are
    /// not followed: out of sight, they are not worth the wait.
    fn cue(&mut self, assets: &Assets, event: &PresentationEventView, clock: f64) -> Cue {
        let here = Cue::Play { lead: 0.0 };
        let Some((x, y)) = pacing::place(event).filter(|_| event.duration() > 0.0) else {
            return here;
        };
        let centered = matches!(event, PresentationEventView::Caption { notice, .. }
            if self.caption_centers(assets, *notice) == Some(true));
        if !centered && self.in_view(x, y) {
            return here;
        }
        if matches!(event, PresentationEventView::Move { unit, .. } if unit.owner == HUMAN) {
            return Cue::Skip;
        }
        let lead = pacing::pan_seconds(event);
        self.glide_to(x, y, lead, clock);
        Cue::Play { lead }
    }

    fn in_view(&self, x: i32, y: i32) -> bool {
        let viewport = Self::viewport_rect();
        comfortable(viewport).contains(world::projected_screen_position(
            self.sim.map_wrap(),
            viewport,
            self.camera_overview_position(),
            self.play.map_camera.zoom,
            x,
            y,
        ))
    }

    fn glide_to(&mut self, x: i32, y: i32, seconds: f64, clock: f64) {
        let (map_x, map_y) = native_to_map(x, y);
        let from = self.play.map_camera.position;
        self.play.map_camera.glide = Some(Glide {
            from,
            by: way_round(
                from,
                vec2(map_x as f32, map_y as f32),
                self.sim.map_wrap().width() as f32,
            ),
            began: clock,
            seconds,
        });
    }

    fn glide_camera(&mut self, clock: f64) {
        if let Some(glide) = self.play.map_camera.glide {
            let (position, arrived) = glide.at(clock);
            self.play.map_camera.position = position;
            if arrived {
                self.play.map_camera.glide = None;
            }
            self.normalize_camera();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Command, UiAction};
    use super::*;
    use crate::sim::Simulation;

    fn game() -> Game {
        let mut game = Game::new(Simulation::new(crate::test_support::seeded_map()));
        game.perform_action(UiAction::DismissIntro);
        game.play.selection.city = None;
        game
    }

    #[test]
    fn the_view_takes_the_short_way_round_and_arrives_on_time() {
        // Ten tiles apart across the seam of a 100-tile map.
        let from = vec2(48.0, -47.0);
        let to = vec2(-47.0, 48.0);
        let by = way_round(from, to, 100.0);
        assert_eq!(by.x - by.y, 10.0);
        assert_eq!(by.x + by.y, 0.0);
        let glide = Glide {
            from,
            by,
            began: 2.0,
            seconds: 0.4,
        };
        assert_eq!(glide.at(2.0), (from, false));
        assert_eq!(glide.at(2.4), (from + by, true));
    }

    #[test]
    fn the_map_stays_locked_until_the_turns_popups_are_closed() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = crate::rules::TechEra::Modern;
        let completion = |wonder| super::super::wonder_splash::Completion {
            city: crate::sim::CityId::new(1),
            city_name: "Thebes".into(),
            wonder,
        };
        game.presentation
            .ceremonies
            .wonder_splashes
            .push_back(completion("Pyramids"));
        game.presentation.turn_flow.playing = true;
        game.presentation.turn_flow.quiet_since = 10.0;
        game.follow_up(10.1);
        assert!(game.controls_locked(), "the gap before the first popup");
        assert_eq!(game.screens.overlay, Overlay::None);
        game.follow_up(10.4);
        assert_eq!(game.screens.overlay, Overlay::WonderSplash);
        assert!(!game.controls_locked(), "the popup can be answered");
        assert!(!game.turn_ends_itself());

        game.follow_up(11.0);
        game.perform_action(UiAction::CloseWonderSplash);
        game.follow_up(11.1);
        assert!(game.controls_locked(), "another popup may follow");
        game.follow_up(11.4);
        assert!(!game.controls_locked() && !game.settling());
    }

    fn eruption(x: i32) -> VecDeque<PresentationEventView> {
        VecDeque::from([PresentationEventView::Eruption {
            x,
            y: 5,
            duration: 2.0,
        }])
    }

    #[test]
    fn a_turn_shows_our_moves_then_the_rivals_then_its_popups_then_the_next_unit() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = crate::rules::TechEra::Modern;
        let unit = game.sim.selectable_unit_ids_view().next().unwrap();
        game.set_unit_selection(Vec::new(), None);
        game.presentation
            .ceremonies
            .celebrations
            .push_back(super::super::celebration::Report {
                city: "Rome".into(),
                at: (5, 5),
                ended: false,
            });
        let flow = &mut game.presentation.turn_flow;
        flow.playing = true;
        flow.opening_unit = Some(unit);
        let playback = &mut game.presentation.playback;
        playback.stage_turn(eruption(5), eruption(7), 0.0);
        game.follow_up(1.0);
        assert_eq!(game.screens.overlay, Overlay::None, "our move is playing");
        // Esc ends our own moves; the rivals' are still to come.
        game.skip_events();
        game.follow_up(2.0);
        assert_eq!(game.screens.overlay, Overlay::None, "the rivals come first");
        game.presentation.playback.release_next(0.0);
        game.follow_up(3.0);
        assert_eq!(game.screens.overlay, Overlay::None, "a rival is moving");
        assert!(game.controls_locked());
        game.skip_events();
        game.follow_up(4.0);
        assert_eq!(game.screens.overlay, Overlay::Celebration);
        assert_eq!(game.play.selection.active_unit(), None, "not active yet");

        game.follow_up(5.0);
        game.perform_action(UiAction::CloseCelebration);
        game.follow_up(5.1);
        assert!(game.controls_locked());
        assert_eq!(
            game.play.selection.active_unit(),
            None,
            "not active while locked"
        );
        game.follow_up(5.4);
        assert!(!game.controls_locked());
        assert_eq!(game.play.selection.active_unit(), Some(unit));
    }

    #[test]
    fn a_turn_with_nothing_to_show_hands_over_the_next_unit_at_once() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = crate::rules::TechEra::Modern;
        let unit = game.sim.selectable_unit_ids_view().next().unwrap();
        game.follow_up(1.0);
        game.perform_action(UiAction::EndTurn);
        assert!(game.turn_busy());
        game.follow_up(5.0);
        game.presentation.turn_flow.background = None;
        game.set_unit_selection(Vec::new(), None);
        game.presentation.turn_flow.playing = true;
        game.presentation.turn_flow.opening_unit = Some(unit);
        game.follow_up(5.01);
        assert!(!game.controls_locked());
        assert_eq!(game.play.selection.active_unit(), Some(unit));
    }

    #[test]
    fn the_rivals_moves_wait_only_for_ours() {
        let mut playback = super::super::presentation::Playback::default();
        playback.stage_turn(eruption(5), eruption(7), 0.0);
        playback.release_next(1.0);
        assert!(playback.holding(), "our move is still playing");
        playback.skip_all();
        playback.release_next(1.0);
        assert!(!playback.holding() && playback.pending());
    }

    #[test]
    fn a_captured_citys_fate_waits_for_the_turns_events() {
        let mut game = game();
        game.sim.review_fixture().captured_city();
        game.presentation.ceremonies.seen_era = crate::rules::TechEra::Modern;
        game.presentation.turn_flow.playing = true;
        let playback = &mut game.presentation.playback;
        playback.stage_turn(VecDeque::new(), eruption(5), 0.0);
        game.follow_up(1.0);
        assert_eq!(game.screens.overlay, Overlay::None);
        game.presentation.playback.release_next(0.0);
        game.skip_events();
        game.follow_up(2.0);
        assert_eq!(game.screens.overlay, Overlay::Capture);
    }

    #[test]
    fn the_view_waits_for_our_move_before_going_to_the_next_unit() {
        let mut game = game();
        let (id, _) = game.sim.review_fixture().animation_setup(false);
        let before = game.play.map_camera.position;
        assert!(game.sim.apply(Command::MoveByDirection(id, 2)));
        game.focus_after_playback(3, 3);
        assert_eq!(game.play.map_camera.position, before);
        game.sim.take_presentation_event_views();
        game.follow_up(1.0);
        let (x, y) = native_to_map(3, 3);
        assert_eq!(game.play.map_camera.position, vec2(x as f32, y as f32));
    }

    #[test]
    fn a_war_declaration_opens_before_the_rivals_attacks_play() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = crate::rules::TechEra::Modern;
        game.open_advisor_prompt();
        game.presentation.ceremonies.prompts.clear();
        game.screens.overlay = Overlay::None;

        game.sim.review_fixture().rival_declares_war(1);
        game.presentation.turn_flow.playing = true;
        game.presentation
            .playback
            .stage_turn(VecDeque::new(), eruption(7), 0.0);

        game.follow_up(1.0);
        assert_eq!(game.screens.overlay, Overlay::AdvisorPrompt);
        assert!(game.presentation.playback.holding());
        assert!(!game.presentation.playback.pending());

        game.perform_action(UiAction::AnswerPrompt);
        assert_eq!(game.screens.overlay, Overlay::None);
        game.presentation.playback.release_next(1.0);
        assert!(game.presentation.playback.pending());
        game.follow_up(2.0);
        assert_eq!(game.screens.overlay, Overlay::None);
    }

    #[test]
    fn a_war_declaration_waits_for_our_own_moves_then_opens_before_rivals() {
        let mut game = game();
        game.presentation.ceremonies.seen_era = crate::rules::TechEra::Modern;
        game.open_advisor_prompt();
        game.presentation.ceremonies.prompts.clear();
        game.screens.overlay = Overlay::None;

        game.sim.review_fixture().rival_declares_war(1);
        game.presentation.turn_flow.playing = true;
        game.presentation
            .playback
            .stage_turn(eruption(5), eruption(7), 0.0);

        game.follow_up(1.0);
        assert_eq!(
            game.screens.overlay,
            Overlay::None,
            "our own move plays first"
        );
        game.skip_events();
        game.follow_up(2.0);
        assert_eq!(
            game.screens.overlay,
            Overlay::AdvisorPrompt,
            "war declaration opens before rival moves are released"
        );
        assert!(game.presentation.playback.holding());
    }
}
