//! Run with cargo run --offline --release --features desktop-audio,ui-review --example island -- island.png
fn reference() -> bool {
    std::env::args().any(|v| v == "--reference")
}

fn desktop_window_conf() -> macroquad::prelude::Conf {
    let mut conf = civcraft::desktop_window_conf();
    conf.window_width = if reference() { 1006 } else { 1024 };
    conf.window_height = if reference() { 628 } else { 704 };
    if std::env::args().any(|v| {
        matches!(
            v.as_str(),
            "--showcase" | "--genesis-small" | "--civ3-small"
        )
    }) {
        conf.window_width = 768;
        conf.window_height = 480;
    }
    conf.window_min_size = None;
    conf.window_aspect_ratio = None;
    conf.window_resizable = false;
    conf
}

#[macroquad::main(desktop_window_conf)]
async fn main() {
    let path = std::env::args().nth(1).expect("supply an output PNG path");
    civcraft::capture_island(&path, std::env::args().nth(2).as_deref(), reference()).await;
}
