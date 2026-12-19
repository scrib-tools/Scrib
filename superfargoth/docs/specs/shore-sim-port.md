# Shore simulation: port record (Swash solver as built)

What the ported solver is and where it differs from Swash, for the builder who touches its kernels. The design (the window,
the one water surface, the sand in the terrain, the slices) is `shore-sim.md`. Split from it 2026-12-19; text of the
retired parts (Swash's patch mesh, S3a; the S1b design notes) is in `archive/shore-sim-2026-12-19.md`.
Swash `339d120` (MIT, clone `D:/Gamedev/swash`), maps `superfargoth/docs/research/swash-port-{sim,look,sand}-2026-12-18.md`.

## Architecture

### Frame (`app/App.ts:637-682`, `sim/World.ts:34-41`)

One encoder per frame, in the render world, before our opaque pass:

1. `swellGain = min(1, swellGain + dt / ramp)`, ramp 6 s (`World.ts:21,35`).
2. Solids (static bodies once per change; moving bodies with S7).
3. `Water.step` (`Water.ts:341-452`): clear ledger words 4..7; pass `water`: `prepare` x1, then per substep `momentum` and
   `continuity` (a ping-pong swap after each); ledger copy; pass `surf`: `damp` (finds the free surface into `freeWater`),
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
rgba32float PP; `damp` r32float PP; `surface` rg32float, 6 mips; `freeWater`, `surfaceBase` rg32float; `fronts`
rgba16float, `zones` and `rollers` rgba16float PP at `blocks = ceil(n / frontBlock)`, `frontBlock = n >= 1536 ? 8 : 4`;
`slope`, `flow` rgba16float; `raft` rgba16float at `ceil(n / raftBlock)`, `raftBlock = max(2, round(0.375 / dx))`; `ledger`
32 B storage; `solids` rgba16float (top, resting top, -moving bottom, bottom; clear (-1000, -1000, -1000, 1000)); `sandHeight`
r32float and `seepage` r32float (the sand's live height read side and its 1024² seepage when `shore.sand` is on, S4a; the
static bed uploaded from the level and a 1x1 zero seepage when it is off). Raw wgpu textures in the render world (per-mip
storage views), not `Image`s.

### Local frame and placement (ours; S1 as built, the window of `shore-sim.md` replaces the level placement in D1-D2)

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
  colour max, alpha min; resting bodies write (y, y, -1000, y), keeping the underside in alpha). Swash draws static bodies once per change (`solids.fixed`,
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


## Where we differ from Swash

- World placement, orientation and depths from the level (above); `DOMAIN_SIZE`, `SHELF_DEPTH`, `FAR_DEPTH` are uniforms.
- `WaterParams`/`SwellParams` per substep at dynamic offsets, not 20 buffers; same layout (`gpu/struct.ts:10-18` is the WGSL
  uniform layout).
- `override` constants are shader defs (decision 8). Numeric defs go as `ShaderDefVal::UInt`; Bevy's WESL front end
  turns them into `const` in its virtual `constants` module, so `shore_surf.wesl` imports `constants::{FRONT_BLOCK, RAFT_BLOCK}`
  and gets one pipeline set per `(front_block, raft_block)` pair (verified in the app test). Bind groups are rebuilt per frame
  by ping-pong parity, not cached by key; the surf pass builds one bind group per kernel from the bindings its call graph
  uses (`surf.wgsl:13-44`), and binds the state texture `S` filterable in the kernels that sample it linearly (`spread`,
  `foam`, `faces`) where the solver only loads it (rgba32float needs `FLOAT32_FILTERABLE`).
- Readbacks: Bevy's `gpu_readback::Readback::buffer` on the 32 B ledger `ShaderBuffer` (replaces Swash's ring of 4
  `map_async` buffers, `gpu/readback.ts`), the same 1-3 frame latency.
