# Water shore window: foam look, state machine, copy-shift

## What it does

Swash foam look (F1), the shore window state machine (D1) and its GPU copy-shift (D2/D3). Overview: [Terrain and water](terrain-and-water.md); bed and sand: [Water shore](water-shore.md).

## How it works

**Swash foam look** (F1, `shore-sim.md`, `sf_water_bevy/src/foam_swash.rs`): `water.foam.style = swash` draws
Swash's foam (`water_foam_swash.wesl`, `foam.wgsl` verbatim maths: millimetre bubbles, lace, froth, domes, glints,
iridescence, self-shadowing) over the finished water inside the shore window. Four look-up maps (`lace` 2048²
rgba16float, `raft` 2048² rgba8unorm, `dome` 1024² rgba16float, `response` 64x16 rgba16float) are baked once on the
GPU at start-up (`water_foam_bake.wesl`, all 15 entry points in one compute pass in `RenderGraphSystems::Begin`,
logged ms). Inside the window the look reads the solver's full-resolution `foam`, `drift`, `slope` and `rollers`
textures, copied each frame into Bevy images by `sf_shore_bevy` `solve` (the `drift` texture is read with
`textureLoad` bilinear, not filtered), with the window frame, fade and drift phase mix published in `WaterParams`
(`shore_frame`, `shore_axes`, `foam_look7`). Lit by our key light, cascade shadow, ambient and environment irradiance,
composited premultiplied over the shaded water; outside the window (or with no shore) the
style `swash` draws the foam as `cut` does (`foam_past_window`, `water_foam.wesl`), crossing over by the window's own weight (BG-325). `level-coast` kit row `foam-style` (cut / rayengine / swash).

**Shore window state machine** (D1, `shore-sim.md`, `sf_shore/src/window.rs`; CPU only, not wired to the render world
until D2-D3): `CoastProbe` asks the sea's rest level, its `toward` and the ground height; `TerrainCoast` is the generic
impl over `sf_level::Land` and `LevelSea`. `ShoreWindow` stays `Off` until dry land and water deeper than
`shore.window.min_depth` are both within `engage_m` of the eye, then engages (`WarmingUp`, weight 0, `warmup_per_frame`
sim seconds per frame), fades in over `fade_s` to `Live`, and releases past `engage_m + release_m` (hysteresis), fading
out and freeing its frame. A level's `shore` pin makes a window live at once that never moves or releases. `WindowFrame`
anchors a fixed rotation (local +Z = the swell's `toward`) and a `grid_origin` cell offset; `shift_quantum` is the lcm of
Swash's front block, raft block and the water-to-sand cell ratio (24 cells at 1536 water / 2048 sand); `plan_move(eye)`
returns the offset rounded to whole quanta once past `recentre_m`. Tunables `shore.window.{size,engage_m,release_m,
min_depth,recentre_m,fade_s,warmup_per_frame}`.

**The window's CPU work** (BG-334, `sf_shore_bevy/src/window_work.rs`): the host's setup when the window engages, and per move the
strips, the shifted bed, the rim and the sound's shore map, run as one task on the async compute pool. `drive_shore` starts it and
takes it when done; until then an engaging window is not seen and holds its warm-up, a moving one keeps its old grid. Work for a
released window or another host is dropped. `shore.window.background` off does it inside the frame, for the A/B.

**Window copy-shift on the GPU** (D2, `shore-sim.md`, `sf_shore_bevy/src/window.rs`; not wired into the render world
until D3): a move of `m` water cells shifts the grid's centre `m * dx` in the anchored local frame (`SwellParams.origin`,
metres; `shore_common.wesl` `grid_cell_position` adds it, so swell phases and `sea_at` stay anchored and a move never
shifts the waves). Carried ping-pong textures (`state`, `load`, `foam`, `drift`, `damp`, `zones`, `rollers`, sand
`height`/`state`/`ground`) are copied into their partner at the offset and their read side flips; single carried maps
(`fronts`, `raft`, the solver bed, `solids`, sand `origin`/`seepage`/`hidden`, `under`/`fixed`, `BedTextures` scene
heights) rotate through scratch twins. The entering strips are then filled: water reset (`reset_rect`/`reset_drift_rect`,
mirroring `prepare`'s reset bed/solids/press with `sea_at`'s level), block maps zero (`clear`), sand cell init from the
scene map (`init_rect`), origin/seepage bake and ground fill (`bake_rect`/`fill_rect`); a `middle` hook runs between
copies and strips for `fill_bed` on the strips. Derived maps (`surface`, `surfaceBase`, `freeWater`, `slope`, `flow`, the
sand scene map) are written whole next frame. Tests: still sea stays still across 10 moves, a dam-break bore crossing 6
moves keeps its volume (minus the leaving strip) within 0.5 % and its front within one cell, a strip equals a fresh
reset of that rect; ignored measurement 0.84 ms per move at 1536 cells (water only).

