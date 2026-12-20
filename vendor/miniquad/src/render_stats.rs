//! Optional submission counters for the calling render thread. These count
//! Miniquad requests, independent of any driver-side batching or compression.
use crate::TextureId;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Submitted draw calls, including one per instanced draw.
    pub draws: u64,
    /// Changes in texture slot zero between consecutive draws. The first
    /// draw in each sample establishes the initial texture.
    pub texture_switches: u64,
    /// Vertex and index payloads, excluding empty allocations and uniforms.
    pub buffer_bytes: u64,
    /// Initial texture pixels and updates, excluding empty allocations.
    pub texture_bytes: u64,
}

#[derive(Clone, Copy, Default)]
struct Frame {
    stats: Stats,
    bound: Option<TextureId>,
    previous: Option<TextureId>,
}

thread_local! {
    static FRAME: Cell<Option<Frame>> = const { Cell::new(None) };
}

/// Begin measuring on this thread, discarding any previous sample.
pub fn start() {
    FRAME.with(|slot| slot.set(Some(Frame::default())));
}

/// Disable measurement on the calling thread.
pub fn stop() {
    FRAME.with(|slot| slot.set(None));
}

/// Return the current sample and begin the next. Returns zeroes if disabled.
pub fn take() -> Stats {
    FRAME.with(|slot| {
        let Some(frame) = slot.get() else {
            return Stats::default();
        };
        slot.set(Some(Frame {
            bound: frame.bound,
            ..Frame::default()
        }));
        frame.stats
    })
}

#[inline]
fn record(update: impl FnOnce(&mut Frame)) {
    FRAME.with(|slot| {
        if let Some(mut frame) = slot.get() {
            update(&mut frame);
            slot.set(Some(frame));
        }
    });
}

#[inline]
pub(crate) fn bindings(textures: &[TextureId]) {
    record(|frame| frame.bound = textures.first().copied());
}

#[inline]
pub(crate) fn draw() {
    record(|frame| {
        if frame.stats.draws > 0 && frame.bound != frame.previous {
            frame.stats.texture_switches += 1;
        }
        frame.previous = frame.bound;
        frame.stats.draws += 1;
    });
}

#[inline]
pub(crate) fn buffer(bytes: usize) {
    record(|frame| frame.stats.buffer_bytes += bytes as u64);
}

#[inline]
pub(crate) fn texture(bytes: usize) {
    record(|frame| frame.stats.texture_bytes += bytes as u64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_opt_in_and_reset_independently() {
        draw();
        texture(32);
        assert_eq!(take(), Stats::default());
        start();
        buffer(40);
        buffer(12);
        texture(128);
        texture(16);
        assert_eq!(
            take(),
            Stats {
                buffer_bytes: 52,
                texture_bytes: 144,
                ..Stats::default()
            }
        );
        assert_eq!(take(), Stats::default());
    }

    #[test]
    fn count_only_primary_texture_transitions_between_draws() {
        let a = TextureId::from_raw_id(crate::RawId::OpenGl(1));
        let b = TextureId::from_raw_id(crate::RawId::OpenGl(2));
        start();
        bindings(&[a, b]);
        draw();
        bindings(&[b]);
        bindings(&[a, a]);
        draw();
        bindings(&[b]);
        draw();
        draw();
        let sample = take();
        assert_eq!(sample.draws, 4);
        assert_eq!(sample.texture_switches, 1);
        bindings(&[a]);
        draw();
        assert_eq!(take().texture_switches, 0);
    }
}
