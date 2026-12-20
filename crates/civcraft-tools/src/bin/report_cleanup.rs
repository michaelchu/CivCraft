//! Inspect one directory of CivCraft reports. Deletion is explicit and nonrecursive.
use serde_json::Value;
use std::{
    collections::BTreeSet,
    env,
    fs::{self, File},
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

const HELP: &str =
    "report_cleanup --help\nreport_cleanup --directory DIR [--keep-days N] [--dry-run | --delete]
Lists evidence directories and bytes. Default is dry-run with seven days of retention.
Only unreferenced, unlocked runs with a .report-lock are eligible for deletion.";

const STREAMS: [&str; 4] = [
    "snapshots.jsonl",
    "events.jsonl",
    "changes.jsonl",
    "shared.jsonl",
];

fn run_directory(name: &str) -> bool {
    name.rsplit_once(".run-").is_some_and(|(base, n)| {
        !base.is_empty() && n.parse::<u64>().is_ok_and(|i| i > 0 && i.to_string() == n)
    })
}

struct Run {
    path: PathBuf,
    files: Vec<PathBuf>,
    bytes: u64,
    reason: Option<&'static str>,
    _lease: Option<File>,
}

fn inspect(path: PathBuf, retention: Duration) -> io::Result<Run> {
    let mut files = Vec::new();
    let mut bytes = 0;
    let mut latest = path.metadata()?.modified()?;
    let mut reason = None;
    for entry in fs::read_dir(&path)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        let name = entry.file_name();
        let name = name.to_str().unwrap_or("");
        if !meta.is_file()
            || !(STREAMS.contains(&name)
                || matches!(
                    name,
                    "minimap.png" | "minimap.png.tmp" | "summary.tmp" | ".report-lock"
                ))
        {
            reason = Some("unknown contents");
            continue;
        }
        bytes += meta.len();
        latest = latest.max(meta.modified()?);
        files.push(entry.path());
    }
    let lock = path.join(".report-lock");
    let mut lease = None;
    if reason.is_none() {
        if !files.contains(&lock) || !STREAMS.iter().all(|s| files.contains(&path.join(s))) {
            reason = Some("legacy or incomplete");
        } else if !SystemTime::now()
            .duration_since(latest)
            .is_ok_and(|age| age >= retention)
        {
            reason = Some("retained");
        } else {
            let file = File::open(&lock)?;
            match file.try_lock() {
                Ok(()) => lease = Some(file),
                Err(fs::TryLockError::WouldBlock) => reason = Some("active"),
                Err(fs::TryLockError::Error(e)) => return Err(e),
            }
        }
    }
    Ok(Run {
        path,
        files,
        bytes,
        reason,
        _lease: lease,
    })
}

// Summaries can be copied under other names. Read all sibling JSON objects
// after locking candidates, so a writer cannot publish between scan and removal.
fn references(root: &Path) -> io::Result<BTreeSet<PathBuf>> {
    let mut refs = BTreeSet::new();
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if !path.is_file() {
            continue;
        }
        let mut file = BufReader::new(File::open(&path)?);
        if path.extension().is_none_or(|e| e != "json") {
            use std::io::Seek;
            if file
                .by_ref()
                .bytes()
                .find(|b| !matches!(b,Ok(c) if c.is_ascii_whitespace()))
                .transpose()?
                != Some(b'{')
            {
                continue;
            }
            file.rewind()?;
        }
        let report: Value = serde_json::from_reader(file).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: {e}", path.display()),
            )
        })?;
        if report.get("run").is_some() && !report["evidence"].is_object() {
            return Err(io::Error::other(format!(
                "{}: missing evidence metadata",
                path.display()
            )));
        }
        if let Some(evidence) = report.get("evidence").and_then(Value::as_object) {
            for (key, item) in evidence {
                if (matches!(
                    key.as_str(),
                    "changes" | "events" | "shared_values" | "snapshots"
                ) || (key == "minimap" && !item.is_null()))
                    && !item["path"].is_string()
                {
                    return Err(io::Error::other(format!(
                        "{}: missing {key} path",
                        path.display()
                    )));
                }
                if let Some(name) = item.get("path").and_then(Value::as_str) {
                    let file = root.join(name);
                    if let Some(parent) = file.parent() {
                        refs.insert(parent.canonicalize()?);
                    }
                }
            }
        }
    }
    Ok(refs)
}

fn clean(root: &Path, days: u64, delete: bool) -> io::Result<()> {
    let root = root.canonicalize()?;
    let retention = Duration::from_secs(
        days.checked_mul(86400)
            .ok_or_else(|| io::Error::other("retention too large"))?,
    );
    let mut runs = Vec::new();
    for entry in fs::read_dir(&root)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() && entry.file_name().to_str().is_some_and(run_directory) {
            runs.push(inspect(entry.path(), retention)?);
        }
    }
    let refs = references(&root)?;
    runs.sort_by(|a, b| a.path.cmp(&b.path));
    let mut total = 0;
    let mut eligible = 0;
    for run in runs {
        total += run.bytes;
        let status = if refs.contains(&run.path) {
            "referenced"
        } else if let Some(reason) = run.reason {
            reason
        } else {
            eligible += run.bytes;
            if delete {
                // Never recursively remove unexpected files or follow directory links.
                if !run.path.symlink_metadata()?.is_dir() {
                    return Err(io::Error::other("directory changed"));
                }
                for path in &run.files {
                    fs::remove_file(path)?;
                }
                fs::remove_dir(&run.path)?;
                "removed"
            } else {
                "would remove"
            }
        };
        println!("{status}\t{} bytes\t{}", run.bytes, run.path.display());
    }
    let label = if delete { "removed" } else { "reclaimable" };
    println!("{total} evidence bytes scanned, {eligible} bytes {label}");
    Ok(())
}

fn main() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let mut directory = None;
    let mut days = None;
    let mut delete = None;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "--directory" if directory.is_none() => directory = Some(args.next().ok_or(HELP)?),
            "--keep-days" if days.is_none() => {
                days = Some(args.next().ok_or(HELP)?.parse().map_err(|_| HELP)?)
            }
            "--dry-run" | "--delete" if delete.is_none() => delete = Some(flag == "--delete"),
            _ => return Err(HELP.into()),
        }
    }
    clean(
        Path::new(&directory.ok_or(HELP)?),
        days.unwrap_or(7),
        delete.unwrap_or(false),
    )
    .map_err(|e| e.to_string())
}
