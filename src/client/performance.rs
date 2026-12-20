//! Opt-in desktop wall-clock measurements. Only the writer sorts samples and writes JSONL.
pub(super) mod render;
use super::{Assets, Game};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{self, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const WINDOW: usize = 300;

enum Sample {
    Frame {
        busy: bool,
        elapsed: Duration,
        render: render::Frame,
        cache_bytes: Option<usize>,
    },
    Record(Value),
    Finish,
}

#[derive(Clone)]
pub(crate) struct Sink {
    sender: mpsc::SyncSender<Sample>,
    dropped: Arc<AtomicU64>,
}

impl Sink {
    fn send(&self, sample: Sample) {
        if self.sender.try_send(sample).is_err() {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
    pub(super) fn record(&self, row: Value) {
        self.send(Sample::Record(row));
    }
}

pub(crate) struct Session {
    sink: Sink,
    writer: Option<thread::JoinHandle<io::Result<()>>>,
    previous: Option<(Instant, bool)>,
    frames: usize,
}

impl Session {
    pub(crate) fn start(path: &Path) -> io::Result<Self> {
        let file = File::create_new(path)?;
        let (sender, receiver) = mpsc::sync_channel(1024);
        let dropped = Arc::new(AtomicU64::new(0));
        let losses = Arc::clone(&dropped);
        let writer = thread::Builder::new()
            .name("desktop-profile".into())
            .spawn(move || write_samples(file, receiver, &losses))?;
        Ok(Self {
            sink: Sink { sender, dropped },
            writer: Some(writer),
            previous: None,
            frames: 0,
        })
    }

    pub(crate) fn frame(&mut self, game: &mut Game, assets: Option<&Assets>) {
        // A loaded or restarted game can replace the entire client state.
        if game.profile.is_none() {
            game.profile = Some(self.sink.clone());
            self.previous = None;
            self.sink.record(json!({
                "kind": "campaign", "seed": game.world_seed(), "turn": game.sim.turn_view(),
                "width": game.map_wrap().width(), "height": game.map_wrap().height()
            }));
        }
        let now = Instant::now();
        if let Some((start, busy)) = self.previous.replace((now, game.turn_busy())) {
            self.sink.send(Sample::Frame {
                busy,
                elapsed: now - start,
                render: render::end(),
                cache_bytes: self
                    .frames
                    .is_multiple_of(60)
                    .then_some(assets)
                    .flatten()
                    .map(|a| a.art_tileset.animation_cache_bytes()),
            });
            self.frames += 1;
        } else {
            self.frames = 0;
            render::begin();
        }
    }

    pub(crate) fn pause(&mut self) {
        render::stop();
        self.previous = None;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        render::stop();
        // Only shutdown waits. Other senders may still exist on the frozen game.
        let _ = self.sink.sender.send(Sample::Finish);
        match self.writer.take().unwrap().join() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => eprintln!("Desktop profile write failed. {error}"),
            Err(_) => eprintln!("Desktop profile writer panicked."),
        }
    }
}

pub(super) fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn distribution(samples: &mut [Duration]) -> Value {
    if samples.is_empty() {
        return Value::Null;
    }
    samples.sort_unstable();
    let p = |percent: usize| ms(samples[(samples.len() * percent).div_ceil(100) - 1]);
    let slow = &samples[samples.len() - samples.len().div_ceil(100)..];
    let seconds = slow.iter().map(Duration::as_secs_f64).sum::<f64>();
    let low = (seconds > 0.).then(|| slow.len() as f64 / seconds);
    json!({"low_1pct_fps":low,"count":samples.len(),"p50_ms":p(50),"p95_ms":p(95),"p99_ms":p(99),"max_ms":p(100)})
}

fn write_samples(
    mut file: File,
    receiver: mpsc::Receiver<Sample>,
    dropped: &AtomicU64,
) -> io::Result<()> {
    let mut busy = Vec::new();
    let mut idle = Vec::new();
    for sample in receiver {
        let finish = matches!(sample, Sample::Finish);
        let boundary = matches!(&sample, Sample::Record(row) if row["kind"] == "campaign");
        if let Sample::Frame {
            busy: processing,
            elapsed,
            ref render,
            cache_bytes,
        } = sample
        {
            writeln!(file, "{}", render.row(processing, ms(elapsed), cache_bytes))?;
            if processing {
                busy.push(elapsed);
            } else {
                idle.push(elapsed);
            }
        }
        let count = idle.len() + busy.len();
        if count == WINDOW || (count > 0 && (finish || boundary)) {
            writeln!(
                file,
                "{}",
                json!({
                    "kind": "frames", "processing": distribution(&mut busy),
                    "interactive": distribution(&mut idle)
                })
            )?;
            busy.clear();
            idle.clear();
        }
        if let Sample::Record(row) = sample {
            writeln!(file, "{row}")?;
        }
        if finish {
            break;
        }
    }
    writeln!(
        file,
        "{}",
        json!({"kind": "end", "dropped_samples": dropped.load(Ordering::Relaxed)})
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_full_sample_queue_drops_instead_of_blocking_the_ui() {
        let (sender, _receiver) = mpsc::sync_channel(1);
        let sink = Sink {
            sender,
            dropped: Arc::default(),
        };
        for _ in 0..3 {
            sink.send(Sample::Frame {
                render: Default::default(),
                cache_bytes: None,
                busy: false,
                elapsed: Duration::ZERO,
            });
        }
        assert_eq!(sink.dropped.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn windows_flush_at_capacity_campaign_change_and_shutdown() {
        let path = std::env::temp_dir().join(format!("civ-frames-{}.jsonl", std::process::id()));
        let session = Session::start(&path).unwrap();
        for _ in 0..=WINDOW {
            session.sink.send(Sample::Frame {
                render: Default::default(),
                cache_bytes: None,
                busy: true,
                elapsed: Duration::from_millis(20),
            });
        }
        session.sink.record(json!({"kind":"campaign"}));
        session.sink.send(Sample::Frame {
            render: Default::default(),
            cache_bytes: None,
            busy: false,
            elapsed: Duration::from_millis(12),
        });
        drop(session);
        let contents = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let rows: Vec<Value> = contents
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            rows.iter().filter(|r| r["kind"] == "render").count(),
            WINDOW + 2
        );
        let rows: Vec<_> = rows.iter().filter(|r| r["kind"] != "render").collect();
        assert_eq!(rows[0]["processing"]["count"], WINDOW);
        assert_eq!(rows[1]["processing"]["count"], 1);
        assert_eq!(rows[2]["kind"], "campaign");
        assert_eq!(rows[3]["interactive"]["count"], 1);
        assert_eq!(rows[4]["dropped_samples"], 0);
    }

    #[test]
    fn nearest_rank_percentiles_include_long_frames() {
        let mut samples: Vec<_> = (1..=100).rev().map(Duration::from_millis).collect();
        assert_eq!(
            distribution(&mut samples),
            json!({"low_1pct_fps":10.0,"count":100,"p50_ms":50.0,"p95_ms":95.0,"p99_ms":99.0,"max_ms":100.0})
        );
        assert_eq!(distribution(&mut []), Value::Null);
    }
}
