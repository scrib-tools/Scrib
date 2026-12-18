# Shore simulation (Swash port)

Status: S0 written 2026-12-18; S1 in progress (see the session handoff). Owner's order 2026-12-18: "We have a test 'shore'
scene. Port it there, now. You can port everything (even the assets). That project clearly has been thought of carefully so
don't be sloppy, don't take shortcuts."

Source: [Swash](https://github.com/Zicore/swash) at commit `3ff9796` (MIT, clone `D:/Gamedev/swash`), a real-time beach in
TypeScript + WGSL on WebGPU: a shallow-water solver on a 72 m square at ~4 cm cells, surf (bores, rollers, foam born from the
physics and carried by the flow), wind waves, sand with wetness, spray, underwater, stones. Port maps (cite Swash `file:line`):
`superfargoth/docs/research/swash-port-{sim,look,sand}-2026-12-18.md`. Where a map and the Swash code disagree, the code wins
("Map corrections" below). Licence entry: `superfargoth/THIRD_PARTY_NOTICES.md` "Swash".

## Reuse check and industry comparison

- Reuse order (CONTRIBUTING "How we decide" 2): Bevy has no shallow-water solver and no Bevy crate simulates surf on a beach
  (bevy_water, bevy-aqua: FFT or Gerstner seas without run-up). Swash is a complete, documented, MIT beach whose constants are
  sourced in its `docs/notes`; the owner chose it (2026-12-18). We port it.
- Canonical technique: depth-averaged shallow-water equations on a staggered grid, the momentum-conserving upwind scheme of
  Stelling and Duinmeijer (2003) (`sim/water.wgsl:1-3`), the coastal-engineering family of SWASH, XBeach and Delft3D-FM for
  bores and run-up. Shipped games (Sea of Thieves, RDR2, Uncharted 4) draw shore waves as authored scrolling bands; none
  simulates run-up. The comparison goes into `industry-audit.md` once S3 passes the owner's look.
- Our FFT sea (`sf_water`, `sf_water_bevy`) stays everywhere else; inside a level's shore square the sea is Swash's.

## Decisions (owner's session, 2026-12-18; not reopened)

1. **Fidelity.** Swash's maths and its order of passes are ported verbatim: constants, kernels, the time step rule. Nothing is
   "improved". WGSL to WESL is a translation. WGSL-undefined spots (`smoothstep` with edge0 > edge1, e.g. `surf.wgsl:154`)
   become the explicit `1 - smoothstep(edge1, edge0, x)`, with a comment at each. Every module doc cites its Swash file and
   commit `3ff9796`.
2. **Crates.** `superfargoth/crates/sf_shore` (Bevy-free: parameters, tunable defs, placement, the swell component builder of
   `longwaves.ts`, CPU twins of `wavenumber`, `swell_shape`, `sea_at` and the time step rule) and `sf_shore_bevy` (render-world
   compute passes, mesh, materials, plugin). Nothing game-specific in either.
3. **Placement is data.** `sf_level` gets a `shore` field (where the simulated square lies, its size; default 72 m = Swash
   `DOMAIN`, `app/contracts.ts:7`). Cells per side are a tunable per quality preset (Swash low/medium/high/ultra =
   768/1024/1536/2048, `app/quality.ts:58-62`). Swash constants that are tunables by our rules are declared in `sf_shore`
   with unit, range and `Source` (Swash `file:line`), registered by the plugin, listed in the game CATALOG, wired with a headless
   test. Maths constants stay `const` with `// tunables: const (<reason>)`.
4. **Engine seams instead of Swash's browser parts.** The bed is the level's land, sampled into the sand-height texture at
   start; solids are the level's objects, rasterised by `SolidMap`'s rule; sky, sun, exposure, fog, TAA and shadows come from
   our renderer ("Contracts with our renderer"). Where Swash's sky contract has no equivalent in ours, the generic piece is built
   in our renderer and named here. Swash's own sky and post are not ported.
5. **The sea.** Inside a level with a shore square the open sea around it is Swash's (`sea_at`: the same swell components and
   its 3-cascade FFT wind waves), so the rim and the far sea share one function and there is no seam (`render/common.wgsl:7-10`,
   `ocean/seaSample.ts:1-12`). Swell components derive from the level's sea and the real depth at the rim, not from Swash's
   2.2 m shelf constant: the mechanism, not the case.
