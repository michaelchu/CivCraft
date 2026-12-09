//! Effect animations: bombs, SAM/SDI, disorder smoke, volcanoes, fireworks, trajectories.
use super::ArtTileset;
use super::pcx::UnitTeamPalette;
use super::sprite::nearest_texture;
use super::theme::Theme;
use crate::client::asset_error::{AssetError, AssetResult};
use crate::client::{
    DrawTextureParams, Image, Rect, Texture2D, Vec2, WHITE, WORLD_ART_SCALE, draw_texture_ex, vec2,
};
use std::fs;

/// The hit clips in the order they take turns, then the two misses.
const TRAJECTORY_CLIPS: [&str; 6] = ["hit", "hit2", "hit3", "hit5", "miss", "water miss"];

fn trajectory_clip(trajectory: crate::sim::Trajectory) -> usize {
    match trajectory {
        crate::sim::Trajectory::Hit(clip) => usize::from(clip % crate::sim::Trajectory::HIT_CLIPS),
        crate::sim::Trajectory::MissLand => 4,
        crate::sim::Trajectory::MissWater => 5,
    }
}

/// Civ III effect animation data.
struct EffectAnimation {
    texture: Texture2D,
    width: f32,
    height: f32,
    original_width: f32,
    original_height: f32,
    offset_left: f32,
    offset_top: f32,
    direction_count: usize,
    frame_count: usize,
    frame_columns: usize,
    frame_rows: usize,
    duration_seconds: f64,
    /// The FLC's own delay between frames, for effects that loop.
    frame_seconds: f64,
}

/// Which frame of a looping animation shows `elapsed` seconds into play.
fn looping_frame(elapsed: f64, frame_seconds: f64, frame_count: usize) -> usize {
    (elapsed.max(0.0) / frame_seconds.max(0.001)) as usize % frame_count.max(1)
}

/// Civ III's two fireworks clips: one bursts red, the other blue and white.
const FIREWORKS_CLIPS: [&str; 2] = ["FireworksDefault", "Fireworks"];

/// The two clips to alternate. A mod may bring only one, which then follows
/// itself.
fn taking_turns<T: Copy>(clips: [Option<T>; 2]) -> Option<[T; 2]> {
    let either = clips[0].or(clips[1])?;
    Some(clips.map(|clip| clip.unwrap_or(either)))
}

/// How far below their own place the bursts are drawn, in art pixels, so that
/// they pop just over the buildings.
const FIREWORKS_DROP: f32 = 32.0;

/// Which of two looping clips shows `elapsed` seconds into play, and which of
/// its frames. Each is `(seconds per frame, frames)`; they take turns.
fn alternating_frame(elapsed: f64, clips: [(f64, usize); 2]) -> (usize, usize) {
    let lasts = clips.map(|(seconds, frames)| seconds * frames as f64);
    let into = elapsed.max(0.0) % (lasts[0] + lasts[1]).max(0.001);
    let (clip, into) = if into < lasts[0] {
        (0, into)
    } else {
        (1, into - lasts[0])
    };
    (clip, looping_frame(into, clips[clip].0, clips[clip].1))
}

/// The decoder gives smoke pixels as see-through white, which suits gun
/// smoke. Civ III burns a rioting city with dark smoke.
fn darken_smoke(image: &mut Image) {
    for pixel in image.get_image_data_mut() {
        if pixel[..3] == [255, 255, 255] {
            pixel[..3].copy_from_slice(&[58, 56, 60]);
        }
    }
}

/// Where an effect takes the palette entries that unit art tints.
#[derive(Clone, Copy)]
enum EffectColors<'a> {
    /// From a team palette, or left see-through when there is none.
    Team(Option<&'a [[u8; 3]; 256]>),
    /// From the clip itself.
    Own,
    /// From each frame's palette, for light that changes colour.
    Glow,
}