- Sources and impulses (Swash's bucket, orb, hands) are bound with count 0 until a slice adds a user; the kernel code stays
  verbatim.
- The render world's forced reset on its first frame (§S1b decision 7) re-uploads the patched `WaterParams` before encoding:
  the main-world upload in `PrepareBindGroups` carries the unpatched plan.
- Warm-up (`shore.warmup`, Swash `WARM_UP` 24 s, `App.ts:71`): the main world pre-plans the warm-up frames at 1/60 s when a
  runtime starts; the render world submits each as its own encoder (`World.advance` runs the solver alone) before the first
  drawn frame, then uploads the drawn frame's plan (the warm-up frames reuse the dynamic uniform slots).
- `shore.enabled` (default on, `Source::Guess`): the scene panel's A/B switch; off removes the `ShoreSquare` (the old sea
  only), on puts it back without rebuilding the setup.
- Spray (S5) lives in `sf_shore_bevy` (`spray.rs`), not `sf_water_fx_bevy`: Swash's spray (`render/spray/*`) is its own
  WGSL simulation, indirect draw and landing map sharing the solver's raw textures; `sf_water_fx_bevy` is the waterfall
  spray on `bevy_hanabi`'s particle engine with a different model. It runs in the render world: the five sim compute
  passes and the veil bake in `RenderGraph` after `solve`, the landing marks in a render pass to its own texture, the
  drops, sheets, shade map and shadow in `Core3d` after `main_transparent_pass_3d` and before `EarlyPostProcess` (TAA,
  DLSS). `move`'s bind group omits `args` (wgpu forbids an indirect buffer also bound as storage in one dispatch; Swash
  derives a layout per kernel). Run right, time and wind are ours: `shore.wind`/`shore.wind.angle`, light read from the
  DirectionalLight and GlobalAmbientLight scaled to 10 klx (optional `ShoreSprayLight` override), depth for both
  `depthScene` and `depthWater` from the view's depth attachment (no opaque snapshot until S3), no motion-vector target
  or shadow cascades yet, `ShoreSpray::burst` queues CPU bursts, counts read back through Bevy `Readback` (1-3 frames,
  not Swash's 5).
- Sand (S4a): the solvers (`sim/sand/common.wgsl`, `ground.wgsl`, `grid.wgsl`, `shapes.wgsl`) are verbatim WESL in
  `sf_shore_bevy` (`shore_sand_common.wesl`, `shore_sand_ground.wesl`, `shore_sand_grid.wesl`), driven by `sf_shore_bevy::sand`
  (`SandGpu`: bake, fill, soak, seep, init, scan, list, evolve; reset `SandNext.ts:146-169` before the first step, the
  step after the water and surf passes as `World.ts:37-41`, and within warm-up frames as `World.advance`). The CPU half is
  `sf_shore::sand` (`SandParams` 88 B, `sand_cells_for` from Swash's quality table: 1024 at water 768 and below, else
  2048; `transit_side`; `signed_shore_distance`; `ShorePlanner` emits one `SandParams` per frame with `wake_all`/`settle`
  on the first). In place of Swash's analytic scene functions `scene_height`/`scene_shore` sample `sceneTex`
  (`rg32float` at the sand grid: the level's undisturbed bed and the signed distance to the waterline, positive inland,
  two-pass chamfer built once at load from the level's land). The fixed-body maps `under` (rg16float: lowest surface of
  the level's static objects relative to the bed, 1000 where none) and `fixed` (r16float: negated top) are rasterised on
  the CPU from the level's objects (`BodyMaps`' fragment rule); every static object counts as fixed, moving bodies wait
  for S7. The tools (`O`, feel) are bound zero with count 0 and the `touch` pipeline is not created until S10; the mover
  lists are empty (`moverCount` 0) and the detail field is stubbed (`hidden` written, never read; `mapHalf` 0). The water
  reads the sand's live height and seepage; surf and spray read the live height and state too. `shore.sand` (panel
  switch, default on) off leaves the water on the static bed with no seepage and skips the sand step; on runs a fresh
  reset. `SandParams.seaLevel` is 0 (all heights are relative to the level's sea).
- Patches (S3a): **retired 2026-12-19** (owner: one water mesh). `Patches.ts` was ported to `sf_shore::patches` and
  drawn through our material on a `SHORE` vertex path; slice R1 removes it. Swash's vertex maths it carried (`water_level_at`,
  `sample_smooth`, `ocean_attenuation`, `sandsim_splineQuick`, `bed_shape`) move to the water level map and the clipmap
  vertex (`shore-sim.md` A3, A4). The old text is in the archive.
