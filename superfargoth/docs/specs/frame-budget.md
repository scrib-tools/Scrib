# Frame budget

Status: design, 2026-12-21, revised the same day to the owner's answers. Nothing built. Asked by the 2026-12-14 regression
review ("a budget per pass before the next look feature lands", `docs/reviews/perf-regression-2026-12-14.html`) and the
2026-12-21 reality check (`docs/reviews/reality-check-2026-12-21.html` §3). Wiki: [frame and views](../../../docs/wiki/engine/frame-and-views.md).
Ledger: [perf](../../../docs/ledger/perf.md). Method: `bevyrrowind/docs/perf.md`, `docs/reviews/bench-method-2026-11-23.md`.
Related: [feature switches](feature-switches.md) (the live switch and its flip probe), [tunables](tunables.md) (presets).

Setup for every number unless stated: RTX 4060 laptop, 2560x1440 output, standing `balmora` scenario, profiling exe with DLSS.

## 1. Targets: a floor and an aim

Owner, 2026-12-21: "60 fps should be the bare bare bare minimum for High on my laptop ... I strive for 120 fps whenever
possible". This replaces "High 11.1 / Medium 8.3" in CONTRIBUTING.md "Design constraints" (**that line must be updated**, and
the 11.0 ms `max_frame_stat` gates of the eight `bevyrrowind/benchmarks/exterior_*.json`).

| Preset | Floor: median, never crossed, whole game running | p99 floor | Aim, "whenever possible" | Measured median | Measured p99 |
|---|---:|---:|---:|---:|---:|
| High | 16.7 ms (60 fps) | 20 ms | 8.3 ms (120 fps) | **15.38** (12-14 evening) | 17.47 |
| Medium, at its own upscaler | 11.1 ms (90 fps) | 13.3 ms | 8.3 ms or better | **unmeasured** as shipped | |

