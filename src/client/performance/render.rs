//! Collected on the graphics thread, serialized on the desktop profile writer.
use crate::client::maps::map_layers::{MAP_LAYERS, MapLayer};
use macroquad::miniquad::render_stats;
use serde_json::{Value, json};
use std::{cell::RefCell, time::Instant};

const PREPARE: usize = MAP_LAYERS.len();
const FOG: usize = PREPARE + 1;
const UNITS: usize = FOG + 1;
const PASSES: usize = UNITS + 1;

#[derive(Default)]
pub(super) struct Frame {
    cpu_us: [u64; PASSES],
    animation_misses: u64,
    palette_misses: u64,
    ground_misses: u64,
    gpu: render_stats::Stats,
}

thread_local! {
    static CURRENT: RefCell<Option<Frame>> = const { RefCell::new(None) };
}

pub(super) fn begin() {
    render_stats::start();
    CURRENT.set(Some(Frame::default()));
}

pub(super) fn end() -> Frame {
    let mut frame = CURRENT.replace(Some(Frame::default())).unwrap_or_default();
    frame.gpu = render_stats::take();
    frame
}

pub(super) fn stop() {
    CURRENT.set(None);
    render_stats::stop();
}

pub(in crate::client) enum Miss {
    Animation,
    Palette,
    Ground,
}

pub(in crate::client) fn miss(kind: Miss) {
    CURRENT.with_borrow_mut(|current| {
        if let Some(frame) = current {
            match kind {
                Miss::Animation => frame.animation_misses += 1,
                Miss::Palette => frame.palette_misses += 1,
                Miss::Ground => frame.ground_misses += 1,
            }
        }
    });
}

pub(in crate::client) struct Timer(Option<Instant>);

impl Timer {
    pub(in crate::client) fn start() -> Self {
        Self(CURRENT.with_borrow(|frame| frame.is_some().then(Instant::now)))
    }
    fn lap(&mut self, index: usize) {
        if let Some(start) = &mut self.0 {
            let now = Instant::now();
            CURRENT.with_borrow_mut(|frame| {
                if let Some(frame) = frame {
                    frame.cpu_us[index] += (now - *start).as_micros() as u64;
                }
            });
            *start = now;
        }
    }
    pub(in crate::client) fn prepared(&mut self) {
        self.lap(PREPARE);
    }
    pub(in crate::client) fn layer(&mut self, layer: MapLayer) {
        self.lap(layer as usize);
    }
    pub(in crate::client) fn fog(&mut self) {
        self.lap(FOG);
    }
    pub(in crate::client) fn entities(&mut self) {
        self.lap(UNITS);
    }
}

impl Frame {
    pub(super) fn row(&self, busy: bool, frame_ms: f64, cache_bytes: Option<usize>) -> Value {
        let mut cpu = json!({
            "prepare": self.cpu_us[PREPARE], "fog": self.cpu_us[FOG], "entities": self.cpu_us[UNITS],
        });
        for layer in MAP_LAYERS {
            cpu[format!("{layer:?}")] = self.cpu_us[layer as usize].into();
        }
        json!({
            "kind": "render", "processing": busy, "frame_ms": frame_ms,
            "draws": self.gpu.draws, "texture_switches": self.gpu.texture_switches,
            "buffer_bytes": self.gpu.buffer_bytes, "texture_bytes": self.gpu.texture_bytes,
            "animation_misses": self.animation_misses, "palette_misses": self.palette_misses,
            "ground_misses": self.ground_misses, "animation_cache_bytes": cache_bytes,
            "rss_kib": cache_bytes.and_then(|_| resident_kib()), "map_cpu_us": cpu,
        })
    }
}

fn resident_kib() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        status
            .lines()
            .find_map(|s| s.strip_prefix("VmRSS:"))?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    }
    #[cfg(not(target_os = "linux"))]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_are_per_frame_and_disabled_after_stop() {
        begin();
        miss(Miss::Ground);
        miss(Miss::Animation);
        miss(Miss::Palette);
        let row = end().row(false, 12., Some(100));
        assert_eq!(row["ground_misses"], 1);
        assert_eq!(row["animation_misses"], 1);
        assert_eq!(row["palette_misses"], 1);
        assert_eq!(row["map_cpu_us"]["Roads"], 0);
        assert_eq!(end().ground_misses, 0);
        stop();
        assert!(Timer::start().0.is_none());
    }
}
