//! Prepare one likely next clip at a time. The worker owns file data and CPU
//! pixels only. A draw never waits for it, even when it needs the same role.
use super::{
    AssetError, AssetResult, Image, RenderedUnitView, UNIT_ART_CACHE_BYTES, UNIT_ART_CACHE_LIMIT,
    UnitArtAction, UnitDress, UnitKind, UnitSprites, UnitTeamPalette,
};
use crate::client::flc::{Flic, decode_flic};
use std::{
    cell::OnceCell,
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
};

pub(super) enum Images {
    Team(u8, Image),
    Untinted(Image, Image),
}

pub(super) struct Prepared {
    pub flic: Flic,
    pub images: Images,
}

impl Prepared {
    pub fn load(path: &Path, team: Option<(u8, &UnitTeamPalette)>) -> AssetResult<Self> {
        let bytes =
            fs::read(path).map_err(|error| AssetError::io("read animation", path, error))?;
        Self::decode(path, &bytes, team)
    }

    fn decode(
        path: &Path,
        bytes: &[u8],
        team: Option<(u8, &UnitTeamPalette)>,
    ) -> AssetResult<Self> {
        let flic = decode_flic(bytes).map_err(|error| AssetError::decode(path, error))?;
        let images = match team {
            Some((index, palette)) => flic
                .team_color_atlas(palette)
                .map(|image| Images::Team(index, image)),
            None => flic
                .image_atlases()
                .map(|(base, tint)| Images::Untinted(base, tint)),
        }
        .map_err(|error| AssetError::decode(path, error))?;
        Ok(Self { flic, images })
    }

    pub(super) fn payload_bytes(&self) -> usize {
        super::flic_bytes(&self.flic)
            + match &self.images {
                Images::Team(_, image) => image.bytes.len(),
                Images::Untinted(base, tint) => base.bytes.len() + tint.bytes.len(),
            }
    }
}

struct Request {
    path: PathBuf,
    team: Option<(u8, UnitTeamPalette)>,
}