- Surface readback (S3c): `sf_shore::surface` (`ShoreSurface`, `sf_water::SimSurface` impl) samples the read-back
  coarse `surface` mip bilinearly in world XZ inside the square; `ShoreLevel` (`sf_shore_bevy`) holds the latest decode,
  refreshed every frame from a `ShaderBuffer` + `Readback` (1-3 frames latency, as the ledger); `sf_water`'s
  `SimSurface` hook is generic (no shore names). Outside the square, and for the sea when the square is off, nothing
  changes. The level's `sea_level` is added to the local heights (`ShoreSetup.sea_level`). Inside the square velocity is
  zero until a flow readback (the world-seams join work, J5, needs it at the river rim); the lens/medium `LATENCY`/
  `SURGE` margin and `foam`/`share` of Swash's `under_State` belong to the underwater hook (U1'), not the query.
- Local swell (S3b): `sea_at` is generic in `sf_water_bevy` (`water_local_swell.wesl`: `LocalSwell` carries components,
  square frame and depths; `ocean_attenuation` moved here beside it) and in `sf_water::local_swell` (the CPU twin, shared
  with `sf_shore::sea::sea_at`). Inside the `150 m` ramp (`sea_depth_far`'s ramp) the local swell weight is
  `1 - smoothstep(0, 150, square_distance)`; our FFT swell and shore trains keep `1 - w` (faded), the chop stays ours
  with `ocean_attenuation` at the shore field's depth (`bed_slope × shore_distance`, the trains' `h`, since the clipmap has
  no bed texture) mixed in by `w`. On the `SHORE` path `sea_at(xz, spacing).height` is verbatim (`water.wgsl:134`). The
  clipmap vertex footprint is `d / 48` (its spacing estimate); the fragment uses the pixel footprint; `lost` is not yet
  added to roughness. Motion vectors shift the phases back a frame (`phase + omega * dt`, `LongWaves.pack`'s
  `phase0 - omega * t`); the amplitudes are last frame's still, exact to the 6 s ramp. `WaterLocalSwell` is published by
  `drive_shore` (world frame, last substep's `SwellParams`, capped frame dt) and removed with the square; no new tunable
  (the ramp is Swash's constant, the switch is `shore.enabled`).
- Surf audio (S9): the synth (`audio/dsp/*`, `audio/protocol.ts`) is a verbatim port in `sf_audio::surf` (Bevy-free, f64
  blocks of 128 stereo samples at 48 kHz, no samples); `sf_audio_bevy::surf` plays it as one live `Decodable` stream on the
  Ambience bus (`SurfAudioPlugin`, `SurfAudio` resource with the frame, mix, event queue and `enabled`, sink gain from
  `AudioMixer`'s Ambience bus), pulled block by block on the audio thread as Swash's worklet is. `SurfSense` is a compute
  pass in `sf_shore_bevy` (`shore_sense.wesl`) after the surf passes in `solve`, its 128 B sum a `ShaderBuffer` read back
  through Bevy `Readback` into `ShoreSectors`. The bridge (`sf_shore_bevy::audio`) packs `AudioFrame` in the shore's local
  frame (the frame the sectors are in): pose, forward, submersion from eye height under the sea (`smooth((0 - y)/0.25)`),
  `sea_state` = `shore.swell.height`, `wind` = `shore.wind`, the eight sectors and the waterline distance from a
  256 x 256 `ShoreMap` built once per square from the level's bed (two-pass chamfer distance to the bed's `h = 0`; Swash
  reads a baked sand origin map, which our sand solver does not make yet). `shore.audio` (panel switch) off, no square or
  no camera leaves `SurfAudio::enabled` false and the synth fades out in 1.5 s. Daylight 1, fauna 0 and no fire until a
  place supplies them; `SurfAudio::trigger` queues Swash's 20 one-shot kinds but no game system calls it yet (physics,
  stones, hands later). The stream declares 48 kHz; rodio resamples if the device runs at another rate.

## Map corrections (code wins)

- `sea_at` (`ocean/seaSample.ts:82-168`) is the one swell function; `docs/notes/ocean-scales.md` still names `swell_at` and
  `swell_shelter` from before a refactor.
- The rim samples velocity at the cell centre for u and v (`water.wgsl:318-321`), not at a half-cell offset as
  `docs/notes/ocean-scales.md:140` plans.
- `surf.wgsl`'s `foam` kernel reads `base` (binding 16) besides the drift helpers; the ported `foam.wgsl` drift subset is
  `foam_turn` (+ `FoamTurn`, `foam_TURN_SPEED`, `foam_TURN_PERIOD`, `foam_strain`/`FoamStrain` used by `foam_drift_relax`),
  `foam_drift_restart`/`foam_drift_reset`, `foam_drift_reach` and `foam_drift_relax` (`shore_foam_drift.wesl`).
- The surf pass's storage formats are `rg32float` (`surface`, `surfaceBase`, mips), `rgba32float` (`drift`) and `rgba16float`
  (`foam`, `flow`, `slope`, `fronts`, `zones`, `rollers`, `raft`); `surface` is one 6-mip texture with per-mip single-level
  views.
- `docs/notes/audio.md` says a frame is 44 floats; `audio/protocol.ts:10-26` gives `FRAME_SIZE` = `FRAME.sectors` (20) + 8 x 4
  = 52 floats (the port uses 52; events are 8 floats).
- `surfsense.wgsl:33` writes `smoothstep(0.12, 0.015, s.x)` with `edge0 > edge1`, undefined in WGSL; per decision 1 the port
  uses `1.0 - smoothstep(0.015, 0.12, s.x)`.
- `SurfSense.encode` derives `stride = max(1, round(n / 512))` each dispatch and dispatches `ceil(n / stride)` cells in 8x8
  workgroups (`SurfSense.ts:34-36`); `collect` keeps a sector's previous distance while its breaking sum is `<= 1e-3`
  (`SurfSense.ts:53-56`).
- Sand shaders: Swash's kernel head includes `WORLD_WGSL` and the whole scene terrain (`beach.ts:10-25`, with
  `scene_far`, `scene_farSplit`, `SCENE_COVER`, `SCENE_TOP`, the far map, `scene_cover`, `scene_surf`), but the sand
  kernels only call `scene_height` and `scene_shore` (`SandNext.ts:111-113`). Our scene map replaces only those two;
  `sandsim_fixedTop` stays in common verbatim (the detail field's `detail.wgsl` is its only caller).
- Grid module wiring: `shapes.wgsl` has no bindings of its own and uses `O` and `sandsim_bond`, so it is compiled inside
  `shore_sand_grid.wesl` with grid's bindings, as Swash concatenates `shapesCode + gridCode`; binding 21 is unused in
  Swash's `grid.wgsl` and stays absent. `evolve` writes `hiddenOut` even with no detail field.
- Upstream sync `339d120` (2026-12-19): Swash's `BED_CONTACT` (`Water.ts:25-28`, `touches_bed`) is concatenated into the
  head of both the solver and the surf module there; here it is one function in `shore_common.wesl`, imported by
  `shore_water.wesl` and `shore_surf.wesl`. `surf.wgsl`'s new bindings 32 (solids), 33 (freeOut) and 34 (previous) are
  declared in `shore_surf.wesl` with the same numbers; `compose` no longer binds `load` (10) and reads `previous` =
  `surface` mip 0 instead of Swash's copied `surfaceOld` texture (`damp` writes `freeWater`, binding 14).
- M4 draw (2026-12-19): `surface_at` (water_common.wesl) is the one shared surface; the
  time/swell variant is velocity's own `WaterParams` copy (`earlier_p`), so the named function
  keeps the single-time signature the vertex and waterline call. The map's `K x chop` is the FFT
  displacement at unit shore scales times `S x ocean_attenuation(mapped depth, 0, 1)` (one
  attenuation for all cascades, as Swash's `ocean_displace`; the per-cascade current/`B_c` term
  is J4-J5's). The map is blended across the two levels around the vertex spacing (smoothstep in
  `log2(spacing / finest)`), read with `textureLoad` (channel A is `Rgba32Float`, not filterable
  everywhere) and wrapped toroidally. `WaterLocalSwell`'s square frame stays for `sea_at` beyond
  the window rim (the map's weight owns the inside); the map's textures are Bevy images
  (`WaterImages::level_map_a/b`) the material binds, recreated when `LevelMapSettings` changes the
  layout. Motion vectors draw the map's current frame for both now and prev (no last frame's map
  is kept); the fragment reads flow, foam and `S` from channel B (S scales the analytic sea's
  look; F1 brings the window's full-resolution look inputs).
- The water lab's new checks (`lab/water/tests.ts`: `stoneFilm`, `stoneLift`, `stoneWake`, `stoneOverhang`) run in
  `gpu_tests.rs` on our 128-cell grid with `rim` 0, `manning` 0, no swell and `dt` 1/60: the overhang geometry is scaled
  twice as wide in cells (`|x|, |z| < 1.0 m`, checked ring to 2.8 m), so the pocket gets 72 frames (36 in the lab) and the
  volume bound is 5e-4 m3 (the lab's 1e-4 on 4x the cell area; a thin film on stone dries by `STONE_DRYING`).
- The sand lab's `gap` check (`lab/sandsim/checks.ts`) runs in `sand_tests.rs` on the 1024 sand grid: the bodies are written
  into the sand's `under` map and the water's solids map by the test, the detail map's window is set to what
  `DetailField.ts:89-92` gives at 2048 detail texels (`mapHalf` 2.7 m around the near site), and it runs at 1/30 s for
  1.5 s. The same commit's `pit` check needs the spade (`touch` pipeline and `Tools.ts` strokes, S10): `touch`,
  `sandsim_digLevel`, `sandsim_bowl`, `sandsim_bare` are ported verbatim and compile, but no test drives them until S10.
- D2 copy-shift (2026-12-19): the grid's centre in the anchored local frame rides in `SwellParams.origin` (metres, the
  8 B padding between `heading` and `world`, offset 392..400; `SwellParams.origin` in Rust, `PlanInput.grid_origin`),
  so the swell uniform's size stays 416 B; `prepare` now statically reads it through `grid_origin()` (`shore_sea.wesl`)
  and its layout/bind group carry binding 9 as a dynamic uniform (offset `[0, 0]`). `shore_common.wesl` holds the one
  adapted kernel helper (`grid_cell_position(i, dx, n, origin)` = Swash's `cell_position` + origin); `continuity` keeps
  the grid-relative position for the rim's edge distance and passes the anchored one to `sea_at`, and `sea_at`'s
  `square_distance` and seaward `out` subtract `grid_origin()`. Water/sand patterns in `shore_surf.wesl` and the sand
  shaders still use the grid frame (no origin binding there yet). The entering strips are reset by our kernels
  (`shore_window_water/clear/sand/bake/ground.wesl`, WESL ports of `prepare`'s reset branch and Swash's sand
  `init`/`bake`/`fill` on a rect); besides the textures the spec's carried list names, the static maps bed, `solids`,
  `under`, `fixed`, `origin`, `ground` and `BedTextures::scene_height` are carried too (a carried cell's world features
  do not move with the grid), and the sand scene map is rewritten whole by the jump-flood finalize. `encode_shift`'s
  `middle` hook is where the render world runs `fill_bed` on the strips before the reset reads the bed and the sand
  init reads the scene map.
  `sand.wgsl`'s ripple-phasor NaN fix is the sand material (S4b) and `law.ts`'s `bare` CPU twin is not ported (no CPU law
  in `sf_shore::sand`); `scatter.wgsl` root depth belongs to flora (S8).
- S3a (2026-12-19, patch part retired by R1): `water.wgsl:146`'s input is Swash's wind-wave FFT; ours is our cascades
  through the same `ocean_attenuation` (water-look doc 2.4), with `chop_k` from our cascade bands. That rule stays (A4).
- S3c (2026-12-19): Swash's `measure` (`Medium.ts:57-64`, `medium.wgsl:76-101`) is a 48 B eye state (level, depth,
  `water`, `tilt`, `rise`, `foam`, `share`) read back through `Readback` for the lens; ours is adapted to a grid so the
  CPU `WaterQuery` can answer at any XZ: mip `readback_mip(cells, texels)` of the reduced `surface` (6 mips, `Water.ts:172-199`),
  rows padded to 256 bytes, level and depth from the mip, tilt as `measure`'s 0.02 m forward difference, non-finite
  words read as 0 (`Water.ts:322-323`). Depth is `front_coarse`'s plain mean (sunken stones' decoded depth, dry cells 0);
  a bilinear sample below zero clamps to 0 and the query treats depth ≤ 0 inside the square as dry. Velocity is zero
  in S3c (not in `surface`; B1 adds it); `rise`/`foam`/`share` are not read.
- B1 (2026-12-19): Swash's `flow` texture is one full-resolution `rgba16float` map (no mips); ours gets six mips
  (`flow_levels`, mip 0 = the full-resolution flow; 1..5 reduced 2x2 by `shore_surf_flow_reduce.wesl` `reduce_flow`,
  which is ours, at the end of the surf pass after `foam` wrote mip 0). The readback buffer is the `surface` map (`rgba
  32float`-equivalent `rg32float`, padded rows), the `flow` map (`rgba16float`, same row stride) at offset
  `readback_bytes(side)`, then a 32 B trailer of eight little-endian f32 (`at.x, at.z, size, ex.x, ex.z, ez.x, ez.z`,
  reserved) written by `queue.write_buffer` in the same solve as the two texture copies (`copy_level_readback`);
  `ShoreSurface::from_readback` takes no frame argument and decodes the trailer instead (the readback carries its own
  frame, exact across a move; a frame with non-finite words, size ≤ 0 or a degenerate axis is refused). Flow xy is in
  the grid's local axes (`ex`, `ez`); `ShoreSurface::at` turns it to world XZ and fills `sf_water::SimSample.velocity`,
  which the query returns inside the square. Readback traffic doubles (flow map beside surface map, same mip/side).
- M3 (2026-12-19): `water-seams.md`'s M3 wording ("the `surface` mip whose cell matches the level's texel, Swash's
  `sample_smooth` footprint rule, `common.wgsl:5-29`") is loose; the code follows Swash's `water_level_at`
  (`water.wgsl:88-94`): `lod = log2(spacing * surface_base_side / domain)` with `spacing` = the map level's texel size,
  the fine B-spline `sample_smooth` of mip 0 up to lod 0.5 and `mix(fine, textureSampleLevel(surf, smp, uv, lod),
  smoothstep(0.5, 1, lod))` beyond (nearest mip, clamped to the last of the six). The map writes only texels where
  `domain_mask(local) * fade > 0` (others keep the sea default, weight 0); A = (level + sea offset, level - depth,
  weight, -1) where the offset is the shore sea level minus the main sea level in render space (the sim's surface is
  relative to the shore's sea level, the map's to the water's), B = (flow xy, foam x, 1): flow is the `flow` texture's
  depth-averaged velocity (`surf.wgsl:204`), foam its texture's x (`underwater/medium.wgsl:99`), sea share 1 until
  J2's rim kinds give the network's S.
- S3b (2026-12-19): Swash reads `sea_at` from `Frame` slots and draws it out to the horizon on its own patches. Ours
  carries the components in `WaterParams::local_swell` (`LocalSwell`), draws `sea_at` on our clipmap inside the 150 m
  ramp only and fades our own FFT swell and shore trains out as its complement there (`1 - w`), beyond the ramp the old
  sea returns; the `SHORE` vertex reads `sea_at(xz, spacing).height` verbatim for `far` outside the square (`k < 1`).
  Chop at the rim uses `ocean_attenuation` at the shore field's `bed_slope × shore_distance` (the clipmap has no
  `bed_farAt` texture). The previous frame's swell for motion vectors shifts the phases by `omega * dt` (the 6 s
  amplitude ramp is not reversed). `lost` is not added to roughness. `sf_water::local_swell` is the one CPU port;
  `sf_shore::sea::sea_at` delegates to it (its `swell_shape`/`sea_wavenumber` stay for the GPU-shape tests).

