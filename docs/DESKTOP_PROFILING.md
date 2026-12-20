# Desktop responsiveness

Profiling is off by default. With a complete Civ III installation, start a
release build and specify a new file in an existing directory. The profiler
refuses to overwrite a file. Play several turns, then quit normally to flush
the last frame window and pending autosaves.

```sh
CIVCRAFT_SOURCE_DIR="/path/to/civ3-install" cargo --offline play \
  --autosave true --desktop-profile /tmp/civ-profile.jsonl
```

For a repeatable automated run, use `--smoke-test --smoke-turns 5` with a fresh
profile path. Automated runs disable autosaving. Use the same starting save,
build settings, window size and display refresh rate when comparing runs.
The desktop measures elapsed wall time. Use the headless profiler to
investigate individual simulation algorithms.

```sh
jq -c 'select(.kind=="turn") | {turn,total_ms,submit_ms,snapshot_ms,worker_ms,prepare_ms,commit_ms}' /tmp/civ-profile.jsonl
jq -c 'select(.kind=="frames") | {processing,interactive}' /tmp/civ-profile.jsonl
jq -c 'select(.kind=="autosave" or .kind=="autosave_superseded" or .kind=="end")' /tmp/civ-profile.jsonl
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

## Rendering

With `--desktop-profile`, each completed frame interval also produces a
`render` record. Each `frames` group includes `low_1pct_fps`, the reciprocal of
the mean duration of its slowest 1% of frames (rounded up to a whole frame).
For short groups that may be a single frame.

```sh
jq -c 'select(.kind=="render") | {frame_ms,draws,texture_switches,buffer_bytes,texture_bytes,map_cpu_us}' /tmp/civ-profile.jsonl
jq -c 'select(.kind=="render" and (.animation_misses>0 or .ground_misses>0))' /tmp/civ-profile.jsonl
```

- Miniquad counts draw submissions after Macroquad batching and primary
  texture changes between consecutive draws. Upload counts include vertex,
  index and texture payloads supplied on creation and update. They exclude
  empty allocations, uniforms and driver-internal copies.
- `map_cpu_us` accumulates CPU time across world views. `prepare` includes
  projection and cache validation. `Blend` includes edge water, terrain,
  layer list setup and targeting. City includes callbacks before cities.
  `entities` includes labels, units, foreground, playback and route previews.
  These timings exclude deferred backend submission and GPU execution.
- `animation_misses` counts on-demand role loads, `palette_misses` counts
  additional sheets needed for resident clips, and `ground_misses` counts
  junctions rasterized on demand. Compare those with `prefetched_ground`
  and `prefetched_animations`, the number of speculative junctions and clips
  uploaded that frame. Uploads alone do not establish a subsequent cache hit.
- Every 60 frames, `animation_cache_bytes` estimates decoded frame and palette
  data plus RGBA animation sheets. On Linux, `rss_kib` samples process resident
  memory at writer time. Both fields are null between samples. Neither reports
  total GPU residency.

Leave `CIVCRAFT_RENDER_STATS` unset for timing comparisons. Its synchronous
per-view diagnostics can affect frame times.


## Interpreting preloading

The animation worker prepares one clip at a time for visible unit stacks or
nearby combat events in the playback queue. The graphics thread checks for
results without waiting. A clip needed before its result arrives still loads
synchronously. First use can therefore still cause a spike. Compare cold runs
from the same save and warm runs after revisiting the same units.

The cache targets 96 animation roles and 256 MiB of decoded and texture
payload. Speculative loads leave a quarter of both budgets free. The current
demanded role is protected even if that role alone exceeds the byte target.
The estimate excludes in-flight worker data and graphics driver overhead.

Terrain preloading runs one sweep per stationary viewport and map revision.
It considers known terrain just outside the view, fills at most one cell per
draw, and never allocates a new atlas page speculatively. To compare results,
pause before panning, then repeat the same route at the same zoom.