6. **One scene, live toggle.** `level-beach` gets a kit row switching between the Swash shore and today's water, plus rows for
   the Swash settings the owner plays with (swell height, period, angle, foam amount, foam life). Panel rows, no keys.
7. **float32-filterable.** Swash samples rgba32float/rg32float/r32float with a linear filter (`gpu/device.ts:18-33`). Bevy
   0.20 already requests every adapter feature by default (`superfargoth/vendor/bevy_render/src/renderer/mod.rs:377-398`), so
   nothing is forced (forcing it would fail device creation on adapters without it): the plugin checks
   `RenderDevice::features()`; without the feature the shore logs one line and stays off.
8. **Pipeline constants are shader defs.** Bevy 0.20 passes `constants` and `zero_initialize_workgroup_memory` through
   `ComputePipelineDescriptor` (`superfargoth/vendor/bevy_render/src/render_resource/pipeline_cache.rs` ~755-768), but whether
   the WESL composer keeps `override` declarations is unconfirmed, so `override FRONT_BLOCK`, `RAFT_BLOCK`, `RESTS`
   (`surf.wgsl:49,406`, `SolidMap.ts:25`) become shader defs, one pipeline per value. Each kernel gets an explicit bind group
   layout (Swash's `Kernel` derives them from the call graph, `gpu/kernel.ts:58-88`).

## Architecture

### Frame (`app/App.ts:637-682`, `sim/World.ts:34-41`)

One encoder per frame, in the render world, before our opaque pass:

1. `swellGain = min(1, swellGain + dt / ramp)`, ramp 6 s (`World.ts:21,35`).
2. Solids (static bodies once per change; moving bodies with S7).
3. `Water.step` (`Water.ts:341-452`): clear ledger words 4..7; pass `water`: `prepare` x1, then per substep `momentum` and
   `continuity` (a ping-pong swap after each); ledger copy; copy `surface` mip 0 to `surfaceOld`; pass `surf`: `damp`,
   `compose`, `spread`, `faces`, `foam`, `raft`, `reduce` for mips 2..5.
4. Sand step (S4), probes (later), spray (S5).

Frame dt is `min(0.05, interval)` (`App.ts:475`). The first step resets: still water at sea level, drift reset code 3
(`Water.ts:159`, `water.wgsl:107-110`). Warm-up: Swash advances 12 x 2 s at 1/60 s before showing (`App.ts:71,73,211,224`); we
do the same in the scene's first frames (S3).

### Time step (`Water.ts:325-356`)

```
deepest = max(shelf + seaLevel + 0.9 * swellHeight + 0.3, 1.08 * measured + rise)
dtMax   = min(0.62 dx / (sqrt(g deepest) + 1.6), 0.3 dx / max(1.1 fastest, 1e-3))
steps   = min(20, max(1, ceil(frameDt / dtMax)));  dt = min(frameDt / steps, dtMax)
```

`measured`, `fastest`: GPU readbacks (ledger words 4, 5, f32 bits under `atomicMax`), 1-3 frames old; `rise`: the pour ring
of sources (0 until sources exist). `time += dt * steps`. One `WaterParams` and one `SwellParams` per substep (Swash: 20
buffers, `Water.ts:173`; ours: one buffer each at dynamic offsets, written once per frame). Swell phases are formed on the CPU
in f64 (`longwaves.ts:250-260`).

### Textures (`Water.ts:172-199`; n cells per side, dx = size / n)

`state` rgba32float PP (h, u on the +x face, v on the +z face, bed); `load` r32float PP; `foam` rgba16float PP; `drift`
rgba32float PP; `damp` r32float PP; `surface` rg32float, 6 mips; `surfaceOld`, `surfaceBase` rg32float; `fronts`
rgba16float, `zones` and `rollers` rgba16float PP at `blocks = ceil(n / frontBlock)`, `frontBlock = n >= 1536 ? 8 : 4`;
`slope`, `flow` rgba16float; `raft` rgba16float at `ceil(n / raftBlock)`, `raftBlock = max(2, round(0.375 / dx))`; `ledger`
32 B storage; `solids` rgba16float (top, resting top, -moving bottom, bottom; clear (-1000, -1000, -1000, 1000)); `sandHeight`
r32float; `seepage` r32float (zero until S4). Raw wgpu textures in the render world (per-mip storage views), not `Image`s.

### Local frame and placement (ours)

Swash's square is centred on the origin with the open sea towards -Z (`contracts.ts:1-6`); swell direction PI/2 runs onto the
beach. The solver keeps that frame. A level's `shore` gives the square's world centre (`at`), its `size` and the way to the
open sea (`seaward`, world x/z; default: against the sea's `toward`). `sf_shore::ShoreFrame` maps world to local with one
rotation and a translation; all WGSL runs in local metres, relative to the level sea's `level`. Swash's `DOMAIN_SIZE`,
`SHELF_DEPTH`, `FAR_DEPTH` (`WORLD_WGSL`, `contracts.ts:22-29`) become uniform fields fed from the level.

- **Bed.** At load the level's land height is sampled at each cell centre into `sandHeight` (r32float, n x n). Swash's scene
  contract asks water within 8 m of the rim to reach -SHELF_DEPTH (`world/scenes/types.ts:11-13`). We do not reshape the
  level: `shelf` = the mean depth of the bed under sea level along the seaward rim, measured, and it replaces `SHELF_DEPTH`
  everywhere (wavenumbers, `deepestAhead`, `sea_at`).
- **Far depth.** `far_depth` = the bed's depth 150 m seaward of the rim's middle (Swash's `sea_depth_far` ramp length,
  `seaSample.ts`), at least `shelf`.
- **Shelter.** `scene_shelter` (`world/scenes/types.ts:35-37`) returns 1 (no land in the swell's path inside the square). A
  level-supplied shelter comes with the first level that needs one.
- **Solids.** The level's static objects are rasterised top-down into `solids` by `SolidMap`'s rule (`SolidMap.ts:15-29,50-54`:
  colour max, alpha min; resting bodies write (y, y, -1000, -1000)). Swash draws static bodies once per change (`solids.fixed`,
  `SolidMap.ts:74-85`); ours: a CPU raster of their shapes at load with the same per-cell rule, uploaded once. Moving bodies get
  the GPU pass with S7.

### Swell from the level's sea

Swash's `Swell` defaults (`longwaves.ts:196`): height 0.42 m, period 7.7 s, direction PI/2 - 0.16, spreading 25, peakedness 7,
regular 0.9, crossing PI/4, youngPeak 1.15. Ours: the direction is the level sea's `toward` in the square's local frame plus
the `shore.swell.angle` tunable; height and period are tunables seeded from Swash (Swash's height is the significant height on
the shelf after shoaling, which our sea does not compute from its wind). The 12 components are built by `LongWaves.set`
verbatim, with `shelf` in place of `SHELF_DEPTH`.

### Rim relaxation (`water.wgsl:304-322`)

On all four edges within `rim` (6 m), where the bed is at least 0.1 m under sea level. A straight beach crosses the two side
rims: there the forcing fades out near the waterline as in Swash's lagoon (comment `water.wgsl:310-312`), and the swell forced
on the deep part of a side rim assumes `shelf` depth (the same as Swash's lagoon).

### Draw (S3)

CDLOD patches (`render/Patches.ts`): one instanced grid, 14 levels from 1.6 m, two sets (sand, water), morphing without
stitching. Water material: `render/materials/water.wgsl` + `render/common.wgsl`, reading `surface` (+mips), `slope`, `flow`,
`foam`, `drift`, `rollers`, bed heights, foam bakes (`render/foam/foamBake.wgsl`, `foamTextures.ts`), wind-wave FFT
(`ocean/WindWaves.ts`, `windwaves.wgsl`, `spectrum.ts`). Beyond the square: `sea_at(xz, footprint)` + wind waves on the same
mesh, mixed by `domain_mask = smoothstep(0.1, 3.0, 0.5 size - max(|x|,|z|))` (`common.wgsl:7-10`). Our sea is hidden inside
the square (a hole in `sf_water_bevy`'s ocean: the only change there).

## Contracts with our renderer

| Swash needs | Swash source | Ours |
|---|---|---|
| Sun direction + illuminance | `View.relight`, `View.ts:325-329` | The sky's `DirectionalLight`; Swash's unit is 10 klx (`render/sky/constants.ts:22`): one scale factor in the material uniform |
| Sky reflection, octahedral, prefiltered, no sun disc | `sky.wgsl:74-83,115-127` | The environment map `sf_water_bevy`'s material reads (`docs/wiki/engine/terrain-and-water.md`); if it holds the sun disc, a generic "reflection without the sun" option is built in our renderer (S3 reads it and decides) |
| Ambient SH9 | `Frame.ts:56-63` | Our sky light's diffuse irradiance; `frame_ambient((0,1,0))` = its value straight up |
| Haze extinction per metre | `sky.ts:296` | Our atmosphere fog, applied after the water as for `sf_water` |
| Opaque colour + depth behind the water | `View.ts:384-395` | Our water pass's opaque copy (`specs/water.md` "Water pass") |
| Jitter, motion vectors, TAA | `View.ts:348-358`, MRT 1 | Bevy's TAA/DLSS jitter and motion-vector prepass; the water writes motion only where foam moves (`water.wgsl:326-337`) |
| Shadows | `SunShadow.ts:176-215` | Bevy's directional shadow cascades |

## Where we differ from Swash

- World placement, orientation and depths from the level (above); `DOMAIN_SIZE`, `SHELF_DEPTH`, `FAR_DEPTH` are uniforms.
- `WaterParams`/`SwellParams` per substep at dynamic offsets, not 20 buffers; same layout (`gpu/struct.ts:10-18` is the WGSL
  uniform layout).
- `override` constants are shader defs (decision 8). Bind groups are rebuilt per frame by ping-pong parity, not cached by key.
- Readbacks: a ring of 4 `map_async` buffers (Swash `gpu/readback.ts`), the same 1-3 frame latency.
- Sources and impulses (Swash's bucket, orb, hands) are bound with count 0 until a slice adds a user; the kernel code stays
  verbatim.

## Map corrections (code wins)

- `sea_at` (`ocean/seaSample.ts:82-168`) is the one swell function; `docs/notes/ocean-scales.md` still names `swell_at` and
  `swell_shelter` from before a refactor.
- The rim samples velocity at the cell centre for u and v (`water.wgsl:318-321`), not at a half-cell offset as
  `docs/notes/ocean-scales.md:140` plans.

## Tunables (`sf_shore`, prefix `shore.`)

| Key | Unit | Default | Range | Source |
|---|---|---|---|---|
| `shore.cells` (presets Low 768, Medium 1024, High 1536, Ultra 2048) | cells | 1536 | 256..2048 | `app/quality.ts:58-62` |
| `shore.swell.height` | m | 0.42 | 0..1 | `longwaves.ts:196`, `settings.ts:39` |
| `shore.swell.period` | s | 7.7 | 4..16 | `longwaves.ts:196` |
| `shore.swell.angle` | deg | -9 | -40..40 | `settings.ts:41`, `App.ts:272` (added to the sea's direction) |
| `shore.swell.spreading` | - | 25 | 5..75 | `longwaves.ts:196` |
| `shore.swell.peakedness` | - | 7 | 1..10 | `longwaves.ts:196` |
| `shore.swell.regular` | share | 0.9 | 0..1 | `longwaves.ts:196` |
| `shore.swell.crossing` | rad | PI/4 | 0..1.2 | `longwaves.ts:196` |
| `shore.swell.young_peak` | - | 1.15 | 1..1.5 | `longwaves.ts:196` |
| `shore.swell.ramp` | s | 6 | 0..30 | `World.ts:21` |
| `shore.rim` | m | 6 | 1..12 | `Water.ts:113` |
| `shore.manning` | s/m^(1/3) | 0.021 | 0.01..0.05 | `Water.ts:109` |
| `shore.calm` | m^2/s | 0.01 | 0..0.05 | `Water.ts:111` |
| `shore.foam.gain` | - | 1 | 0..3 | `Water.ts:107`, `App.ts:292` |
| `shore.foam.life` | s | 5.5 | 1..20 | `Water.ts:108` |
| `shore.max_steps` | substeps | 20 | 1..40 | `Water.ts:19` |
| `shore.frame_dt_max` | s | 0.05 | 0.016..0.1 | `App.ts:475` |
| `shore.warmup` | s | 24 | 0..60 | `App.ts:71` |
| `shore.drift_period` | s | 2.4 | 1..6 | `Water.ts:30` |

Kernel constants (Courant numbers, `DRY`, friction terms, foam rates, `LIMIT`, `SIDE_BLEND`, harmonics) are the scheme's
maths: `const` with their Swash line; changing them changes the method, not a trade-off.

## Slices (each ends compiling, its tests green)

| # | Deliverable | Test |
|---|---|---|
| S0 | This spec, SYSTEMS row, ROADMAP line, notices | - |
| S1a | `sf_shore`: tunables, `ShoreFrame`, placement (shelf, far depth from the bed), `LongWaves` port, CPU `wavenumber`, `swell_shape`, `sea_at`, time step rule; `sf_level` `shore` field; `beach-lab` shore line | CPU: dispersion residual ~0, `swell_shape` odd sum 1 and Swash's `swellShape` agree, `sea_at` CPU = `LongWaves.elevation` inside the square, components match Swash's defaults, time step = Swash's numbers (sim map 1.2), an override changes the swell |
| S1b | `sf_shore_bevy` skeleton; `water.wesl` (prepare, momentum, continuity) + `sea.wesl`; ledger readback | GPU (`gpu_tests`, style of `sf_water_bevy` foam field tests): still sea stays still (mass and level within a bound), a swell enters at the rim, runs up the slope and drains back, nothing NaN, ledger deepest = max depth |
| S2 | `surf.wesl` in full (damp, compose, spread, faces, foam, raft, reduce) + the `foam.wgsl` drift functions, `noise.wgsl` | GPU: foam born on a breaking bore and not in still water at a post; foam moves with the current; drift stays finite |
| S3 | First owner look: patches mesh, water material, foam look + bakes, wind-wave FFT, far sea at the rim, our sea hidden in the square, kit toggle, visual check, reachability test | Headless: the scene loads the shore, the system runs there; shader compile log clean |
| S4 | Sand solver (`sim/sand/*`), wetness, sand material | sand mass conserved, wet line follows run-up |
| S5 | Spray (`render/spray/*`) | counts, no NaN |
| S6 | Underwater (`render/underwater/*`) | log-line checks |
| S7 | Stones + rock assets: glbs use `EXT_meshopt_compression` + `KHR_mesh_quantization` (offline conversion to plain glb with gltfpack or glTF Transform, or a loader); ktx2 are BC7 + Zstd (Bevy `ktx2` + `zstd` features); `manifest.json` as data | assets load, solids from the `low` meshes |
| S8 | Flora (`flora.bin.zst`, custom format) | loads |
| S9 | Surf audio from the simulation (`SurfSense`, `audio/*`) | sector energies |
| S10 | Hands and tools (dig, pour, pail): ask the owner first | - |

## Look targets (Swash `docs/notes/look-targets.md` section 4)

Swell period 7.7 +- 0.3 s; run-up v = sqrt(2 a s); pause 0.4-0.7 s; backwash edge 0.4 m below the crest after 1 s; swash zone
3-3.5 m wide; front height 6-9 cm on entry; mirror film 2.4-4.7 s. The owner judges them; agents print numbers only.

## S1b design (read and decided 2026-12-18, not built yet)

The next builder starts here: every fact below was checked in code; the order at the end is the build order.

Facts checked in code this run:
- float32-filterable: Bevy 0.20 already requests every adapter feature under its default priority (`superfargoth/vendor/bevy_render/src/renderer/mod.rs:377-398`: `features = adapter.features()` unless priority Compatibility/WebGL2; then `|= options.features`). Forcing FLOAT32_FILTERABLE in WgpuSettings would FAIL device creation on adapters without it, so do not add it: the plugin checks `RenderDevice::features()` and logs one line + stays off. (Decision 7 updated.)
- Non-view compute: add the system to the `RenderGraph` schedule (`bevy_render::renderer::{RenderGraph, RenderGraphSystems}`), after `RenderGraphSystems::Begin`, before `RenderGraphSystems::Render`, with `mut ctx: RenderContext` and `ctx.command_encoder()` (pattern: `vendor/bevy_pbr/src/gpu_instance_batch/materialize.rs:183-190,298` and `mod.rs:479-488`). Core3d systems run per view: not for the solver.
- Readback: Bevy's `bevy_render::gpu_readback::Readback::buffer(Handle<ShaderBuffer>)` (`gpu_readback.rs:85-140`, copies after the RenderGraph in `render_system`, triggers `ReadbackComplete` on the main-world entity). Make the 32 B ledger a `ShaderBuffer` asset (STORAGE|COPY_SRC|COPY_DST), fetch its GPU buffer in the render world; clear words 4..7 (`clear_buffer(ledger, 16, Some(16))`) in the pass. Main world reads words 4, 5 as f32 bits -> `measured`, `fastest`.
- Pipelines: `PipelineCache::queue_compute_pipeline(ComputePipelineDescriptor { layout: vec![BindGroupLayoutDescriptor], shader, shader_defs, entry_point, zero_initialize_workgroup_memory: true (prepare's workgroup atomics need it), .. })`; layouts as `sf_water_bevy/src/foam_field.rs:466-487`; bind groups as `foam_field_pass.rs:80-125`. Render-world types deref to wgpu: write the solver encode in raw `wgpu` (device, encoder, pipelines, layouts) so the GPU tests (raw wgpu + `shader_tests::compile` via wesl, as `sf_water_bevy/src/{foam_field_gpu_tests.rs:60-70, shader_tests.rs:1-100, foam_gpu_tests.rs:51-62}`) and the render world share it.
- Level data: `sf_level::Land::ground(p)` (land.rs:184, rocks included, `None` off the plain; `height(p)` beyond) is the bed; `Object.at` = bottom centre of the footprint (lib.rs:369), `Shape::height`, `Object::mesh()` triangles (mesh.rs:13). Game seam: `mw_exterior_bevy/src/level.rs:143` `sea_of` and `exterior.rs:475,830` (where the level sea is wired): add `level::shore` next to it and `app.add_plugins(ShorePlugin)` only when the level has a shore.

Decisions:
1. sea module: `shore_sea.wesl` holds SEA_WGSL verbatim; its accessors read a module-scope binding behind a def: `@if(SHORE_SOLVER) @group(0) @binding(9) var<uniform> U: SwellParams;` + `sea_wave/sea_amp/sea_heading` (longwaves.ts:94-99). S3 adds the material's binding under its own def. `scene_shelter` returns 1. No by-value 400 B struct parameters.
2. DOMAIN_SIZE / SHELF_DEPTH / FAR_DEPTH: one `world: vec4f` (domain, shelf, far, 0) appended to SwellParams (heading at 384, world at 400, size 416 B), read through accessor fns. WaterParams stays Swash's 64 B (water.wgsl and surf.wgsl never read the three). Log in spec "Where we differ".
3. Dynamic offsets: P (64 B) and U (416 B) in one buffer each, stride = `min_uniform_buffer_offset_alignment`, `has_dynamic_offset: true`; Impulses (784 B) and Sources (528 B) zero, count 0.
4. Layouts per kernel (bindings as water.wgsl:55-74): prepare {0 P, 1 S0 unfilterable, 2 S1 rgba32float w, 3 sandHeight filterable, 4 solids unfilterable, 5 loadOut r32float w, 6 sampler Filtering, 7 I, 8 loadIn unfilterable, 10 seepage filterable, 11 Q, 12 ledger rw}; momentum {0, 1, 2, 8}; continuity {0, 1, 2, 9 U}.
5. Textures: state/load PP, sandHeight r32float n x n (S4 brings the sand's own size), seepage r32float 1x1 zero, solids rgba16float n x n (CPU raster, needs an f32->f16 fn: no `half` dep in the workspace). `cells` rounded up to a multiple of 8 (8x8 groups; surf's blocks assume it).
6. Solids rule for static level objects (Swash: `rests = rigid.settled`, Physics.ts:365; fixed bodies rest): an object rests when its bottom is within 0.03 m of the bed under its footprint centre (writes (y, y, -1000, -1000)); one held above the ground (the pier deck) is free (y, -1000, -y, y), so water flows under it and presses only where it reaches the deck. Rasterise `Object::mesh()` triangles top-down at cell centres, colour max / alpha min, clear (-1000, -1000, -1000, 1000) (SolidMap.ts:15-30,52,63).
7. Ownership: the main world plans each frame in sf_shore (Bevy-free: swellGain ramp, `TimeStep::plan`, `DriftClock`, per-substep WaterParams + `LongWaves::pack` at `time + dt*(s+1)`), extracted to the render world. The render world owns `reset` (forces reset=1, driftReset=3 on the first frame its textures run), so frames before the pipelines exist lose nothing.
8. `ShoreSetup::from_level` in sf_shore (new dep on sf_level, both Bevy-free): frame, `ShorePlacement::measure`, bed grid, solids raster. Bed sampling is n^2 `ground()` calls (2.4 M at 1536): run it with rayon (workspace dep) or on AsyncComputeTaskPool, never on the frame; measure it.

Order for the builder: sf_shore additions (solids.rs, params.rs, plan.rs, level.rs) with CPU tests -> sf_shore_bevy (Cargo, hakari final-excludes NOT for it: it is a Bevy crate) shaders + shader_tests -> gpu.rs + gpu_tests (still sea, swell run-up, NaN, ledger deepest) -> render.rs + app test (pipelines compile in Bevy's cache, readback arrives) -> beach-lab.ron shore line + CATALOG + presets + game wiring + reach test.