- C4 (2026-12-19): `src/shaders/sand.wgsl` (339d120) uses `smoothstep(edge0, edge1, x)` with `edge0 > edge1` (undefined in
  WGSL, e.g. `bed_farState` `smoothstep(0.42, 0.20, edge)`, `smoothstep(0.02, -0.02, ...)`, the near-detail fades
  `smoothstep(0.00022, 0.00008, pixel)`); the port rewrites each as `1 - smoothstep(lo, hi, x)`, the rule already set
  for `surfsense.wgsl:33`, and writes Swash's `saturate` as `clamp` (none in this file). `materials/sand.wgsl`'s
  `sand_fragment` needs Swash's render state (sim `heights`/`detail`/`states` grids, water `surf`/`foam`/`caustics`,
  spray landing, far map and scene cover, SkyOcclusion `occlusion`); in the terrain material (`terrain_sand_fit.wesl`)
  only the parts on the six baked maps and the sand state remain: `sand_surface`, `sand_filmAt`, `sand_soakMargin`,
  `sand_shade`, `sand_shadeFilm`, with the state from `GroundWindow` (`wet` RGBA16F: moisture, film, ripple strength,
  packing) blended with `bed_farState` (and `noise.wgsl`'s `gnoise`) by the window weight; wind and waves both run
  along the window's local +Z (inland, the swell's `toward`), +X without a window. `SandMaps.ts` bakes the six maps at
  start-up in pieces; `sand_maps.rs` runs the same 12 entry points of `bake.wgsl` once in one compute pass in
  `RenderGraphSystems::Begin` with the same sizes (2048/1024/512), constants and 1300-step ripple relaxation.
  `TerrainLayer.surface` reaches the terrain material as `LayerShading::surface` (`SurfaceLook::Sand` for `sand`),
  filled by the game's layer-shading system from `surface_for` (live records; no bake format change).

