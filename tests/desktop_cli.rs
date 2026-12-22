#![cfg(feature = "desktop-audio")]

use assert_cmd::cargo::cargo_bin_cmd;

#[test]
fn desktop_help_exits_before_startup_and_lists_options() {
    let result = cargo_bin_cmd!("civcraft")
        .args(["--load", "--help"])
        .assert()
        .success();
    let help = std::str::from_utf8(&result.get_output().stdout).unwrap();
    let options: Vec<_> = help
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    for flag in [
        "--help",
        "--load",
        "--ai",
        "--autosave",
        "--fullscreen",
        "--window-size",
        "--tileset",
        "--desktop-profile",
        "--screenshot",
        "--smoke-test",
        "--smoke-turns",
        "--ui-review",
        "--ui-watch",
        "--ui-scene",
        "--ui-baseline",
        "--ui-min-similarity",
    ] {
        assert!(options.contains(&flag), "missing {flag}");
    }
    for name in [
        "civ3",
        "conquests",
        "civcraft",
        "snoopy-standard",
        "snoopy-greener",
        "snoopy-extended",
        "snoopy",
    ] {
        assert!(
            help.split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                .any(|word| word == name),
            "missing {name}"
        );
    }
}

#[test]
fn world_options_are_headless_only() {
    let desktop = cargo_bin_cmd!("civcraft").arg("--help").assert().success();
    let headless = cargo_bin_cmd!("headless_sim")
        .arg("--help")
        .assert()
        .success();
    for flag in civcraft_mapgen::world_setup::FLAGS
        .iter()
        .copied()
        .chain(["--seed"])
    {
        assert!(
            !std::str::from_utf8(&desktop.get_output().stdout)
                .unwrap()
                .contains(flag)
        );
        assert!(
            std::str::from_utf8(&headless.get_output().stdout)
                .unwrap()
                .contains(flag)
        );
        let result = cargo_bin_cmd!("civcraft").arg(flag).assert().code(2);
        assert!(
            std::str::from_utf8(&result.get_output().stderr)
                .unwrap()
                .contains(flag)
        );
    }
}