fn load_optional_effect_animation(
    media: &crate::client::media::MediaResolver,
    relative_path: &str,
    colors: EffectColors,
    adjust: fn(&mut Image),
) -> AssetResult<Option<EffectAnimation>> {
    let Some(found) = media.lookup(relative_path)? else {
        return Ok(None);
    };
    let bytes = fs::read(&found.path)
        .map_err(|error| AssetError::io("read animation", &found.path, error))?;
    let flic = crate::client::flc::decode_flic(&bytes)
        .map_err(|error| AssetError::decode(&found.path, error))?;
    let mut image = match colors {
        EffectColors::Team(Some(palette)) => flic.team_color_atlas(palette),
        EffectColors::Team(None) => flic.image_atlases().map(|(base, _)| base),
        EffectColors::Own => flic.team_color_atlas(&flic.palette),
        EffectColors::Glow => flic.glow_atlas(),
    }
    .map_err(|error| AssetError::decode(&found.path, error))?;
    adjust(&mut image);
    let texture = nearest_texture(&image);
    let direction_count = flic.animations.len().max(1);
    let frame_count = flic.animations[0].len().max(1);
    let frame_columns = frame_count.min((4096 / flic.width.max(1)).max(1));
    let frame_rows = frame_count.div_ceil(frame_columns);
    // Civ III's Bombs.INI and Sam.INI both use Normal Speed=175 / Timing=0.5s.
    // Scale raw FLC frame delay into a crisp 0.55..=0.85s visual clip.
    let raw_seconds = (flic.animation_speed as f64 / 1000.0) * frame_count as f64;
    let duration_seconds = (raw_seconds * 0.5).clamp(0.55, 0.85);
    Ok(Some(EffectAnimation {
        texture,
        width: flic.width as f32,
        height: flic.height as f32,
        original_width: flic.original_width.max(flic.width) as f32,
        original_height: flic.original_height.max(flic.height) as f32,
        offset_left: flic.offset_left as f32,
        offset_top: flic.offset_top as f32,
        direction_count,
        frame_count,
        frame_columns,
        frame_rows,
        duration_seconds,
        frame_seconds: flic.animation_speed as f64 / 1000.0,
    }))
}

/// The bomb, SAM, SDI, disorder, volcano, firework and trajectory clips.
pub(super) struct EffectArt {
    bomb_effect: Option<EffectAnimation>,
    sam_effect: Option<EffectAnimation>,
    sdi_effect: Option<EffectAnimation>,
    disorder_effect: Option<EffectAnimation>,
    eruption_effect: Option<EffectAnimation>,
    volcano_smoke_effect: Option<EffectAnimation>,
    fireworks: [Option<EffectAnimation>; 2],
    trajectories: [Option<EffectAnimation>; 6],
}

pub(super) fn load_effect_art(
    theme: &Theme,
    unit_team_palettes: &[UnitTeamPalette],
) -> AssetResult<EffectArt> {
    let default_team_palette = unit_team_palettes.first();
    let base_media = theme.media.base_policy();
    let bomb_effect = load_optional_effect_animation(
        &base_media,
        "Art/Animations/Bombs/Bomb.flc",
        EffectColors::Team(default_team_palette),
        |_| {},
    )?;
    let sam_effect = load_optional_effect_animation(
        &base_media,
        "Art/Animations/SAM/SamAttackA.flc",
        EffectColors::Team(default_team_palette),
        |_| {},
    )?;
    let sdi_effect = load_optional_effect_animation(
        &base_media,
        "Art/Animations/SDI/Laser.flc",
        EffectColors::Team(default_team_palette),
        |_| {},
    )?;
    let disorder_effect = load_optional_effect_animation(
        &base_media,
        "Art/Animations/Disorder/CivilDisorder.flc",
        EffectColors::Team(None),
        darken_smoke,
    )?;
    // Both volcano clips come with Conquests.
    let eruption_effect = load_optional_effect_animation(
        &theme.media,
        "Art/Animations/Eruption/eruption.flc",
        EffectColors::Own,
        |_| {},
    )?;
    let volcano_smoke_effect = load_optional_effect_animation(
        &theme.media,
        "Art/Animations/Smolder/Volcano smoke.flc",
        EffectColors::Own,
        |_| {},
    )?;
    let mut fireworks: [Option<EffectAnimation>; 2] = Default::default();
    for (effect, name) in fireworks.iter_mut().zip(FIREWORKS_CLIPS) {
        *effect = load_optional_effect_animation(
            &base_media,
            &format!("Art/Animations/Fireworks/{name}.flc"),
            EffectColors::Glow,
            |_| {},
        )?;
    }
    // The trajectory clips come with Play the World.
    let mut trajectories: [Option<EffectAnimation>; 6] = Default::default();
    for (effect, name) in trajectories.iter_mut().zip(TRAJECTORY_CLIPS) {
        *effect = load_optional_effect_animation(
            &theme.media,
            &format!("Art/Animations/Trajectory/{name}.flc"),
            EffectColors::Own,
            |_| {},
        )?;
    }
    Ok(EffectArt {
        bomb_effect,
        sam_effect,
        sdi_effect,
        disorder_effect,
        eruption_effect,
        volcano_smoke_effect,
        fireworks,
        trajectories,
    })
}

