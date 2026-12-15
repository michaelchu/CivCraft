use serde_json::json;
use std::{fs, path::Path, process::Command};

fn cleanup(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_report_cleanup"))
        .arg("--directory")
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn only_explicitly_expired_unreferenced_unlocked_runs_can_be_deleted() {
    let root = std::env::temp_dir().join(format!("civ-cleanup-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let run = |n| root.join(format!("example.json.run-{n}"));
    for n in 1..=5 {
        fs::create_dir(run(n)).unwrap();
        for file in [
            "changes.jsonl",
            "snapshots.jsonl",
            "events.jsonl",
            "shared.jsonl",
            ".report-lock",
        ] {
            fs::write(run(n).join(file), "").unwrap();
        }
    }
    let lock = fs::File::open(run(2).join(".report-lock")).unwrap();
    lock.lock_shared().unwrap();
    fs::write(
        root.join("saved-copy"),
        json!({"evidence":{"events":{"path":"example.json.run-1/events.jsonl"}}}).to_string(),
    )
    .unwrap();
    fs::write(run(3).join("notes.txt"), "keep").unwrap();
    fs::remove_file(run(4).join(".report-lock")).unwrap();
    fs::write(run(5).join("events.jsonl"), "123").unwrap();
    let dry = cleanup(&root, &["--keep-days", "0"]);
    assert!(dry.status.success());
    assert!(String::from_utf8_lossy(&dry.stdout).contains("3 bytes reclaimable"));
    assert!(cleanup(&root, &["--delete"]).status.success());
    assert!(run(5).exists());
    fs::write(root.join("broken.json"), "{").unwrap();
    let apply = ["--keep-days", "0", "--delete"];
    assert!(!cleanup(&root, &apply).status.success());
    assert!(run(5).exists());
    fs::remove_file(root.join("broken.json")).unwrap();
    assert!(cleanup(&root, &apply).status.success());
    assert!(!run(5).exists());
    for n in 1..=4 {
        assert!(run(n).is_dir());
    }
    drop(lock);
    fs::remove_dir_all(root).unwrap();
}
