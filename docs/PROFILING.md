# Profiling RForge (for agents)

Captures are files; you read them with the CLI. The MicroProfiler window
(View > MicroProfiler, Ctrl+F6; Ctrl+F6 in the standalone player)
opens the same files.

## Capture

```sh
rustudio PLACE.rbxl --play --no-ui --headless --profile-capture out.rsprof --seconds 8
rustudio PLACE.rbxl --play --no-ui --headless --profile-capture out.rsprof --seconds 8 --instr
rustudio-player PLACE.rbxl --headless --profile-capture out.rsprof --seconds 8
```

- Recording starts after the `--bench` warm-up (3 s, `RUSTUDIO_BENCH_WARMUP`),
  from Play's start with `--play`, and lasts `--seconds` (default 10).
  `--fixed-dt 1/60` makes the window cover the same simulated frames on any
  machine.
- `.rsprof` is the native format (gzip JSON). Any other name writes Chrome
  trace JSON (Perfetto, chrome://tracing). Both read back everywhere.
- `--instr` (or `RUSTUDIO_BENCH_INSTR=1` / `RUSTUDIO_PROFILE_INSTR=1`): every
  scope also counts the thread's retired instructions. On a loaded,
  shared machine instruction counts barely move while times swing by 15 %
  or more, so use them for before/after work. Linux counts instructions;
  Windows counts CPU cycles (`capture.instr_unit`): never compare
  the two.
- `RUSTUDIO_PROFILE_NO_GPU=1`: no GPU timestamp queries.

## Report

```sh
rustudio --profile-report out.rsprof [TOP] [--spikes N] [--json]
```

Text by default; `--json` is the stable form (schema
`rustudio-profile-report/1`). Every per-frame number is a mean over all
display frames, 0 for frames a scope didn't run in.

| key | what |
|---|---|
| `capture` | `app`, `build` (git sha of the binary; empty if unknown, e.g. rustudio-player), `host`, `platform`, `cpus`, `gpu`, `context` (Edit/Play · place), `load_avg` (1/5/15 min, Linux), `unit` (`ms` or `instr`: the primary unit), `instr_unit`, `alloc_tracked`, `duration_s`, `spans`, `display_frames` |
| `frames.{render,physics,heartbeat,gpu}` | `count`, `per_second`, `mean_ms`, `stddev_ms`, `p50_ms`, `p95_ms`, `p99_ms`, `max_ms`; render adds `main_busy_ms_mean` and, with instructions, `main_busy_minstr_mean`/`_stddev` (the display thread's work per frame: the best single number for A/B) |
| `lanes[]` | `name`, `title`, `kind`, `spans`, `busy_pct`, `dropped`, `display_frames` |
| `scopes[]` | sorted by self cost per frame (primary unit): `name`, `category`, `source` (`crates/…/file.rs:LINE` where the scope opens), `source_sites` (>1: one name, several sites), `lanes`, `calls`, `calls_per_frame`, `frames_present`, `self_ms_per_frame`, `self_ms_stddev`, `self_ms_frame_p95`, `incl_ms_per_frame`, `call_ms_p50`/`_p95`/`_max`, `alloc_bytes_per_frame`; with instructions also `self_minstr_per_frame`, `self_minstr_stddev`, `incl_minstr_per_frame` (M = millions) |
| `spikes[]` | the N worst display frames: `frame`, `t_s`, `ms`, `main_busy_ms`, `culprits[]` = scopes whose self time that frame beat their own p95, by how much (`self_ms`, `incl_ms`, `frame_p95_ms`, `excess_ms`, `source`) |
| `counters[]` | `name`, `category`, `unit`, `min`, `mean`, `max`, `last` |
| `scripts` | the script profiler's top scripts and functions when it ran (else `null`) |

Self = the scope's own time, children excluded; incl = with children.

## Diff

```sh
rustudio --profile-diff before.rsprof after.rsprof [TOP] [--json]
```

Schema `rustudio-profile-diff/1`: `unit`, `notes[]`, `frames.*`
(`a_mean_ms`, `b_mean_ms`, `delta_ms`, `delta_pct`, `verdict`),
`main_lane_busy_per_frame`, `scopes[]` sorted by the size of the change in
self cost per frame (`a_self`, `b_self`, `delta`, `delta_pct`, calls per
frame, `verdict`, `source`), `counters[]` (means and delta).

Instructions are the unit when both captures counted them, else ms.

### The noise rule

`verdict` is `slower` / `faster` only when all three hold:

1. The means differ by more than 3 standard errors. The errors come from
   the means of 10 contiguous blocks of frames per capture: neighbouring
   frames are alike, so single frames would overstate the certainty.
2. ms: at least 15 % and 5 µs. Instructions: at least 3 % and 0.02 M.
   Times also move with the machine's load between runs, which one capture
   can't see (two runs of one build on Windows differed by 16 % in ms; in
   instructions by 0.0 % on the main lane).
3. Otherwise the verdict is `noise`. `new` / `gone`: the scope ran in only
   one of the two.

Before trusting a ms `slower` under ~30 %, repeat both captures or switch to
`--instr`.

## Measuring the editor chrome (E1)

Two traps, both of which produce a capture that looks fine and says nothing
about the UI:

- **`--headless` is only legal with `--no-ui`** (`src/lib.rs` refuses the pair),
  and `--no-ui` never draws the panels. To measure the chrome, capture with the
  UI **on** and no `--headless`. `--profile-capture` makes the run a test run, so
  on Linux it re-runs itself inside gamescope: no display needed.
- **The camera and the window size are part of the fixture.** Two captures from
  different cameras or window sizes are not comparable. Pass `--window WxH`
  (and `--fixed-dt 1/60` for the same simulated frames), or use a place whose
  camera script pins it — `tools/perf/gen_place.py` writes one.

`tools/perf/measure.py` wraps the whole loop:

```sh
# A large, reproducible place (the real places are better still, see below).
python3 tools/perf/gen_place.py --preset large --out /tmp/perf-large.rbxlx

# One capture of the editor, plus the A/A noise floor of this machine.
python3 tools/perf/measure.py --bin rustudio --place /tmp/perf-large.rbxlx \
    --out /tmp/e1 --mode play --seconds 10 --instr --aa

# The same place on the candidate build, judged against the baseline.
python3 tools/perf/measure.py --bin rustudio-candidate --place /tmp/perf-large.rbxlx \
    --out /tmp/e1-after --against /tmp/e1/base-a.rsprof --instr

# Re-read captures already on disk (no RForge needed).
python3 tools/perf/measure.py --report /tmp/e1/base-a.rsprof
python3 tools/perf/measure.py --diff /tmp/e1/base-a.rsprof /tmp/e1-after/base-a.rsprof
```

It prints the per-category self cost, the **UI total** and its share of the
frame, the chrome's scopes sorted by cost, and the chrome's counters. On a
diff it reads the CLI's `verdict` and refuses to call a change a win when the
A/A control (the same build against itself) moved as much — see the noise rule
above. Both scripts have a `--self-test` that CI runs.

Prefer a **real** place when you have one: the fidelity harness's `place_a`
(`~/.local/share/rustudio/places/place-a.rbxl`), `place_b` (`~/games/place-b`,
place file `place-b/og.rbxl`) and `place_c` (`~/games/place-c`) are the ones the
perf gate already uses (`tools/fidelity/fidelity.py perf`, 60 fps floor).
`gen_place.py` is the reproducible stand-in for when they are not on the machine.

### The chrome's scopes and counters

`src/ui_profile.rs` documents the full table. In short: `dock_panels` (the dock),
`panel_replay` / `panel_capture` / `panel_anim_draw` (the paint cache: hit, miss,
and the deliberate redraw while the chrome animates), `panel_windows` (native
pop-out OS windows), `ui_floating_windows` / `ui_floating_body` /
`ui_floating_exit` (the in-app floating windows: whole pass, hosted panels,
close dissolves), `panel_fx_tick` / `panel_fx_ghosts` and `ui_exit_fx` /
`ui_exit_fx_capture` / `ui_exit_fx_fade` (the exit faders), `ui_counters` (the
sampling itself). All are `Cat::Ui`.

Counters: `dock tabs`, `floating windows`, `floating windows minimized`,
`popped-out windows`, `panel snapshots`, `panel ghosts`, `exit ghosts`,
`ui animating`. Two readings worth remembering:

- `panel ghosts` that never falls while a window is dragged means a panel is
  being read as closed every frame — the floating-window bug. It should be 0
  for a window that is merely moving.
- `panel snapshots` at 3 with `panel_replay` dominating `panel_capture` means
  the paint cache is working; the reverse on a stationary editor is a regression.
  `ui animating` at 1 explains misses: while the chrome moves, the dock geometry
  changes every frame and panels deliberately redraw.

## Categories

Frame, Render (CPU side), GPU (timestamp queries, on the GPU lane), UI
(editor panels, egui), Physics, Script (Luau), Animation, Network, Assets,
Audio, Input, GUI (in-game GUI layout and text), Pathfinding, Wait (idle,
waiting on a worker; time in a frame no scope covers counts here), Other.

## Adding scopes

```rust
let _s = rustudio_core::profiler::scope("my_step", rustudio_core::profiler::Cat::Physics);
let _s = rustudio_core::bench::scope("my_step"); // category from the name
rustudio_core::profiler::counter("my count", Cat::Physics, n as f64);
```

A scope records its source line by itself (`#[track_caller]`). While the
profiler is off a scope costs one atomic load (about 1 ns); recording, about
60 ns.