impl Request {
    fn prepare(self) -> Option<Prepared> {
        // Skip unusually large mods on the speculative path. Bound input
        // bytes and decoded pixels before allocating frame buffers. Demand
        // loading still supports the full set of valid FLC dimensions.
        use std::io::Read;
        const MAX_FILE: u64 = 32 * 1024 * 1024;
        let mut bytes = Vec::new();
        fs::File::open(&self.path)
            .ok()?
            .take(MAX_FILE + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() < 128 || bytes.len() as u64 > MAX_FILE {
            return None;
        }
        let word = |i: usize| u64::from(u16::from_le_bytes([bytes[i], bytes[i + 1]]));
        let frames = if word(0x60) == 0 {
            word(6)
        } else {
            word(0x60) * word(0x62)
        };
        let layers = if self.team.is_some() { 1 } else { 2 };
        if frames * word(8) * word(10) > 4 * 1024 * 1024 / layers {
            return None;
        }
        let team = self.team.as_ref().map(|(index, palette)| (*index, palette));
        Prepared::decode(&self.path, &bytes, team).ok()
    }
}

struct Worker {
    requests: SyncSender<Request>,
    results: Receiver<Option<Prepared>>,
}

impl Worker {
    fn start() -> Option<Self> {
        let (requests, jobs) = mpsc::sync_channel::<Request>(1);
        let (completed, results) = mpsc::sync_channel(1);
        // Dropping the tileset disconnects both channels. The worker exits
        // after its current file, with no join on the rendering thread.
        thread::Builder::new()
            .name("unit-prewarm".into())
            .spawn(move || {
                while let Ok(job) = jobs.recv() {
                    if completed.send(job.prepare()).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { requests, results })
    }
}

type Appearance = (UnitKind, UnitDress, Option<u8>);

#[derive(Default)]
pub(super) struct Prewarm {
    worker: OnceCell<Option<Worker>>,
    pending: Option<(Appearance, String)>,
    // Only resolved source roles go here, so even repeated pans and failed
    // decodes cannot create an unbounded queue or cycle evicted art back in.
    attempted: HashSet<String>,
    wait_frames: u8,
}

fn next_actions(unit: &RenderedUnitView) -> [UnitArtAction; 5] {
    use crate::sim::{UnitState, WorkKind};
    use UnitArtAction::*;
    let next = match unit.work_kind {
        Some(WorkKind::Road | WorkKind::Railroad) => PauseRoad,
        Some(WorkKind::Irrigation) => PauseIrrigate,
        Some(WorkKind::Mine) => PauseMine,
        Some(WorkKind::Plant | WorkKind::Cultivate) => PauseForest,
        _ if unit.state == UnitState::Fortifying => FortifyHold,
        _ => Run,
    };
    [Default, next, Attack, Defend, Fidget]
}

impl UnitSprites {
    pub(super) fn prewarm<'a>(
        &self,
        units: impl IntoIterator<Item = (&'a RenderedUnitView, Option<u8>)>,
        schedule: bool,
    ) {
        let mut state = self.prewarm.borrow_mut();
        if state.pending.is_some() {
            let Some(worker) = state.worker.get().and_then(Option::as_ref) else {
                return;
            };
            let result = match worker.results.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => None,
            };
            let (appearance, role) = state.pending.take().unwrap();
            let Some(clip) = result else { return };
            // The camera may have moved, or a real draw may have loaded it first.
            if self.unit_art.borrow().contains_key(&role)
                || !units
                    .into_iter()
                    .any(|(unit, palette)| (unit.kind, unit.dress, palette) == appearance)
                || !self.can_prewarm(clip.payload_bytes())
            {
                return;
            }
            super::cache_event(super::CacheEvent::PrefetchedAnimation);
            self.install_animation(&self.unit_animation_sources[&role], clip, 0);
            return;
        }

        if !schedule {
            return;
        }
        // Leave headroom for demand loads and avoid a full scan every frame.
        if state.wait_frames > 0 {
            state.wait_frames -= 1;
            return;
        }
        state.wait_frames = 7;
        if !self.can_prewarm(0) {
            return;
        }
        for (unit, index) in units {
            for action in next_actions(unit) {
                self.resolve_role(unit.kind, unit.dress, action);
                let roles = self.resolved_roles.borrow();
                let Some((role, _)) = roles
                    .get(&(unit.kind, unit.dress, action))
                    .and_then(Option::as_ref)
                else {
                    continue;
                };
                if self.unit_art.borrow().contains_key(role) || state.attempted.contains(role) {
                    continue;
                }
                let Some(worker) = state.worker.get_or_init(Worker::start) else {
                    return;
                };
                let request = Request {
                    path: self.unit_animation_sources[role].path.clone(),
                    team: index.and_then(|i| self.team_palette(i).map(|palette| (i, *palette))),
                };
                if worker.requests.try_send(request).is_ok() {
                    state.attempted.insert(role.clone());
                    state.pending = Some(((unit.kind, unit.dress, index), role.clone()));
                }
                return;
            }
        }
    }

    fn can_prewarm(&self, extra: usize) -> bool {
        let cache = self.unit_art.borrow();
        cache.len() < UNIT_ART_CACHE_LIMIT * 3 / 4
            && cache
                .values()
                .map(super::UnitArt::payload_bytes)
                .sum::<usize>()
                + extra
                < UNIT_ART_CACHE_BYTES * 3 / 4
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn worker_recovers_after_invalid_clip_and_matches_synchronous_pixels_without_a_window() {
        let worker = Worker::start().unwrap();
        let path = std::env::temp_dir().join(format!("civ-prewarm-{}.flc", std::process::id()));
        let palette = [[77, 88, 99]; 256];
        let request = || {
            let job = Request {
                path: path.clone(),
                team: Some((3, palette)),
            };
            assert!(worker.requests.try_send(job).is_ok());
            worker.results.recv_timeout(Duration::from_secs(5)).unwrap()
        };
        fs::write(&path, b"invalid").unwrap();
        assert!(request().is_none());

        // A two-pixel frame in an uncompressed FLC, followed by a ring frame.
        let mut data = [0_u8; 158];
        data[..4].copy_from_slice(&158_u32.to_le_bytes());
        data[4..6].copy_from_slice(&0xaf12_u16.to_le_bytes());
        data[6] = 1;
        data[8] = 2;
        data[10] = 1;
        data[80] = 128;
        data[128] = 24;
        data[132..134].copy_from_slice(&0xf1fa_u16.to_le_bytes());
        data[134] = 1;
        data[144] = 8;
        data[148] = 16;
        data[150] = 1;
        data[151] = 2;
        data[152] = 6;
        fs::write(&path, data).unwrap();
        let prepared = request().unwrap();
        let direct = Prepared::load(&path, Some((3, &palette))).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(prepared.payload_bytes(), direct.payload_bytes());
        let (Images::Team(3, image), Images::Team(3, expected)) = (prepared.images, direct.images)
        else {
            panic!("expected a tinted animation")
        };
        assert_eq!(image.bytes, expected.bytes);
        assert_eq!(&image.bytes[..4], &[77, 88, 99, 255]);
    }
}
