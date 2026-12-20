//! Published report verification through the public command line.
use assert_cmd::cargo::cargo_bin_cmd;
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

fn verify(path: &Path, valid: bool) {
    let result = cargo_bin_cmd!("report_read")
        .arg(path)
        .arg("--verify")
        .assert();
    if valid {
        result.success();
    } else {
        result.failure();
    }
}

#[test]
fn verify_checks_every_stream_and_respects_checkpoint_boundaries() {
    let dir = std::env::temp_dir().join(format!("civ-verify-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for detail in ["lean", "verbose"] {
        let path = dir.join(format!("{detail}.json"));
        cargo_bin_cmd!("headless_sim")
            .args([
                "--turns",
                "2",
                "--seed",
                "42",
                "--report-detail",
                detail,
                "--report",
            ])
            .arg(&path)
            .assert()
            .success();
        let mut report: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let evidence = report["evidence"].clone();
        let file = |name: &str| dir.join(evidence[name]["path"].as_str().unwrap());
        assert!(file("snapshots").with_file_name(".report-lock").is_file());
        verify(&path, true);
        for key in ["events", "changes", "shared_values", "snapshots", "minimap"] {
            if evidence[key].is_null() {
                continue;
            }
            let original = fs::read(file(key)).unwrap();
            fs::remove_file(file(key)).unwrap();
            verify(&path, false);
            fs::write(file(key), b"broken\n").unwrap();
            verify(&path, false);
            fs::write(file(key), original).unwrap();
        }
        if detail == "verbose" {
            let original = fs::read_to_string(file("snapshots")).unwrap();
            let mut lines: Vec<Value> = original
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
            lines[1]["index"] = json!(99);
            let mut output = fs::File::create(file("snapshots")).unwrap();
            for line in lines {
                writeln!(output, "{line}").unwrap();
            }
            verify(&path, false);
            fs::write(file("snapshots"), original).unwrap();
        }
        report["findings"] =
            json!([{"id":1,"evidence":[{"event_sequence":9999999,"available":true}]}]);
        fs::write(&path, report.to_string()).unwrap();
        verify(&path, false);
        report["findings"][0]["evidence"][0]["available"] = json!(false);
        fs::write(&path, report.to_string()).unwrap();
        verify(&path, true);
        fs::OpenOptions::new()
            .append(true)
            .open(file("events"))
            .unwrap()
            .write_all(b"{partial")
            .unwrap();
        verify(&path, false);
        report["run"]["status"] = json!("running");
        fs::write(&path, report.to_string()).unwrap();
        verify(&path, true);
    }
    fs::remove_dir_all(dir).unwrap();
}