- J4 (2026-12-19): our design, not a Swash port; two differences from Swash's own look to note: a network (and a guide
  body) rasters into the water level map with one map texel of 8-neighbour dilation past its shore (Swash draws the
  solved mesh itself, so a sub-cell brook needs no widening), and the flattened network evaluates in f32 (Swash samples
  `Network::sample` in f64 on the CPU; the GPU test allows 5 mm and the fields agree to 1e-4 on the channel). A guide
  ribbon's solved `FlowField` override (`WorldspaceWater::set_flow`) is not flattened: the map reads point speed x
  direction, as `contains` does without one.

- J6 (2026-12-19): the solver's rim relaxation leaves the rim cell a little off the held target (in the join test the
  surface at the window's inland rim was 2.2 cm under the network's level, flowing), so the CPU query no longer switches
  hard at the square's cut: `SimSurface::weight` is Swash's `domain_mask` (`common.wgsl:7-10`: `smoothstep(0.1, 3.0,
  e)`) times `ShoreSurface::fade` (`ShoreFrameOut::weight`), and `WorldspaceWater::sample` mixes the readback with the
  water outside it (rest body, body or sea) by that weight over the square's last 3 m — the same weight and band the
  map's shore input writes and the clipmap's `surface_at` mixes with, so the swimmer floats on the drawn surface. The
  map's *draw* still uses the analytic ocean as the fade's target, not the rest body underneath, so there the map and
  the query differ by up to the rest-vs-sea level gap over those 3 m (`docs/bugs.md` BG-328). `shore_level_map.wesl`
  wrote the solver's local-axis flow straight into map channel B (world XZ) — a 90-degree error on any turned window
  (coast-lab's seaward -x frame): J6 turns it with the window's `axes`, as `ShoreSurface::at` turns the query's. The
  query's order is `DrySpaces` (3D point; V1 supplies the closed-mesh storage) then the window's readback, then the
  rest bodies (networks), then the bodies by priority, then the sea.

- F1 (2026-12-19): `foam.wgsl` is ported verbatim as `water_foam_swash.wesl` (WGSL type aliases kept: `vec2f` ...
  `mat2x2f`; the two untyped `const`s given types; no reversed `smoothstep` in the file). `foamBake.wgsl` becomes
  `water_foam_bake.wesl`: WESL type names, the `FoamBake` struct that Swash generates from TypeScript declared in the
  shader (16 fields, 64 B), one group-0 layout for all entry points (bindings 0-11: `FoamBake`, discs in/out, raw
  texture, raw storage, bins, cdf out/in, `dst16`, `dst8`, curve out/in), and the one `mip` entry split into `mip8`
  (rgba8unorm) and `mip16` (rgba16float) because a module writes one storage format per entry point. The look reads
  the simulation through `foam_input_load`: our `drift` texture is the solver's `rgba32float` ping-pong, which is not
  filterable on every device, so `foam_spline_load`/`foam_linear_load` do the same four bilinear taps with
  `textureLoad` (clamp-to-edge) instead of the filtering sampler; the foam texture (`rgba16float`) still uses
  `foam_spline`. The simulation textures are copied into Bevy images each frame (`sf_shore_bevy` `solve`, full grid;
  the foam and drift read sides, `slope`, and the `rollers` block map) because the water material binds Bevy images,
  and the window frame, fade and `FramePlan::drift.mix` reach the material in `WaterParams` (`shore_frame`,
  `shore_axes`, `foam_look7`). Not in the look: Swash's `waves.whitecap` added to the density inside the window, the
  water's own self-shadow (`water_shade`) on the foam's sun and the occlusion map (`openSky` = 1); the depth is the
  map's level minus ground (not the solver's `surface.y`); the foam's `xz` is the render-space world XZ projected on
  the solver's local axes (anchored across grid moves, shifts on a floating-origin move like the other anchored
  patterns). `foam_look5.y` is now a style code (0 cut, 1 RayEngine, 2 Swash) so the falls' RayEngine branch checks
  `> 0.5 && < 1.5`.