- **p99 decision** (the owner had no view): p99 ≤ 1.2 × the median floor. Source: Android's "optimal curve" example is a 16.6 ms
  average with a 19.2 ms P99 (1.16x), called smooth, "no micro-stutters"
  ([Android, Frame rate](https://developer.android.com/games/optimize/framerate)). Hitches over 2.5x the median stay a separate gate.
- **Medium may use its own preset's upscaler** (owner: "I guess so"): `render.upscaling = auto`
  (`bevyrrowind/base/records/graphics_presets.ron:147`), which picks DLSS Performance (1280x720) at 1440p
  (`bevyrrowind/crates/mw_environment_bevy/src/render.rs:35-36`). The 16.34 ms of 12-14 forced DLSS Quality: Medium's effects at
  High's resolution (`benchmarks/runs/skylight_medium_20261214/`, ledger `perf.md:20`). Medium as shipped has no measurement.
- High source: `bevyrrowind/target/perf/tc1214_new2/summary.md` (ledger `perf.md:13`). GPU-bound: 13.82 ms timed GPU, main
  thread 7.96, render thread 8.64. One standing view, a week old; the walk was last measured on 11-30 (13.77 ms, main 11.95, p99
  22.2; `perf.md:59`).
- **October numbers are not comparable**: until the BG-115 fix of 11-30, "DLSS Quality" rendered 1280x720; since, 1707x960, about
  +2 ms on the pixel-bound passes (`perf.md:18`, `:59`). The near-120 fps the owner remembers was at the smaller size.
- Besides resolution, Medium differs from High only in water (−0.96 ms) and post (−0.11): no `sg.*` group drives a pass added
  since November (`graphics_presets.ron`: `sg.lighting` = probes + SSAO, `sg.sky` = `sky.clouds.map_per_sample` only).

## 2. Who gets the frame

The floor is a whole game's frame. The reference came from Cyberpunk, a full game with NPCs, AI, physics and scripts; our measured
frame is mostly rendering in a nearly empty world. So the floor splits three ways:

**floor = reserve + game share + rendering**

- **Reserve** (heat and run-to-run variance, plus looks already planned): 6 % of the floor (the 12-14 evening ran ~6 % faster than
  the morning on the same exe, review "What happened") plus 0.5 ms (High) / 0.2 ms (Medium) for the review's planned looks
  ("bright exposed patches, atmospheric rays"). High 1.5, Medium 0.9 ms.
- **Game share**: NPCs, AI, physics, scripts, combat, animation, the extra draws and skinned bodies they bring. **Unmeasured.** It
  lands mostly on the main thread (AI, scripts, physics), then the render thread (draws, skinning) and the GPU (bodies, effects).
  Sized by two runs (§4): the 18-person village (`level-village`, with and without its actors) and the NPC fight
  (`level-sparring`, traced). Until then it is a named unknown `G`, per thread.
- **Rendering** gets the rest: High ≤ 15.2 − G, Medium ≤ 10.2 − G, per thread.

**Consequence today.** High rendering measured 15.38 ms on a thread budget of 15.2: G ≤ −0.2 on the GPU. **The game has nothing
left** on High's GPU, before the features landed since 12-14. On the main thread, standing, G ≤ 2.2 ms (10.2 − 7.96, the CPU
threads take Medium's budget since presets barely scale CPU work); on the walk, G ≤ −1.75. At the aim (8.3 ms) rendering must
drop by more than 7 ms on High. Rendering alone has to sit well under the floor.

### GPU, High (rendering ≤ 15.2 − G)

Measured = `tc1214_new2` per-pass table (Bevy-timed, ms per frame). Gap + = must shrink. G comes out of these lines once sized.

| Line | Passes | Measured | Budget | Gap | How it shrinks |
|---|---|---:|---:|---:|---|
| Untimed work and waits | frame − timed (sun cascade draws have no timer, review 11-30) | 1.56 | 1.5 | +0.06 | a timer on the cascades first |
| Main pass | `main_opaque_pass_3d` (terrain ~2.1 of it, `perf.md:18`) | 4.31 | 4.0 | +0.31 | `terrain.hex_tiling.sides` −0.19 (measured, `perf.md:11`); cliff rock on gentle slopes −0.3..−0.4 (estimate, `perf.md:12`); §7 |
| DLSS Super Resolution | `dlss_super_resolution` | 2.07 | 2.1 | 0 | fixed at 1440p output |
| Depth prepass | `early prepass` | 0.73 | 0.75 | 0 | |
| Transmissive | `main_transmissive_pass_3d` | 0.61 | 0.4 | +0.21 | what it draws was never looked at (review 12-14) |
| Sky light in alleys | `sky_visibility` | 0.89 | 0.9 | 0 | §7 |
| Sun visibility | `sun_visibility` | 0.50 | 0.5 | 0 | |
| Clouds | `clouds_*` (7 passes) | 0.91 | 0.9 | 0 | |
| Atmosphere and fog | `atmosphere_luts` (0.37, every frame), `atmos_froxel_*`, `render_sky`, ... | 0.84 | 0.8 | +0.04 | |
| Water | `water_caustics` 0.76, `water_velocity` 0.31, fft, sspr, snapshot, mips, `surface_trail` | 1.47 | 1.0 | +0.47 | caustics one-plane mode −0.49 (measured, `perf.md:9`): passed and default since 12-15 (WA-26, ledger `water.md:45`), after this measurement |
| Post | `ssao`, `bloom`, `tonemapping`, `upscaling` | 0.85 | 0.85 | 0 | |
| Probes, Bevy bookkeeping, ~20 small passes | `lightprobe_*`, culling, clustering, grass, ... | 0.63 | 0.65 | 0 | |
| **Sum** | | **15.37** | **14.35** + 0.85 for accepted features = 15.2 | **+1.0** | before G |

### GPU, Medium at its own upscaler (rendering ≤ 10.2 − G)

Measured = `skylight_medium_20261214` arm `on`, run 1, at forced DLSS Quality. "After fixes" removes that evening's fixes:
`clouds_irradiance` 0.66 → 0.03 (`perf.md:19`), terrain arithmetic −0.38 (`perf.md:13`). Pixel scaling uses the 12-14 review (9.4 ms
of the GPU frame scales with pixels; Performance renders 0.56x Quality's pixels).

| Line | Measured | After fixes (est.) | Budget | Mechanism (tunables that join an `sg.*` group in `graphics_presets.ron`) |
|---|---:|---:|---:|---|
| Untimed work and waits | 1.69 | 1.69 | 0.8 | resolution |
| Main pass | 5.04 | 4.66 | 2.4 | resolution (80 % per pixel, `perf.md:18`); `terrain.hex_tiling` off (−0.88 at High) in a new `sg.terrain` |
| DLSS SR | 2.22 | 2.22 | **2.8** | Performance's pass costs more: 2.8 vs 2.1 ms (`bevyrrowind/docs/perf.md:436`, 10-12; re-measure) |
| Prepass | 0.82 | 0.82 | 0.45 | resolution |
| Transmissive | 0.64 | 0.64 | 0.3 | unknown until looked at |
| Sky light | 0.95 | 0.95 | 0.3 | `gi.sky.resolution_divisor` 4 (−0.60 at High) into `sg.lighting`; off = −1.21 (measured on Medium, `perf.md:20`) |
| Sun visibility | 0.55 | 0.55 | 0.25 | `sky.sun_vis.samples` 8 (−0.14 at High) into `sg.sky` |
| Clouds | 1.46 | 0.83 | 0.55 | `sky.clouds.march.steps` 64 (−0.14 at High) into `sg.sky` |
| Atmosphere and fog | 0.90 | 0.90 | 0.5 | froxel grid into `sg.sky`; resolution |
| Water | 0.61 | 0.61 | 0.5 | already `sg.water` |
| Post | 0.80 | 0.80 | 0.5 | resolution |
| Probes + small passes | 0.67 | 0.67 | 0.45 | |
| Accepted features (§3) | | | 0.4 | |
| **Sum** | **16.35** | **~15.3** at Quality | **10.2** | −5.1 before G |

On paper the mechanisms reach it, ±1 ms: Performance resolution −3.5 (−4.1 pixel share, +0.6 for the SR pass), sky light divisor 4
−0.6, hex tiling off −0.5 (scaled), sun and cloud steps −0.3, total ≈ −4.9. Estimates until the Medium baseline of §4. G then has
to come from the same lines: Medium's real margin is the values audit (§7).

### Main thread (both presets, ≤ 10.2 − G)

| Line | Standing 12-14 | Walk 11-30 | Budget | Note |
|---|---:|---:|---:|---|
| PostUpdate | 3.70 | 6.52 | 3.5 | groundcover is only ~0.1 of it (trace 12-06); rest unexplained |
| Fixed step (60 Hz) | 1.55 | 1.67 | 1.0 | 0.21 on 11-17; 32 → 98 FixedUpdate registrations |
| Update | 1.44 | ~1.4 | 1.5 | |
| PreUpdate | 0.46 | 0.81 | 0.4 | tunable binds folded 11-30 (walk unmeasured since) |
| First + Last, other | 0.82 | | 0.9 | |
| **Busy** | **7.96** | **11.95** | **7.3**, the rest (2.9) is G and growth | walk +4.6 over 7.3 |

Render thread: busy 8.64 standing (graph encoding 5.24, sun cascade encoding 1.09 of it), 9.91 on the 11-30 walk; budget
10.2 − G. One line until it binds.

## 3. Unfinished features are not measured

**Rule (owner, 2026-12-21).** A feature whose look has not passed the owner is **on in its test scene and off in the real game**, so the
baseline does not pay for it. It is measured when its look passes, before it becomes the default (§5).

Today this turns off in the real game (each by its base mod override or its framework default; the test scene's level sets it on):

| Feature | Switch | Today in the real game |
|---|---|---|
| River and lakes as simulated water | `water.network.world` | stays on (owner 2026-12-17, again 12-21: "ideally yeah it should replace the water"): the aim is that it replaces the old water |
| Foam | `water.foam.look`, `water.foam.field` (`sf_water_bevy/src/foam.rs:26`, `foam_field.rs:33`) | on → **off** (built 12-21; the older foam draws instead) |
| Water reactions and wakes | `water.reactive` (`sf_water_bevy/src/reactive_tunables.rs:7`) | on → **off** (built 12-21) |
| Shore (sand, rim swell, warm-up) | `shore.enabled`, `shore.sand`, `shore.swell.from_sea` (`sf_shore/src/tunables.rs:22, 62`) | never ran in the game: only levels add the shore plugin (`mw_exterior_bevy/src/level/shore.rs:114`). Its sand look did reach the game's beaches (`terrain.sand_look`): → **off** (built 12-21) |
| River network drawing | `water.network.draw` (`mesh`/`map`, `mw_environment_bevy/src/water_network.rs:59`) | a mode, not on/off: stays, measured when accepted |
| Terrain blending | `terrain.blend.enabled` (`sf_terrain_bevy/src/blend.rs:60`) | on → **off** (built 12-21): its look passed (TR-BL1; owner 12-21 "visually, it works everywhere"), its cost, measured in its scene 12-21 (console `ab`, native TAA, probably 1080p): GPU +0.23 ms Medium, +0.30 ms High, main pass, CPU within noise; inside the accepted-features line (0.4 / 0.85). Left before it is on: the same `ab` in `balmora` (the +10-13 ms of ledger `terrain.md` 2026-10-20 was the removed first version) |
| Surf spray | no switch found (`sf_shore_bevy/src/spray.rs`) | needs a switch before anything |

Owner-accepted and on (measured in the baselines): groundcover blades, clouds v2, sky light (ledger `perf.md:20`).

## 4. What gets measured now

| Run | Method | Windows, min |
|---|---|---:|
| Baselines after §3's switches are off | `perf suite`, 1 run + warm-up: `balmora`, `balmora_walk`, `seyda_neen` × High (DLSS Quality), Medium (own upscaler) | 8, ~8 |
| Game share, village | `perf suite` on `level-village`, arms `base` and `--off actors`: main/render/GPU per 18 people | 3, ~3 |
| Game share, fight | one traced run in `level-sparring` (`perf trace`) | 1, ~2 |
| **Total** | | **12, ~13 min** (over the 10-minute line: needs the owner's go, when the GPU is free) |

Everything else in §3: **when accepted**, with the console command of §5 in the feature's scene and in `balmora`/`seyda_neen`.

## 5. Measuring in the running game, and the gate

Dev time is bound by builds and tests (owner: "all the A/B tests should be done in game with consoles"). Today the bench-grade flip
(`perf ab`, `bevyrrowind/crates/mw_devtools_bevy/src/perf/flip_ab.rs`) exists only as a start-up option of a bench launch; the
Features panel's quick A/B (`switch_probe.rs`, 3 rounds) only for feature switches.

**Console command `ab <tunable> <A>,<B> [pairs]`** (and `sweep <tunable> <v1>,<v2>,...` for §7), in any running dev session,
the owner's daily sitting included:

- **Reuses**: `sf_diag::flip_ab` (the A B A B schedule, per-phase stats, Δ = median of paired B − A, `ab.md`); `flip_ab::live_refusal`
  (refuses `restart`/`bake` lifetimes and start-up switches); the `FlipAb` drive system (sets the value through `SetTunable`);
  the switch probe's per-frame feed (`PerfFrameFeed`, kept alive by `PerfGaugeDemand`) for frame, main, render and GPU ms; its
  camera-still check (`diag.switch.still_m`, `still_deg`).
- **New**: starting mid-session from the console (today `FlipAbPlugin` is built at start and phases come from `DiagScenario`); phases
  recorded from the feed; per-pass GPU deltas from the `render/<pass>/elapsed_gpu` counters (feature-switches FS-C2); the session's
  own value restored at the end; a refusal or "moved"/"unfocused" flag instead of a number when the camera moved or the window
  lost focus; the result printed in one line per thread; **one ledger line appended to `docs/ledger/perf.md`** (date, exe commit +
  dirty, scene, camera, preset, Δ frame/main/render/GPU, top 3 passes, verdict against 0.5 ms).
- **So every feature needs a live switch.** A restart-only feature is measured by `perf suite` arms and says why it cannot be live.

**The gate.** A feature turns on by default only with a measured cost inside its budget line, per preset. Its evidence is that ledger
line (or a `perf suite` line for restart-only work), named in the commit that turns it on. "On by default" = the declared default
enables it, or any `sg.*` level at High or Medium does, or a base mod override does. Opt-in work may land unmeasured; work with no
switch cannot pass.

**Enforcement** (built 2026-12-23, never run on a graphics card). (1) Budgets as data: `bevyrrowind/benchmarks/budget.high.json` and
`budget.medium.json`, one `max_sum` gate per line of §2 (the sum of its passes' medians) plus the floors of §1. A scenario names them
(`"budgets": { "high": "budget.high.json", .. }`: `exterior_balmora`, `_walk`, `exterior_seyda_neen`), and a run gets those of the
`sf.graphics_preset` it ends at, beside the scenario's own gates; `custom` gets none. One file per preset, not per scenario and preset
as first planned, so a budget line stands once. A pass that reports nothing counts as 0 and is named; a line with no timer at all
fails. One `max_rest` gate holds every timed GPU pass that no line names to §2's "small passes" budget and names the five largest, so a new
pass cannot hide (a timer inside another timer counts twice there). No gate: the untimed line. The budgets are targets, so today's runs fail several of them.
(2) `node tools/feature-cost-census.mjs --check`, in the `policy` job: a `def!(bool ..)` / `def!(choice ..)` that is on in the game (its
default, the base mod, or a Medium or High preset) needs a line in `docs/ledger/` with its full name and a number of ms, or
`// cost: none (<reason>)` at its declaration. The 108 of 2026-12-23 without one are named in `tools/feature-cost-baseline.json`, which
may only shrink. The job only reports it until version 1 (2026-12-25), so that branches begun earlier still merge.

## 6. The nightly check

A nightly check is a benchmark that runs by itself at night while nobody uses the laptop, and tells the next session if the frame
got slower. **No build, no second checkout.**

**As built** (2026-12-23, `bevyrrowind/tools/nightly_bench.mjs`; its rules pass on a made-up launcher, never run on the laptop):

- **Start** (left to the owner, nothing creates it): a Windows Task Scheduler entry, daily at night, that runs
  `node bevyrrowind/tools/nightly_bench.mjs` in the repo root. Start only if idle; AC only (the default
  `DisallowStartIfOnBatteries`); *not* `StopOnIdleEnd`, since a game window holding the display awake reads as "not idle"
  ([Task idle conditions](https://learn.microsoft.com/en-us/windows/win32/taskschd/task-idle-conditions)). By hand first: `--dry-run`, then a night.
- **What it benches**: the profiling exe already built, copied beside itself as `nightly-<hash>.exe` (the DLSS files are there). Same
  SHA-256 as a night with all six results: nothing to do. The commit is the one checked out when the exe was written (reflog), a
  hint: the exe does not say it. The count of uncommitted files is taken at night, not at the build.
- **Runs**: `perf suite nightly_<time> balmora balmora_walk seyda_neen`, arms high and medium at their own upscalers, 1 run each + one
  warm-up: 7 windows. Up to 4 more to confirm.
- **Never over somebody's work**: the suite's quiet checks with `--max-wait-min 10` and the new `--stop-when-busy`: still busy, no
  window opens and the suite ends. Without that switch the suite starts anyway and flags the run. `--retries 0`: a lost focus ends the
  night, in the warm-up too. Another bench's lock skips it, and is asked again before each confirming run. The keyboard and mouse are not read: the entry's "only if idle" is what guards the start.
- **Results**: `target/perf/nightly_<time>/`; one row per scenario and preset in `target/perf/nightly/history.csv` (median, p99, main,
  render, timed GPU, every §2 line). A run the suite dropped or could not check gives no row. Another GPU driver, upscaler or window
  size starts a new baseline instead of an alarm.
- **Regression**: over 0.5 ms (median, a thread, the timed GPU or a §2 line; p99 is only recorded) against the last good night. The
  worst case runs again, old and new exe in turn (old, new, old, new). Slower in both pairs and over 0.5 ms in the mean: one line in
  `docs/bugs.md` "Diagnostics, perf, gates" with both commits, and that night becomes the baseline. Else the old baseline stays;
  when the confirming was disturbed, the next night benches the same exe again, against the program before it, and what was
  suspected goes first. An old exe that is gone, or fails twice, confirms nothing: that night is the new baseline for every case it
  concerned. A night that measured only some cases is `partial`, said by `--brief` and run again.
- **Told**: `.sessions/NIGHTLY.md`. `--brief` prints its first line unless all is well, for a second SessionStart hook beside
  `tools/wiki-check.mjs drift --brief` (`.claude/settings.json`; not added, the owner's to decide).
- **Not covered**: a loss that creeps in by less than 0.5 ms a night (read the history); a second fault hidden behind the worst case
  (listed in `NIGHTLY.md`, not run again); a locked screen (BG-225).
- **Missing**: the scenario list as data (today Rust, `bevyrrowind/apps/bevyrrowind/src/perf/cli.rs:30-120`).
- **Later**: the plain engine sample (no Morrowind data) becomes the first nightly scene; the Morrowind scenes become a second tier.

## 7. The values audit

Owner: many values were never checked or came from guesses; a pass can be slow because its values are wrong or it does too
much, not only because its code is. Method, per pass in cost order:

1. **List its cost drivers**: resolution scale, sample and step counts, distances, cascade and plane counts, texture sizes,
   update rate (every frame or sliced), and the work it does out of sight (e.g. caustic planes drawn whenever water is in view).
2. **Read each one's declared source.** `Source::Guess` share by crate (grep, 2026-12-21): `sf_water_bevy` 85 of 123 `def!`,
   `sf_surface_bevy` 30 of 36 (`sky_visibility.rs` 14 of 15), `sf_terrain_bevy` 20 of 36, `sf_atmos_bevy` 18 of 75 (`sun_visibility.rs`
   4 of 7), `sf_sky_bevy` 8 of 27.
3. **Compare with a shipped engine's default**, from a source read in the audit run (UE cvars and `BaseScalability.ini`, HDRP
   defaults, Bevy's own), or write "no source". None was read for this spec.
4. **Step it live** with `sweep` (§5) in the pass's test scene: ms per value, one ledger line.
5. **The owner picks**: a live toggle between today's value and the cheapest candidates in one scene; the cheapest value the owner
   cannot tell apart wins. The tunable's source becomes `Measured` or `Owner` with the ledger date.

**Order** (12-14 ladder, `perf.md:18`, and the per-pass table): main pass terrain (hex tiling contrast and sides, cliff angles,
parallax layers 32 and relief steps 5); sky light (`gi.sky.resolution_divisor` 2, `gi.sky.steps` 10); water caustics and velocity
(cascade size, plane distances, redraw rate); transmissive (what it draws); sun visibility (`sky.sun_vis.samples` 16); clouds
(`sky.clouds.march.steps` 120); atmosphere LUTs (size, every frame); froxel grid; prepass; sun shadows (3 cascades to 205 m,
untimed on the GPU, 1.09 ms encoding). Measured option costs already in the ledger (`perf.md:18`) are step 4's first points.

## 8. Paying back first

| # | Work | Expected | Basis |
|---|---|---|---|
| 1 | Medium at its own upscaler (accepted) + the new passes into `sg.*` groups | −3.5..−4.1, then −1.5..−2.0 ms at Medium | estimated from the 12-14 review, `perf.md:436`; per-tunable costs measured at High (`perf.md:18`, `:20`) |
| 2 | §3's switches off in the real game | unknown | rows built 2026-12-21 (`bevyrrowind/base/records/tunables.ron`) |
| 3 | Values audit (§7), terrain and sky light first | unknown per value; ladder options sum −1.5..−2 at High | measured, review 12-14 |
| 4 | Fixed step 0.21 → 1.55-1.67: one traced walk names the systems | up to −1.4 main | estimated, review 11-30 |
| 5 | PostUpdate: ~~groundcover reconcile on ring change~~ dropped 12-22 (the system takes 0.09 ms, and overlaps others); trace the rest | unknown | measured, trace 12-06 |
| 6 | ~~Caustics one-plane mode as default~~ done 12-15, after the 15.38 ms baseline | −0.49 GPU | measured, `perf.md:9` |
| 7 | Transmissive: find what it draws | ≤ −0.6 | unknown |
| 8 | 11-30 fixes never benched (sun visibility adaptive samples, binds folded on the walk) | unknown | `perf.md:59` |
| 9 | Engine basics (industry audit 2026-10-12): occlusion + prepass (#15, #17; prepass measured slower in October), terrain virtual texture (#25; terrain ~2.1 ms), static shadow caching (#14) | unknown each | audit rows. Done since: size culling (`lod.size_cull.*`), precombined statics; caster size culling reverted (−0.3, `statics.md:36`) |

## 9. Reuse check

Bevy's render diagnostics already time every pass (stored as `render/<pass>/elapsed_gpu`). Our harness (`sf_diag`, `perf suite`,
`perf ab`, the switch probe) has gates per counter, baselines, quiet checks and a bench lock; the console command and the census
are thin layers on it. No Rust crate gates a game's frame (`criterion` times CPU functions).

## 10. Industry comparison

- **Unreal**: scalability groups, each level a block of cvars in `BaseScalability.ini`
  ([Scalability reference](https://dev.epicgames.com/documentation/en-us/unreal-engine/scalability-reference-for-unreal-engine)):
  our `sg.*`, which new passes never joined. Epic: pick a frame budget (30, 60 or 120 fps), profile "directly on your target
  hardware", keep "free resources ... in cases of unforeseen system variability"
  ([profiling introduction](https://dev.epicgames.com/documentation/unreal-engine/introduction-to-performance-profiling-and-configuration-in-unreal-engine)):
  our reserve. Gauntlet runs the game, captures CSV stats and PerfReportTool charts them
  ([forum guide](https://forums.unrealengine.com/t/gauntlet-automated-testing-and-performance-metrics-in-ue4/143796)).
- **Unity**: the Performance Testing package measures frames with warm-up and a count (default 7), avoids measuring under 1 ms,
  aims for < 5 % deviation ([writing tests](https://docs.unity3d.com/Packages/com.unity.test-framework.performance@3.0/manual/writing-tests.html)).
- **Android**: average, P90 and P99 frame times, P99 as the stutter indicator ([Frame rate](https://developer.android.com/games/optimize/framerate)): our p99 floor.
- **Studios**: Activision tracks performance and memory automatically across hundreds of PCs and devkits
  ([GDC 2018](https://www.gdcvault.com/play/1025324/Automated-Testing-and-Profiling-for)); ours is one laptop at night.

Not found with a source: a published per-pass budget from Epic or Unity, or a regression threshold in ms; the 0.5 ms line is ours.

## 11. Answered by the owner

**The nightly check** (2026-12-21): yes, the laptop, plugged in and untouched at night, may open the game for about ten minutes.
