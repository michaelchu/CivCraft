# Report verification and cleanup

## Check one report

Run from the repository root. Use the summary file, including when a simulation is still running.

```sh
cargo run --offline --bin report_read -- reports/game.json --verify
```

Exit status zero means the published evidence passed structural checks. A failed
scenario can produce a valid report. Check `run.status` for the scenario outcome.

The reader checks lean and verbose streams, counts, declared bytes, snapshot
boundaries against the timeline, shared event payloads and available finding
references. It reconstructs deltas in order. Unavailable evidence is allowed.
Running checkpoints may have an unpublished tail. Finished reports must end
at the published record counts. The default build also decodes the minimap.
Builds without `minimap-png` check its header and dimensions only.
These checks cannot detect every valid JSON edit or establish game correctness.

## Inspect old runs

```sh
cargo run --offline -p civcraft-tools --bin report_cleanup -- --directory reports
cargo run --offline -p civcraft-tools --bin report_cleanup -- --directory reports --keep-days 30 --dry-run
```

The default is a dry run with seven days of retention. Output includes each
run's disposition and file sizes in bytes, plus total and reclaimable bytes.
The age uses the newest modification time of the directory or its files.
Use `--keep-days 0` to waive only the age requirement.

Only use this with a dedicated local reports directory. Keep all saved
summaries beside their run directories. The scan covers immediate siblings,
including renamed summary copies. It cannot discover external archives,
references from other directories, or readers that bypass `report_read`.
Stop external copies and raw stream readers before deleting. A malformed
summary can block cleanup. Fix it before retrying.

After reviewing the dry run, explicitly request deletion with the same retention.

```sh
cargo run --offline -p civcraft-tools --bin report_cleanup -- --directory reports --keep-days 30 --delete
```

Deletion is permanent. The tool only considers numbered `.run-N` directories
with the four evidence streams and a `.report-lock` file. Keep this hidden
file with the evidence. Writers and report readers hold a shared lock during
use. Cleanup needs an exclusive lock and skips referenced runs, unexpected
contents, symlinks, incomplete runs and older directories without the lock.
It never removes summaries or recursively deletes directories.
