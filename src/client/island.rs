//! Render the terrain fixture with the normal world painter, without the HUD.
use super::{
    AssetContext, Assets, ClientSimulation, Game,
    world::{WorldMapView, WorldPainter},
};
use macroquad::prelude::{Rect, get_internal_gl, next_frame, screen_height, screen_width, vec2};

pub(super) mod showcase;

pub async fn capture_island(path: &str, art: Option<&str>, reference: bool) {
    let context = AssetContext::from_env(false).expect("Civ III source");
    let tileset = match art {
        Some(name @ ("civ3" | "civcraft" | "snoopy-greener")) => {
            context.select_tileset(name).unwrap()
        }
        Some(dir) => {
            let root = std::path::Path::new(dir)
                .canonicalize()
                .expect("art directory");
            assert!(root.join("tileset.conf").is_file(), "missing tileset.conf");
            super::Tileset::Art(root)
        }
        None => context.select_tileset("civ3").unwrap(),
    };
    let assets = Assets::new(&tileset, &context).unwrap();
    if std::env::args().any(|v| {
        matches!(
            v.as_str(),
            "--showcase" | "--genesis-small" | "--civ3-small"
        )
    }) {
        return showcase::capture(std::path::Path::new(path), &assets).await;
    }
    let mut sim = ClientSimulation::new(crate::mapgen::generate(42));
    sim.review_fixture().island(reference);
    let game = Game::from_client_simulation(sim);
    // Use the desktop gallery's Metal readback path.
    unsafe { get_internal_gl().quad_context.enable_screen_readback() };
    for _ in 0..3 {
        next_frame().await;
        let zoom = if reference {
            screen_width() / 1509.
        } else {
            (screen_width() / 1536.).min(screen_height() / 1024.)
        };
        let view = WorldMapView {
            viewport: Rect::new(0., 0., screen_width(), screen_height()),
            camera: vec2(36., if reference { 19. } else { 21. }),
            zoom,
            interactive: false,
        };
        WorldPainter::new(&game, &assets).draw_view(&assets, view, |_| {}, || {});
    }
    crate::visual_test::capture_screen()
        .unwrap()
        .export_png(path);
}
