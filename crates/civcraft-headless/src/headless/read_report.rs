//! Expand stored evidence into ordinary JSONL for inspection tools and agents.
use super::verbose_codec::{SnapshotReader, expand_event};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufRead, BufReader, Write},
    path::Path,
};

mod verify;

fn records(
    parent: &Path,
    entry: &Value,
    strict: bool,
    mut read: impl FnMut(Value) -> Result<(), String>,
) -> Result<(), String> {
    let expected = count(entry)?;
    let path = parent.join(entry["path"].as_str().ok_or("missing evidence path")?);
    let mut input =
        BufReader::new(File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?);
    let mut line = Vec::new();
    let mut bytes = 0u64;
    for index in 0..expected {
        line.clear();
        let size = input
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if size == 0 || (strict && !line.ends_with(b"\n")) {
            return Err(format!(
                "{} truncated at record {} of {expected}",
                path.display(),
                index + 1
            ));
        }
        bytes += size as u64;
        serde_json::from_slice(&line)
            .map_err(|e| e.to_string())
            .and_then(&mut read)
            .map_err(|e| format!("{} line {}: {e}", path.display(), index + 1))?;
    }
    if strict && !input.fill_buf().map_err(|e| e.to_string())?.is_empty() {
        return Err(format!("{} has unpublished trailing data", path.display()));
    }
    if let Some(declared) = entry.get("bytes")
        && declared.as_u64() != Some(bytes)
    {
        return Err(format!(
            "{} byte count mismatch: read {bytes}, expected {declared}",
            path.display()
        ));
    }
    Ok(())
}

fn dictionary(parent: &Path, entry: &Value, strict: bool) -> Result<BTreeMap<u64, Value>, String> {
    let mut values = BTreeMap::new();
    records(parent, entry, strict, |mut record| {
        let id = record["id"].as_u64().ok_or("shared value has no ID")?;
        let value = record
            .get_mut("value")
            .ok_or("shared record has no value")?
            .take();
        if values.insert(id, value).is_some() {
            return Err("duplicate shared value ID".into());
        }
        Ok(())
    })?;
    Ok(values)
}

fn count(evidence: &Value) -> Result<usize, String> {
    evidence["records"]
        .as_u64()
        .and_then(|count| usize::try_from(count).ok())
        .ok_or("missing or invalid evidence record count".into())
}
pub fn run(args: &[String]) -> Result<(), String> {
    const HELP: &str = "report_read --help\nreport_read REPORT --verify\nreport_read REPORT [--stream snapshots|events] [--turn N] [--phase PHASE] [--sequence N]\nExpands raw and encoded report evidence into full JSONL. Filters apply after lossless decoding.";
    if args.is_empty() || args == ["--help"] {
        println!("{HELP}");
        return Ok(());
    }
    let path = Path::new(&args[0]);
    let report: Value = serde_json::from_reader(File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let parent = path.parent().unwrap_or(Path::new("."));
    // Older reports have no lease file.
    let _lease = if let Some(name) = report["evidence"]["snapshots"]["path"].as_str() {
        let lock = parent.join(name).with_file_name(".report-lock");
        match File::open(lock) {
            Ok(file) => {
                file.lock_shared().map_err(|e| e.to_string())?;
                Some(file)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        }
    } else {
        None
    };
    if args[1..] == ["--verify"] {
        verify::check(parent, &report)?;
        println!("Verified published evidence for {}", path.display());
        return Ok(());
    }
    let (options, _) = super::config::parse_options(
        &args[1..],
        |flag| ["--stream", "--turn", "--phase", "--sequence"].contains(&flag),
        &[],
        &[],
    )?;
    let stream = options.get("--stream").copied().unwrap_or("snapshots");
    if !["snapshots", "events"].contains(&stream) {
        return Err("--stream accepts snapshots or events".into());
    }
    if stream == "snapshots" && options.contains_key("--sequence") {
        return Err("--sequence requires --stream events".into());
    }
    for flag in ["--turn", "--sequence"] {
        if options
            .get(flag)
            .is_some_and(|value| value.parse::<u64>().is_err())
        {
            return Err(format!("{flag} requires a nonnegative integer"));
        }
    }
    let evidence = &report["evidence"][stream];
    let format = evidence["format"]
        .as_str()
        .ok_or("missing evidence format")?;
    let dictionary = if format == "jsonl_events_shared_v1" {
        dictionary(parent, &report["evidence"]["shared_values"], false)?
    } else {
        BTreeMap::new()
    };
    let mut snapshots = SnapshotReader::default();
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    records(parent, evidence, false, |record| {
        let value = match (stream, format) {
            (_, "jsonl") => record,
            ("snapshots", "jsonl_snapshot_delta_v1") => snapshots.decode(record)?,
            ("events", "jsonl_events_shared_v1") => expand_event(record, &dictionary)?,
            _ => return Err(format!("unsupported {stream} format {format}")),
        };
        for (flag, field) in [
            ("--turn", "turn"),
            ("--sequence", "sequence"),
            ("--phase", "phase"),
        ] {
            if let Some(expected) = options.get(flag) {
                let matches = if field == "phase" {
                    value[field].as_str() == Some(*expected)
                } else {
                    value[field].as_u64() == expected.parse().ok()
                };
                if !matches {
                    return Ok(());
                }
            }
        }
        serde_json::to_writer(&mut output, &value).map_err(|e| e.to_string())?;
        output.write_all(b"\n").map_err(|e| e.to_string())
    })
}
