# Desktop responsiveness

Profiling is off by default. With a complete Civ III installation, start a
release build and specify a new file in an existing directory. The profiler
refuses to overwrite a file. Play several turns, then quit normally to flush
the last frame window and pending autosaves.

```sh
CIVCRAFT_SOURCE_DIR="/path/to/civ3-install" cargo run --offline --release --features desktop-audio --bin civcraft -- \
  --seed 42 --map-size small --autosave true --desktop-profile /tmp/civ-42.jsonl
```

For a repeatable automated run, use `--smoke-test --smoke-turns 5` with a fresh
profile path. Automated runs disable autosaving. Use the same starting save,
build settings, window size and display refresh rate when comparing runs.
The desktop measures elapsed wall time. Use the headless profiler to
investigate individual simulation algorithms.

```sh
jq -c 'select(.kind=="turn") | {turn,total_ms,submit_ms,snapshot_ms,worker_ms,prepare_ms,commit_ms}' /tmp/civ-42.jsonl
jq -c 'select(.kind=="frames") | {processing,interactive}' /tmp/civ-42.jsonl
jq -c 'select(.kind=="autosave" or .kind=="autosave_superseded" or .kind=="end")' /tmp/civ-42.jsonl
```

## Reading the records

Each line is one JSON object. The campaign record gives the seed, initial turn
and map dimensions. A new or loaded campaign starts a fresh frame window.
Turn and save records identify the seed and resulting turn.

| Field on a completed turn | What it measures |
|---|---|
| `total_ms` | From submission through UI commit, including waits between frames |
| `submit_ms` | UI work synchronizing preferences, creating the frozen copy and starting the thread |
| `snapshot_ms` | The portion of submission spent preparing the worker job, including the simulation clone |
| `worker_ms` | Background job including turn resolution, optional autosave serialization and event extraction |
| `poll_delay_ms` | From job completion until the UI collects the result |
| `prepare_ms` | Sum of time spent preparing `events` across `batches` of presentation work |
| `commit_ms` | UI state replacement, notices, selection, and staging the autosave |
| `autosave` | Whether serialization was requested |

The stages overlap and omit some scheduling delays. Use `total_ms` directly.
Animation playback follows commit.

Frame records summarize up to 300 consecutive frame-start intervals, including
display waits. Each interval is classified by its starting state. `processing`
covers background turns and presentation setup. `interactive` covers the
remaining gameplay frames, including the frame that submits a turn. Title
and new-game selection waits are excluded. Each group reports count, nearest-rank
p50, p95, p99 and maximum milliseconds, or null for an empty group.

An autosave record reports queue wait, worker write time including retention
cleanup, and success. A superseded waiting save reports its queue time only.
A separate writer thread receives samples through a bounded queue. Check
`end.dropped_samples` before interpreting results. Missing end records indicate
that a clean finish was not recorded.