impl EffectArt {
    fn draw_effect_animation(
        effect: &EffectAnimation,
        facing: u8,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) {
        let direction = if usize::from(facing) < effect.direction_count {
            usize::from(facing)
        } else {
            0
        };
        let frame = ((progress.clamp(0.0, 1.0) * effect.frame_count as f32).floor() as usize)
            .min(effect.frame_count.saturating_sub(1));
        let source = Rect::new(
            (frame % effect.frame_columns) as f32 * effect.width,
            (direction * effect.frame_rows + frame / effect.frame_columns) as f32 * effect.height,
            effect.width,
            effect.height,
        );
        let scale = WORLD_ART_SCALE * zoom;
        let size = vec2(effect.width * scale, effect.height * scale);
        let position = center
            - vec2(
                effect.original_width * scale,
                effect.original_height * scale,
            ) * 0.5
            + vec2(effect.offset_left * scale, effect.offset_top * scale);
        draw_texture_ex(
            &effect.texture,
            position.x,
            position.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                source: Some(source),
                ..Default::default()
            },
        );
    }

    fn draw_volcano_smoke(&self, elapsed: f64, center: Vec2, zoom: f32) {
        if let Some(effect) = self.volcano_smoke_effect.as_ref() {
            Self::draw_looping(effect, elapsed, center, zoom);
        }
    }

    fn draw_eruption(&self, progress: f32, center: Vec2, zoom: f32) {
        if let Some(effect) = self.eruption_effect.as_ref() {
            Self::draw_effect_animation(effect, 0, progress, center, zoom);
        }
    }

    fn eruption_duration_seconds(&self) -> Option<f64> {
        self.eruption_effect
            .as_ref()
            .map(|effect| effect.frame_seconds * effect.frame_count as f64)
    }

    /// Civ III's smoke and fire over a city in civil disorder.
    fn draw_disorder_smoke(&self, elapsed: f64, center: Vec2, zoom: f32) {
        let Some(effect) = self.disorder_effect.as_ref() else {
            return;
        };
        Self::draw_looping(effect, elapsed, center, zoom);
    }

    fn draw_looping(effect: &EffectAnimation, elapsed: f64, center: Vec2, zoom: f32) {
        let frame = looping_frame(elapsed, effect.frame_seconds, effect.frame_count);
        // Aim at the middle of the frame's slot: draw_effect_animation floors.
        let progress = (frame as f32 + 0.5) / effect.frame_count as f32;
        Self::draw_effect_animation(effect, 0, progress, center, zoom);
    }

    fn draw_bomb_effect(&self, facing: u8, progress: f32, center: Vec2, zoom: f32) -> bool {
        let Some(effect) = self.bomb_effect.as_ref() else {
            return false;
        };
        Self::draw_effect_animation(effect, facing, progress, center, zoom);
        true
    }

    /// Bursts that repeat over a celebrating city, with the clips' own pauses.
    fn draw_fireworks(&self, elapsed: f64, center: Vec2, zoom: f32) {
        let Some(effects) = taking_turns(self.fireworks.each_ref().map(Option::as_ref)) else {
            return;
        };
        let (clip, frame) = alternating_frame(
            elapsed,
            effects.map(|effect| (effect.frame_seconds, effect.frame_count)),
        );
        let effect = effects[clip];
        let center = center + vec2(0.0, FIREWORKS_DROP * WORLD_ART_SCALE * zoom);
        // Aim at the middle of the frame's slot: draw_effect_animation floors.
        let progress = (frame as f32 + 0.5) / effect.frame_count as f32;
        Self::draw_effect_animation(effect, 0, progress, center, zoom);
    }

    fn draw_trajectory(
        &self,
        trajectory: crate::sim::Trajectory,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) -> bool {
        let Some(effect) = self.trajectories[trajectory_clip(trajectory)].as_ref() else {
            return false;
        };
        Self::draw_effect_animation(effect, 0, progress, center, zoom);
        true
    }

    fn trajectory_duration_seconds(&self, trajectory: crate::sim::Trajectory) -> Option<f64> {
        self.trajectories[trajectory_clip(trajectory)]
            .as_ref()
            .map(|effect| effect.duration_seconds)
    }

    fn draw_sam_effect(&self, facing: u8, progress: f32, center: Vec2, zoom: f32) -> bool {
        let Some(effect) = self.sam_effect.as_ref() else {
            return false;
        };
        Self::draw_effect_animation(effect, facing, progress, center, zoom);
        true
    }

    fn sam_effect_duration_seconds(&self) -> Option<f64> {
        self.sam_effect
            .as_ref()
            .map(|effect| effect.duration_seconds)
    }

    fn draw_sdi_effect(&self, facing: u8, progress: f32, center: Vec2, zoom: f32) -> bool {
        let Some(effect) = self.sdi_effect.as_ref() else {
            return false;
        };
        Self::draw_effect_animation(effect, facing, progress, center, zoom);
        true
    }

    fn sdi_effect_duration_seconds(&self) -> Option<f64> {
        self.sdi_effect
            .as_ref()
            .map(|effect| effect.duration_seconds)
    }
}

