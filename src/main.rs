//! Desktop executable; shared code and tests live in the library.
fn main() {
    if std::env::args_os().skip(1).any(|arg| arg == "--help") {
        println!("{}", include_str!("desktop/help.txt").trim_end());
        return;
    }
    for arg in std::env::args().skip(1) {
        let flag = arg.split('=').next().unwrap();
        if flag == "--seed"
            || (flag != "--map-generator" && civcraft_mapgen::world_setup::FLAGS.contains(&flag))
        {
            eprintln!(
                "{flag} is no longer a desktop option. Choose a world in game or use headless_sim."
            );
            std::process::exit(2);
        }
    }
    macroquad::Window::from_config(civcraft::desktop_window_conf(), civcraft::run_desktop());
}
