//! Native-resolution tiled capture. Audit the cells submitted by the painter,
//! ignoring viewport padding and duplicate draws on overlapping camera edges.
use super::{
    Assets, ClientSimulation, Game, Rect, WorldMapView, WorldPainter, get_internal_gl, next_frame,
    screen_height, screen_width, vec2,
};
use crate::client::preferences_screen::{Change, Toggle};
use crate::world::topology::MapWrap;
use macroquad::prelude::Vec2;
use std::{cell::RefCell, collections::BTreeMap, path::Path};

#[derive(Default)]
struct Audit {
    origin: Vec2,
    scale: Vec2,
    bounds: Vec2,
    cells: BTreeMap<String, (i32, i32)>,
}
thread_local! { static AUDIT: RefCell<Option<Audit>> = const { RefCell::new(None) }; }

pub(in crate::client) fn record(center: Vec2, key: impl FnOnce() -> String) {
    AUDIT.with_borrow_mut(|audit| {
        let Some(a) = audit else { return };
        let local = center * a.scale;
        if local.x >= 0. && local.x < 1536. && local.y >= 0. && local.y < 960. {
            let point = a.origin + local;
            if point.x >= a.bounds.x || point.y >= a.bounds.y {
                return;
            }
            a.cells
                .entry(key())
                .or_insert((point.x as i32, point.y as i32));
        }
    });
}

pub(super) async fn capture(path: &Path, assets: &Assets) {
    let dir = path.parent().unwrap();
    let small = std::env::args().find_map(|flag| match flag.as_str() {
        "--civ3-small" => Some(crate::mapgen::MapGenerator::Civ3),
        "--genesis-small" => Some(crate::mapgen::MapGenerator::Genesis),
        _ => None,
    });
    let sim = if let Some(generator) = small {
        let mut world = crate::world_setup::WorldSetup::default_for(crate::mapgen::MapSize::Small);
        world.generator = generator;
        let generated = world.generate(42);
        let original = generated.tiles.clone();
        let mut sim = ClientSimulation::new(generated);
        sim.review_fixture().reveal_generated_world(&original);
        let mut counts = BTreeMap::new();
        for tile in &original {
            *counts
                .entry(format!("{:?}", tile.terrain))
                .or_insert(0usize) += 1;
        }
        eprintln!(
            "Verified {} {} tiles, {} on rivers. {counts:?}",
            original.len(),
            generator.name(),
            original.iter().filter(|t| t.river).count()
        );
        sim
    } else {
        let data = std::fs::read_to_string(path.with_extension("map")).unwrap();
        let wrap = MapWrap::with_dimensions(120, 240).unwrap();
        let mut sim = ClientSimulation::new(crate::mapgen::generate_with_wrap(42, wrap));
        sim.review_fixture().terrain_showcase(&data);
        sim
    };
    let width = sim.map_wrap().width() as u32 * 128;
    let height = sim.map_wrap().height() as u32 * 32;
    let mut game = Game::from_client_simulation(sim);
    let yields = std::env::args().any(|v| v == "--yields");
    if game.shell.preferences.is_on(Toggle::TerrainYields) != yields {
        game.shell
            .preferences
            .apply(Change::Toggle(Toggle::TerrainYields));
    }
    unsafe { get_internal_gl().quad_context.enable_screen_readback() };
    next_frame().await;
    let mut map = image::RgbImage::new(width, height);

    let prefix = path.file_stem().unwrap().to_str().unwrap();
    let tiles = dir.join(prefix);
    std::fs::create_dir_all(if small.is_some() { dir } else { &tiles }).unwrap();
    AUDIT.set(Some(Audit {
        bounds: vec2(width as f32, height as f32),
        ..Audit::default()
    }));
    for row in 0..i64::from(height.div_ceil(960)) {
        for col in 0..i64::from(width.div_ceil(1536)) {
            next_frame().await;
            let origin = vec2((col * 1536) as f32, (row * 960) as f32);
            let scale = vec2(1536. / screen_width(), 960. / screen_height());
            assert!((scale.x - scale.y).abs() < 0.001);
            AUDIT.with_borrow_mut(|a| {
                let a = a.as_mut().unwrap();
                a.origin = origin;
                a.scale = scale;
            });
            let view = WorldMapView {
                viewport: Rect::new(0., 0., screen_width(), screen_height()),
                camera: vec2(col as f32 * 24. + 12., row as f32 * 30. + 14.5),
                zoom: 128. / (super::super::TILE_W * scale.x),
                interactive: false,
            };
            WorldPainter::new(&game, assets).draw_view(assets, view, |_| {}, || {});
            let shot = crate::visual_test::capture_screen().unwrap();
            assert_eq!((shot.width, shot.height), (1536, 960));
            let frame = image::RgbaImage::from_raw(1536, 960, shot.bytes).unwrap();
            let mut rgb = image::DynamicImage::ImageRgba8(frame).into_rgb8();
            // Screen readback is bottom-up, just like Image::export_png.
            image::imageops::flip_vertical_in_place(&mut rgb);
            if small.is_none() {
                rgb.save(tiles.join(format!("{col}-{row}.png"))).unwrap();
            }
            image::imageops::replace(&mut map, &rgb, col * 1536, row * 960);
        }
        eprintln!("Captured row {}", row + 1);
    }
    let mut log = String::new();
    for (key, (x, y)) in AUDIT.take().unwrap().cells {
        log.push_str(&format!("{key}\t{x}\t{y}\n"));
    }
    std::fs::write(path.with_extension("tsv"), log).unwrap();
    let preview = image::imageops::resize(&map, 1920, 960, image::imageops::FilterType::Lanczos3);
    preview
        .save(dir.join(format!("{prefix}-overview.png")))
        .unwrap();
    map.save(path).unwrap();
}