## Tunables (`sf_shore`, prefix `shore.`)

| Key | Unit | Default | Range | Source |
|---|---|---|---|---|
| `shore.enabled` | - | true | - | ours (panel A/B toggle) |
| `shore.audio` | - | true | - | ours (panel switch: the surf sound on/off, fades in 1.5 s) |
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
| `shore.wind` | m/s | 3.2 | 0..14 | `settings.ts:42` (spray's wind at 10 m) |
| `shore.wind.angle` | deg | 60 | 0..360 | `settings.ts:43` (in the shore's local frame) |
| `shore.sand` | - | true | - | ours (panel switch: the sand solver on/off) |
| ~~`shore.patches`~~ | - | - | - | retired with the patches (R1) |
| `shore.readback_texels` | texels | 128 | 32..256 | ours (S3c: side of the surface mip read back for the CPU water query) |
| `shore.sand.transport` | - | 1 | 0..3 | `SandNext.ts:48` |
| `shore.sand.levelling` | - | 0.3 | 0..2 | `SandNext.ts:52` |
| `shore.sand.scour` | - | 1 | 0..3 | `SandNext.ts:50` |
| `shore.sand.recovery` | s | 900 | 60..7200 | `SandNext.ts:54` |
| `shore.sand.film_time` | s | 6 | 0.5..30 | `SandNext.ts:46` |

Kernel constants (Courant numbers, `DRY`, friction terms, foam rates, `LIMIT`, `SIDE_BLEND`, harmonics) are the scheme's
maths: `const` with their Swash line; changing them changes the method, not a trade-off.

## Look targets (Swash `docs/notes/look-targets.md` section 4)

Swell period 7.7 +- 0.3 s; run-up v = sqrt(2 a s); pause 0.4-0.7 s; backwash edge 0.4 m below the crest after 1 s; swash zone
3-3.5 m wide; front height 6-9 cm on entry; mirror film 2.4-4.7 s. The owner judges them; agents print numbers only.
