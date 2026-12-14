//! Verify one published checkpoint without materializing the snapshot history.
use super::{SnapshotReader, dictionary, expand_event, records};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::{Component, Path},
};

fn boundary(value: &Value) -> Result<i64, String> {
    value["phase"].as_str().ok_or("missing phase")?;
    value["turn"].as_i64().ok_or_else(|| "missing turn".into())
}

pub(super) fn check(parent: &Path, report: &Value) -> Result<(), String> {
    let strict = match report["run"]["status"].as_str() {
        Some("running") => false,
        Some("completed" | "failed") => true,
        _ => return Err("invalid run status".into()),
    };
    let evidence = &report["evidence"];
    let verbose = match report["run"]["configuration"]["report_detail"].as_str() {
        Some("verbose") => true,
        Some("lean") => false,
        _ => return Err("missing or invalid report detail".into()),
    };
    let mut paths = BTreeSet::new();
    for (name, format) in [
        (
            "snapshots",
            if verbose {
                "jsonl_snapshot_delta_v1"
            } else {
                "jsonl"
            },
        ),
        (
            "events",
            if verbose {
                "jsonl_events_shared_v1"
            } else {
                "jsonl"
            },
        ),
        ("shared_values", "jsonl"),
        ("changes", "jsonl"),
        ("minimap", "png"),
    ] {
        let entry = &evidence[name];
        if name == "minimap" && entry.is_null() {
            if strict
                && report["coverage"]["effective_snapshot_providers"]
                    .as_array()
                    .is_some_and(|ids| ids.iter().any(|id| id == "minimap"))
            {
                return Err("missing final minimap metadata".into());
            }
            continue;
        }
        if entry["format"] != format {
            return Err(format!("invalid {name} format, expected {format}"));
        }
        let path = Path::new(
            entry["path"]
                .as_str()
                .ok_or_else(|| format!("missing {name} path"))?,
        );
        if path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
            || !paths.insert(path)
            || !parent.join(path).is_file()
        {
            return Err(format!(
                "missing, unsafe or duplicate {name} path: {}",
                path.display()
            ));
        }
    }
    let timeline = report["timeline"].as_array().ok_or("missing timeline")?;
    let mut snapshots = SnapshotReader::default();
    let mut turns = BTreeSet::new();
    let mut index = 0;
    records(parent, &evidence["snapshots"], strict, |record| {
        let value = if verbose {
            snapshots.decode(record)?
        } else {
            record
        };
        let turn = boundary(&value)?;
        let expected = timeline
            .get(index)
            .ok_or("snapshot missing from timeline")?;
        if !value["city_count"].is_u64()
            || ["turn", "phase", "city_count"]
                .iter()
                .any(|k| value[k] != expected[k])
        {
            return Err("snapshot does not match timeline".into());
        }
        index += 1;
        turns.insert(turn);
        Ok(())
    })?;
    if index == 0
        || index != timeline.len()
        || timeline[index - 1]["turn"] != report["run"]["final_turn"]
    {
        return Err("snapshot timeline or final turn mismatch".into());
    }
    let shared = dictionary(parent, &evidence["shared_values"], strict)?;
    if !verbose && !shared.is_empty() {
        return Err("unexpected shared values in lean report".into());
    }
    let mut events = BTreeSet::new();
    records(parent, &evidence["events"], strict, |record| {
        let value = if verbose {
            expand_event(record, &shared)?
        } else {
            record
        };
        boundary(&value)?;
        let sequence = value["sequence"].as_u64().ok_or("missing event sequence")?;
        if !events.insert(sequence) {
            return Err(format!("duplicate event sequence {sequence}"));
        }
        if !value["kind"].is_string()
            || !value["source"].is_string()
            || value.get("payload").is_none()
        {
            return Err("incomplete event".into());
        }
        Ok(())
    })?;
    records(parent, &evidence["changes"], strict, |record| {
        if verbose {
            return Err("unexpected changes in verbose report".into());
        }
        boundary(&record)?;
        record["changes"]
            .as_array()
            .ok_or("missing changes array")?;
        Ok(())
    })?;
    for finding in report["findings"].as_array().ok_or("missing findings")? {
        for reference in finding["evidence"]
            .as_array()
            .ok_or("missing evidence references")?
        {
            if !reference["available"]
                .as_bool()
                .ok_or("missing reference availability")?
            {
                continue;
            }
            let valid = match (
                reference["snapshot_turn"].as_i64(),
                reference["event_sequence"].as_u64(),
            ) {
                (Some(turn), None) => turns.contains(&turn),
                (None, Some(seq)) => events.contains(&seq),
                _ => false,
            };
            if !valid {
                return Err(format!(
                    "finding {} has unresolved evidence {reference}",
                    finding["id"]
                ));
            }
        }
    }
    let map = &evidence["minimap"];
    if let Some(name) = map["path"].as_str() {
        let last = &timeline[index - 1];
        if map["turn"] != last["turn"] || map["phase"] != last["phase"] {
            return Err("minimap boundary mismatch".into());
        }
        verify_png(&parent.join(name), map)?;
    }
    Ok(())
}

fn verify_png(path: &Path, map: &Value) -> Result<(), String> {
    use std::io::Read;
    let mut header = [0; 24];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut header))
        .map_err(|e| format!("minimap: {e}"))?;
    let width = map["width"]
        .as_u64()
        .filter(|v| *v > 0 && *v <= u32::MAX as u64)
        .ok_or("invalid map width")?;
    let height = map["height"]
        .as_u64()
        .filter(|v| *v > 0 && *v <= u32::MAX as u64)
        .ok_or("invalid map height")?;
    let scale = (960 / (2 * width)).clamp(1, 6);
    if &header[..8] != b"\x89PNG\r\n\x1a\n"
        || &header[12..16] != b"IHDR"
        || u32::from_be_bytes(header[16..20].try_into().unwrap()) as u64 != 2 * width * scale
        || u32::from_be_bytes(header[20..24].try_into().unwrap()) as u64 != height * scale
    {
        return Err("invalid minimap PNG or dimensions".into());
    }
    #[cfg(feature = "minimap-png")]
    image::open(path).map_err(|e| format!("minimap: {e}"))?;
    Ok(())
}