impl ArtTileset {
    pub(in crate::client) fn draw_volcano_smoke(&self, elapsed: f64, center: Vec2, zoom: f32) {
        self.effects.draw_volcano_smoke(elapsed, center, zoom)
    }

    pub(in crate::client) fn draw_eruption(&self, progress: f32, center: Vec2, zoom: f32) {
        self.effects.draw_eruption(progress, center, zoom)
    }

    pub(in crate::client) fn eruption_duration_seconds(&self) -> Option<f64> {
        self.effects.eruption_duration_seconds()
    }

    /// Civ III's smoke and fire over a city in civil disorder.
    pub(in crate::client) fn draw_disorder_smoke(&self, elapsed: f64, center: Vec2, zoom: f32) {
        self.effects.draw_disorder_smoke(elapsed, center, zoom)
    }

    pub(in crate::client) fn draw_bomb_effect(
        &self,
        facing: u8,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) -> bool {
        self.effects
            .draw_bomb_effect(facing, progress, center, zoom)
    }

    /// Bursts that repeat over a celebrating city, with the clips' own pauses.
    pub(in crate::client) fn draw_fireworks(&self, elapsed: f64, center: Vec2, zoom: f32) {
        self.effects.draw_fireworks(elapsed, center, zoom)
    }

    pub(in crate::client) fn draw_trajectory(
        &self,
        trajectory: crate::sim::Trajectory,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) -> bool {
        self.effects
            .draw_trajectory(trajectory, progress, center, zoom)
    }

    pub(in crate::client) fn trajectory_duration_seconds(
        &self,
        trajectory: crate::sim::Trajectory,
    ) -> Option<f64> {
        self.effects.trajectory_duration_seconds(trajectory)
    }

    pub(in crate::client) fn draw_sam_effect(
        &self,
        facing: u8,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) -> bool {
        self.effects.draw_sam_effect(facing, progress, center, zoom)
    }

    pub(in crate::client) fn sam_effect_duration_seconds(&self) -> Option<f64> {
        self.effects.sam_effect_duration_seconds()
    }

    pub(in crate::client) fn draw_sdi_effect(
        &self,
        facing: u8,
        progress: f32,
        center: Vec2,
        zoom: f32,
    ) -> bool {
        self.effects.draw_sdi_effect(facing, progress, center, zoom)
    }

    pub(in crate::client) fn sdi_effect_duration_seconds(&self) -> Option<f64> {
        self.effects.sdi_effect_duration_seconds()
    }
}

#[cfg(test)]
mod tests {
    use crate::client::{Color, Image};

    #[test]
    fn disorder_smoke_turns_dark_and_keeps_its_shape_and_fire() {
        let mut image = Image::gen_image_color(2, 1, Color::from_rgba(255, 255, 255, 128));
        image.get_image_data_mut()[1] = [240, 181, 58, 255];
        super::darken_smoke(&mut image);
        assert_eq!(image.get_image_data()[0], [58, 56, 60, 128]);
        assert_eq!(image.get_image_data()[1], [240, 181, 58, 255]);
    }

    #[test]
    fn a_looping_effect_steps_through_its_frames_and_starts_over() {
        assert_eq!(super::looping_frame(0.0, 0.1, 20), 0);
        assert_eq!(super::looping_frame(0.25, 0.1, 20), 2);
        assert_eq!(super::looping_frame(2.05, 0.1, 20), 0);
        assert_eq!(super::looping_frame(1.0, 0.0, 0), 0);
    }

    #[test]
    fn a_lone_fireworks_clip_plays_by_itself() {
        use super::taking_turns;
        assert_eq!(taking_turns([Some(1), Some(2)]), Some([1, 2]));
        assert_eq!(taking_turns([None, Some(2)]), Some([2, 2]));
        assert_eq!(taking_turns([Some(1), None]), Some([1, 1]));
        assert_eq!(taking_turns::<u8>([None, None]), None);
    }

    #[test]
    fn two_clips_take_turns_each_at_its_own_pace() {
        let clips = [(0.1, 10), (0.2, 5)];
        assert_eq!(super::alternating_frame(0.05, clips), (0, 0));
        assert_eq!(super::alternating_frame(0.95, clips), (0, 9));
        assert_eq!(super::alternating_frame(1.05, clips), (1, 0));
        assert_eq!(super::alternating_frame(1.95, clips), (1, 4));
        assert_eq!(super::alternating_frame(2.05, clips), (0, 0));
    }
}
