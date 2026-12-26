# River flow, rocks in the current, carried foam, wakes (from Sierra Water)

Status: specced 2026-12-16; RF-V, FL-2 + RF-3 and RF-1 built, RF-6 (one simulated water per network): owner go, next. Owner 2026-12-16: "we should take everything relevant". Parent specs:
[water-bodies.md](water-bodies.md) (FL slices), [water.md](water.md) (ripples R2-R4). The waterline part of the same
source is [water-underwater.md](water-underwater.md) "U4e".

**Source:** Sierra Water, repo `https://git.patch.gg/rehan/sierra-water.git` at `f154e61`, code MIT
(© 2026 Rehan and Sierra Water contributors). Its art, textures and sounds are CC BY 4.0: not taken. Three.js / WebGL 2,
one hand-built 460 m valley. Read, not run; none of its costs are measured. A slice that ports code cites file + commit
in its module docs and adds the `superfargoth/THIRD_PARTY_NOTICES.md` entry.

**Precondition:** RF-0 below. On today's guide rivers there is no channel, so a solver fed by depth has nothing to work with.

## RF-0: the carved bed (first slice; prototyped 2026-12-16, nothing built)

**Measured** (x10hs-b2w and x10s-b2w, 18.3 m guide heights, points inside lakes left out; scripts and pictures in the local
folder `shots/rivers-2026-12-16/`): water stands 0.63 m over the ground at the centre line, 98 % of the points have a ribbon edge
more than 0.3 m in the air, 24-25 % more than 1 m, 4-5 % more than 2 m. Both banks hold the water on 1 % of the points. Width is
constant along half of the rivers. Cause: the level is fitted to the centre ground plus a share of a bed depth that nobody
cuts (`scrib-worldgen/crates/water/src/run.rs` `fit_levels`), and a ~12 m river is narrower than one guide cell.

**Design:**
1. *Level* from the banks: 0.2 m under the lowest ground across the section, never rising downstream, lake and sea levels
   as floors, a tributary ends at its receiver's level.
2. *Width and depth* vary along the course: narrower and deeper where steep, pools and shallows about every 6 widths, the two
   banks uneven, deeper on the outside of bends with a steeper bank there.
3. *Carve* as 2 m height stamps written by the world tool. The game already reads stamps (CPU, GPU, bounds), so
   the first look needs no game code. Kept places win over a river. Where the mesh is wider than the water it ends inside the bank.
4. To measure before keeping stamps as the final form: up to 60 river stamps share one lookup bin, and each terrain sample
   tests them all. If tile build time suffers, the channel gets its own index.

**Prototype result** (x10hs-b2w, copy `x10hs-b2w-rf0`, original untouched): mesh edge over 5 cm in the air on 0.46 % of the samples,
no dry centre, depth 0.75 / 1.13 / 1.71 m (p10/p50/p90), width p95/p5 in one river 1.78 (median), +18 MB of stamps, 10 s in Python.
Checked with the prototype's own copy of the height formula, not in the game. RF-1's solver on those beds: 0.66 / 1.55 / 2.77 m/s.
The profile FL-3 specs would gain or lose water along a reach by 32 % (median, std over mean); RF-1 does not.

**Owner 2026-12-16** (scene view of the prototype world): "rivers are in their bed, yes. banks are a bit too uniform but that will do (we're
not working on the Morrowind 10x project at the moment). no stutter. the river shader still looked like a still water." So RF-0 stops at the
prototype; the world tool is not changed now. Left for later: less uniform banks.

**Test (exact, synthetic):** both banks stand over the water on every section outside lakes and junctions; the level never rises
downstream; a stamp of a kept place is bit-identical; a straight river on a plane has the width and depth asked for.

## RF-V: real rivers in an authored world (owner 2026-12-16)

Owner: the rivers the original world already has become real rivers with flow, **always on**; extra rivers where the original has
none are nice to have and **optional**. A river here is a *file*: course, water level at its head and mouth, discharge, optics.
The bed is the world's own terrain, so RF-0 is not needed for the first part. Framework: a river body from that file, over the sea plane.
**Build (two steps, one look).** (1) The file is read into the same `GuideWater` a generated world gives, and goes through
`mw_environment_bevy/src/worldgen_water.rs` (`resolved`, `guide_bodies`, `bake`): mesh, query, swimming, joins and fades exist already.
(2) The surface: rivers read their own streaked ripple texture (FL-2) with RF-3's three additions, not the sea's waves slid along the
current: those move on their own, so the river reads as still water. RF-1 (speed from the real bed) follows on the same river.

Which rivers and their numbers: the content pack (`bevyrrowind/docs/specs/water-adapter.md`).

## RF-1: flow solved from the bed (replaces FL-1's profile and FL-3's potential flow)

FL-3 as written takes a potential flow and multiplies it by a bank profile; the product no longer conserves the
discharge. Sierra solves a normalised streamfunction instead (`src/hydro.js` `updateConveyance`, `solve`):

- Grid in ribbon space (across × along; theirs is 44 × 460, 1 m rows). `psi` lives on the faces between columns: 0 on one
  bank, 1 on the other, so nothing crosses the banks.
- Conductance of a cell = `depth^(5/3) × bend bias / roughness` (Manning), with a small floor on dry cells. First guess:
  running sum across each row. Then a few alternating Gauss-Seidel sweeps of the resistance-weighted Laplacian, `psi`
  kept increasing across the row. Theirs runs 5 sweeps; ours iterates to `water.flow.solve_tolerance`.
- Speed along = `Q (psi[i+1] - psi[i]) / (cell width × depth)`; speed across from the along-stream difference of `psi`,
  plus the slope of the banks. Slow banks, faster outer bends and flow round bars and islands come from the depth.
- `Q` per river: our Manning / Jarrett speed (kept, owner: speed good after G-W7) × the section's area.

Stays a bake: product `water.flow`, atlas and query reads exactly as FL-3 describes. **Limit:** an increasing `psi` cannot
flow backwards; eddies come from RF-2. **Test (exact, synthetic):** discharge equal across every section; uniform depth
gives a uniform speed; a deep half carries the larger share by the 5/3 law; a dry island carries none and the flow
rejoins behind it.

**As built (2026-12-16): `sf_water::flow_field`.** `FlowField::solve(spline, mesh params, settings, bed)`, a row per ribbon sample, 24
cells across; `river_mesh_on` writes it per vertex (13 across, was 5), `WorldspaceWater::set_flow` gives the query the same field.
Where it differs from the text above:
- Each row is solved exactly against its neighbours (tridiagonal), swept until it settles: the Odai's 297 rows take 48 sweeps, 6 ms.
- The discharge is the median over the river's sections of the Manning speed times the area, one number per river. A river whose flow
  grows with its tributaries is not handled yet.
- No atlas: the ribbon's vertices carry the flow. RF-2 needs finer than 2 m round a rock and brings the texture.
- `water.guide.bed_flow` switches it live (the bodies are built again off the frame).
- The bed is the host's shore mask, 3.7 m a texel on the original map. A ribbon must cover all the water of a section: an arm left
  out sends its share through the other one. An island inside the ribbon needs nothing, the solve parts round it.

## RF-2: rocks in the current (was "Later: placed rocks as flow obstacles")

From `hydro.js` `projectRock` and `src/rock-current.js`, per rock that breaks or nearly breaks the surface:

- a bow rise upstream, a wake trail downstream that widens and fades, a pair of counter-rotating eddies, a V of small
  waves; strength from how far the rock stands out of the water;
- the velocity near the waterline is turned along the rock's outline, never sped up beyond its input, so ripples and foam
  do not run through the stone; overlapping rocks blend, the nearest wins.

Inputs are generic: any placed object's footprint ellipsoid below and above the surface. Baked with RF-1. **Test:** the
velocity at the outline has no inward component; speed never above the input; a submerged rock changes nothing.

## RF-3: two-phase ripples without the pulse (additions to FL-2)

From `src/water.js:1126-1215`:

1. **Contrast correction.** Mixing two independent samples lowers the contrast at mid-blend, which reads as a pulse. Gain
   `sqrt(26/35) / sqrt(1 - 2k(1-k))`, eased off where the two samples are close together (slow water).
2. **Background drift.** One constant drift moves the whole pattern and is subtracted from both local offsets, so a reset
   never replays the same ripples.
3. **Quarter-cycle fine layer.** The fine octave runs a quarter phase off the broad one: one layer is always undiluted.

**Test:** CPU twin of the gain: mean variance over a cycle equals one sample's; drift cancels in the mean.

**As built (2026-12-16, with FL-2):** `sf_water::flow_normals` + `water_material.wesl` `ripple_layer`, on meshes that carry flow and ribbon
coordinates (`UV_0`, def `WATER_RIBBON`); switch `water.flow.ripples`. Where it differs from the text above and from FL-2:
- The pattern is laid out in metres across and along the river, so it follows the bends. World axes would shear it.
- The texture is round; the layers are stretched when read (`water.flow.streak`, live): the broad one along the river, the fine one across.
- The gain uses how alike the two copies are (an exponential fitted to the texture, tested), not an eased amount: the contrast is
  one sample's at every moment, not only on average.
- The slope still rises with speed (`water.flow.normal_gain`); FL-2's fall with speed is not built.
- Slopes come from a spectrum on the tile's own harmonics, not from stretched noise. Anisotropic reads (`water.flow.anisotropy`).

## RF-4: foam carried by the water

From `src/foam.js`. Today speed foam is computed in place; nothing travels. A GPU grid keeps four values per texel: surface
film, air below the surface, small relief, its rate. At a fixed 60 Hz: trace back along the flow, add foam at sources
(steep fast water, rock bows and wakes, plunge pools), let film and air die at different rates (air rises and feeds the
film), correct the blur that repeated resampling adds.

Theirs is laid out along one river and follows the camera along it. Ours is a world-space grid around the camera, like the
ripple grid, and reads the RF-1 flow; beyond it FL-2's speed foam, with a faded border. The sources are an input list, so
shore breakers can feed the same grid later (BG-24, its own slice). **Test:** a patch in a 1 m/s current is 1 m
downstream after 1 s; no sources: film and air only fall; no NaN.

**Plan for all foam, 2026-12-16** (owner: "the foam doesn't look great. never has !", shore and rivers; no kludges, one general solution; then "try to do all at
once"). Research: [first pass](../research/water-foam-2026-12-16.md), [second pass: code, industry, textures](../research/water-foam-2-2026-12-16.md) (wins where they differ).
Every good open or shipped foam is one chain: sources, a carried field, a tiled texture cut by the amount, its own light, a bubble layer. One for sea, shore, rivers, rocks, falls, wakes:
1. *FO-1, the look.* One foam function every water surface calls. A foam texture without visible repeats (hex tiling) cut by the amount: thin foam tears into holes,
   threads, then is gone, never a fade; old foam is the same texture blurred; its own relief, light, shadow and roughness; a bubble layer under the surface. The cellular
   lace goes (documented failure: "spider webs"). Ported from bevy-aqua `bevy-aqua-foam` 98d755f (MIT OR Apache-2.0, after Crest, MIT) and ocean-renderer-godot-csharp bea668b (MIT).
   *As built 2026-12-16 (ON by default, WA-33 awaiting owner):* `water_foam.wesl` `foam_look`, called by every water surface when `foam_look.x` is 1; `sf_water_bevy/src/foam.rs` holds `water.foam.*` (16 tunables, `WaterFoamSettings`, `slots()` filling `foam_look..4`; `water.foam.look` off = all four zero = the foam before, the live A/B). The picture is a file: the host lists `framework/water/foam/*.png` (`WaterInputs::with_rivers`, once at start; a file added there is one more choice, a mod's too), `water.foam.texture` (text; panel row through `options_from`) picks by name, the asset server loads it through the VFS and `follow_texture` swaps it in when it loads or is saved again; the generated 256 px stand-in stays when none reads. Measured on the GPU twin: the share covered is 0.04 at amount 0.1, 0.51 at 0.5, 1.00 at 1 (CPU twin 0.05 / 0.50 / 1.00): thin foam is thinner than its amount.
   The texture's levels are equalised (`sf_water::foam_pattern`), so an amount of foam is the share of surface covered, for any picture; two copies on moving water get
   `1 - (1 - a)^w` each, so the cover never pulses. Left for FO-1: the owner's look (WA-33).
2. *FO-2, the field.* World-space tiers round the camera (near fine, far coarse: one small grid shows a square without foam) holding fresh and settled foam; carried by the
   current, each dying at its own rate (data). Sources are a list: wave crests, breaking and shallow shore water, the simulation's agitation, things standing in the water,
   later falls and wakes. Replaces the shore band, the constant contact line and the speed foam.
   *As built 2026-12-16, on by default, WA-34 awaiting owner* (`water.foam.field` off = FO-1 with the amounts made in place; `water.foam.look` off = the foam before).
   - *In the game:* the host gives `WaterCoverInput` (`feed_cover`, `water.rs`); `water_map.rs` keeps a 320 px map under each tier (a thread, one upload per map; again when the tier nears its edge or the water changed, at most every `water.map.refresh_s`); `foam_field.rs` `follow` decides the ticks,
     `foam_field_pass.rs` runs them after the waves. The render side remembers what each layer holds. The material takes the field's amount by its share: fades over 6 % of a tier's side, 0 where its level is another water's, the in-place amount fills the rest. Contact foam only against what rises over the known bed, scaled by current or swell.
   - *Proven / not proven (2026-12-16, `foam_field_gpu_tests.rs`, real shaders, synthetic inputs):* proven on the GPU: rivers (current, window, origin, sources), the sea's crests (foam only in a displacement stripe, none on a calm sea), the breakers and the wash on a straight beach (foam from the break line to the waterline, none offshore, none inland, none with the waves off; the wash comes and goes each wave, mean steady over 90 s), the tiers' border (`tier_weight`/`carry_mix` in `water_foam.wesl`: no jump beyond the border's width, equal foam stays equal over the near border). Contact foam: read on the source only (the in-place amount is replaced by `1 - share` where the carried foam knows the water, so the shore's contact line is the carried wash). Not proven: a real coast (baked shore field, bathymetry, a bay), the material's pixel result, the sea at the far tier (4 taps), and any look.
   - *No pop:* a new map (other base) keeps the foam; a water that arrives starts at births against losses, not bare. Extra sources: `WaterFoamSources` (disc or segment, rate, freshness), pushed every frame before `WaterSystems::Drive`, emptied by the field; 64 nearest.
   - *Window:* `sf_water::Window`, texels fixed in the world, moved by whole texels: the texture is read back `shift_from` texels further. Corners are world texel counts in integers, so the floating origin only enters as `low() - origin`.
   - *Water under the grid:* `WorldspaceWater::cover()` (a cheap copy for another thread) and `Cover::map(window)`: level, depth, current, agitation, sea. Filled on the CPU, not by drawing the meshes: it is the query swimming uses, so any water works
     without a mesh pipeline per vertex layout, and it is independent of the foam window, so it can be made off the frame. Waters over each other: the query's order (network, then priority), so what you swim in is what foams; the field keeps the
     level, so the material can tell another water at the same place. A ribbon has no simulated agitation: the same measure is taken from its slope, speed and depth.
   - *Tick:* `water_foam_field.wesl`, `sf_water_bevy::foam_field`. Values: all foam and its fresh part (godot-csharp's pair, not two separate stores). Births per second against losses per second, so it stays in 0..1 and needs no `max`. Read linearly: a clamped
     Catmull-Rom lagged 8 % (0.915 m in 1 s at 1 m/s). Nothing held (new edge, jump): the far tier, else births against losses.
   - *The picture shows in the foam (2026-12-18, owner: "it just looks like white paint"; not seen again yet):* the cut filled every covered spot with one flat white. Now the cover inside it follows the picture's greys by `water.foam.grain` (0.8; `foam_thick`,
     twin `foam_pattern::thickness`): thin film lets the water through, ridges are white. Pictures 1024 px over 1.5 m (were 512 over 3 m: 6 mm a texel, holes wider than a contact line). Old foam is still softer, less so (blur 0.5 steps, edge 0.12; owner: "a nice touch"). One function, so every foam changes: sea, shore, falls.
   - *Foam against things (2026-12-17, WA-40 run 1: lines and trails there, trail gone fast):* `Cover::map` writes, per texel, how much solid edge goes through the waterline (layer 1, z): the host's solids (`WorldspaceWater::set_solids`, `sf_water::solids::SolidTiles::edges`,
     width over texel) and ground steeper than `water.foam.contact_slope`. The tick makes foam there at `contact` x `contact_rate` x (`contact_still` .. 1 by current or swell), the current carries it off. It only comes up to `contact_cover` (0.45 covers 45 % of the surface), as does the
     on-screen line, also round a body: the texture stays torn, never a solid line. A level hands over its fixed objects (`sf_water_host_bevy/src/standing.rs`). Not yet: baked game solids are not handed over (one `set_solids` call with `solids::kept`), and the level's things do not push its water.
   - *Decided for the rest:* near 512 texels of 0.25 m, far 512 of 2 m ticking every fourth time; contact at standing things stays screen-space in the material, only where the scene is clearly above the known bed and scaled by how the water moves;
     beyond the far tier today's amount; thin amounts get no curve (0.1 covers 0.04: foam that dies exponentially must end somewhere).
3. *FO-3, far rivers.* The network's mesh holds the resting *amount* only (the pattern stays the texture's); the field takes over near the camera without an edge.
4. *Later:* foam and wetness left on sand.

## RF-5: wakes in the ripple grid (additions to R2, R3 and FL-7)

From `src/wake.js`. Same wave-equation grid as our R2, with what R2 does not spec yet:

- **Depth.** Wave speed per face from the finite-depth law, with the harmonic mean of both sides' depth: waves slow in the
  shallows and stop at a shore instead of crossing a sandbank.
- **Current.** The grid drifts with the water and recentres only by whole texels: an old wake keeps its shape.
- **Sources that add no water.** Each push is a pressure shape whose sum is zero: no hump grows under a hull.
- **Edges** absorb outgoing waves over the outer rim; the time step is checked against the grid's stability limit.
- **Wake foam** goes into RF-4.

A boat is a set of such sources placed from its own hull (bow, stern, sides, propeller or oars) as data. Sierra's numbers
fit one small motorboat and one kayak: shapes are taken, constants are not. FL-7's owner rule stands: a wader never changes
the flow. **Test:** still water stays still; total height stays 0 after a push; nothing crosses a dry strip; a wake in a
1 m/s current moves 1 m in 1 s.

**Decided 2026-12-16: shallow water made linear over the resting water, not the plain wave equation.** The state is what bodies change (height, flow XZ), zero at
rest, so it starts and ends still and needs no seam. It costs the same two passes; the plain wave equation has no flow, so a body cannot refuse the current.
Bodies are a constraint on the water they cover (volume penalisation, Angot, Bruneau, Fabrie 1999): it moves as they do, for the part of the depth they reach. Bow
wave, slack wake and the parting current follow from that, and a push adds no water by construction. A fall is a pressure, `w^2 / 2g`. This replaces the
"Sources" above (no placed shapes, no boat case) and RF-6 item 3. "A wader never changes the flow" (FL-7) still holds for the resting flow and everything gameplay reads.

**As built, framework half (`sf_water_bevy`: `reactive.rs`, `reactive_pass.rs`, `water_reactive.wesl`, `reactive_tunables.rs`; on by default, but nothing happens until the host fills
`WaterBodies`):**
- *Window:* 256 texels of 0.125 m (32 m) round `WaterBodies::focus`, 128 of 0.25 on Medium, none on Low. It stays until the focus leaves its middle quarter, then moves by whole texels.
- *Tick:* 60 Hz, at most `max_ticks` a frame. `carry`: the state comes along with the current (cubic read: the linear one eats short ripples) and bodies are laid out; `settle`: flow on
  the faces from the heights, then heights from the flow; `show`: height, slope and level for the material. Layer depth `tanh(k h) / k`, held under Courant 0.5. State `Rgba32Float`.
- *Sleep:* a body slower than `rest_mps` against its water for `settle_s` leaves the list; five ripple lifetimes after the last push the window is gone. Bodies standing still in a
  current for as long keep their last picture without ticks.
- *Drawn:* slope into every water's normal where the level matches (0.5 to 1.5 m off fades out); height into the sea's clipmap only, not within `clear_m` of the camera (the lens'
  waterline does not know it). Pools, lakes and rivers: normals only, their meshes are too coarse; the clipmap keeps to it
  where it draws a river or lake (the shore square, BG-349; `water.reactive.held_lift` 1 = raised like the sea) and matches the ripples against that water's own level. Motion vectors do not know the height.
- *Foam:* a fast body or a hard fall pushes a `FoamSource`, the foam field carries it.

- *Proven on the GPU* (`reactive_tests.rs`): still stays 0; a push adds nothing (sum 7e-8 of 19); rings 1.09 m/s in 0.1 m (law 0.97) and 1.87 in 3 m (1.77); nothing crosses a dry strip; a ring is
  1 m downstream after 1 s at 1 m/s with the window and the origin moving; a 1 m post in 1 m/s, 0.4 m deep: +0.091 m before it, -0.053 behind, moving by under 2 mm a second after 30 s; 60 s of the
  worst forcing does not grow and is gone 20 s later. In the renderer (`foam_field_app_tests.rs`): sea, pool and river pipelines, ripples in the drawn texture, sleep, wake.
- *Host half built 2026-12-16* (game: `reactive_bodies.rs`; the host says who touches water, this crate decides who pushes): people and floaters become `WaterBody`s every frame; owner check WA-35 awaiting. *Left:* GPU ms. Measured slope round a 0.3 m wader (cap 1.5): outline 1.50, one texel out 1.10, 0.5 m 0.36, 1 m 0.13, 2 m 0.03 at 1.5 m/s; at 4 m/s the outline is 1.07 and 2 m out 0.34 (`the_slope_round_a_wader_by_speed_and_depth`).

## RF-6: one water per network, simulated (owner go 2026-12-16; a and b built, WA-29 passed)

Owner: "I hate kludges and scotch tape fixes. We need a proper generalistic solution", then yes to 1 and 2 below. Research:
[one surface](../research/water-one-surface-2026-12-16.md), [joins](../research/water-joins-2026-12-16.md), [Crimson Desert and
Horizon](../research/water-simulation-2026-12-16.md).

1. **One mesh per connected water.** Lakes, rivers, side rivers, outlets and delta arms of one network are one triangulation, built once: shared
   vertices, fine in rivers, coarse in lakes. Level, current, optics and ripple strength are smooth over it: no overlap, no owner, no fade, so inland
   joins do not exist. Unreal, Crest and bevy-aqua draw one camera mesh over fields instead; that needs texels finer than the narrowest river and has
   one level per place. Ours keeps detail and lets waters lie over each other. No shipped example of exactly this was found: our own inference.
2. **Level and current from one shallow-water simulation** of the whole network on its bed, with its inflows and its outlets (the sea, a fall, the map's
   edge), run until it rests, before play. Lakes, outlets, confluences, islands, deltas and rocks in the bed are no cases: they follow from the ground.
   Replaces RF-1's per-river solve once it is at least as good on the Odai. Reverses "fluid simulation: non-goal" (water history).
3. **Later, owner decides after the look at 2:** a live window round the player that starts from the resting state and takes it at its rim (rocks, wading,
   moved objects). Would take over RF-2 and part of RF-5. Cost on the target and the finer near mesh: unknown, measured first.
   Savings seen in Crimson Desert (owner 2026-12-16, video): the player's own ripples run on a coarser grid, and an object at rest is dropped from the
   simulation. Ours to try: the whole window sleeps once nothing in it moves and keeps its last state, so a log at rest costs nothing and still parts the water.

- **Cuts:** a drop too steep for a surface splits the network; the fall (FL-6) is a piece between, fed by the water above. Separate waters = separate meshes.
  **As built 2026-12-16 (`sf_water/src/network/falls.rs`; the sheet and spray are not built):** an edge between two cells is cut where the ground goes down by `water.fall.min_grade` (0.5) or more and goes on
  that steeply, and the water above stands `water.fall.min_drop_m` (2 m) over the water at the end of it. Read from ground and water only. A fall the water below fills up to the lip, or at rest to less than
  `water.fall.drowned_m` (1.5 m), becomes plain water again for good. At the lip the water leaves at its critical depth (Rouse 1936: the edge is a section of least energy, a control), or at its own speed where that is faster; it
  enters below where its arc lands, with its horizontal speed. A slanted lip counts its true length, not the cells' stairs. A fall is a face of the same equations, so the water is exact through it, and a lip that fades into a ramp
  (one water above and below) needs no case. All waters are still solved together, not one after another. `Network::falls()` gives `Fall { lip: [LipPoint], foot: [FootPoint], drop, discharge }`; the host keeps them in `NetworkFalls`.
  The mesh is one buffer in separate pieces: vertices at a cut are double, each side with its own water; `sample` never mixes across one.
- **Falls:** owner 2026-12-16: "maybe we'll do that with Hanabi". Spray, mist and plunge foam as `bevy_hanabi` GPU particles, emitted from the simulation's
  own water at the lip and the foot (amount, width, speed); the falling sheet itself stays FL-6b's mesh unless the look says otherwise. 0.20.0 is declared,
  not wired: first use, shared with the ROADMAP's "particles on `bevy_hanabi`". Replaces FL-6b's own mist cards (written when no 0.20 release existed).
  Cost first (owner: "I think waterfalls are extremely expensive"): mesh + particles is the default, as Crimson Desert ends its simulation at the lip. A 3D
  liquid (`bevy_fluid`) is at most an experiment for one hero fall, after a measurement.
  **The falling water drawn, as built 2026-12-17 (`sf_water_bevy/src/fall.rs`, `water_fall.wesl`; host `water_network.rs`; WA-36 awaiting):** `WaterMeshSurface::falling`
  is drawn by the water's own material with the def `WATER_FALL` (its mesh carries `ATTRIBUTE_WATER_FALL` and `_SHEET`). How far the sheet's normal has turned from up (0.02 to 0.5) blends
  the river's look into the fall's, so the lip needs no seam. Patterns lie by (seconds since the lip - clock): they fall at the water's true speed and stretch with it. White = `water.fall.white` x
  measured nappe air, 0.0246 (L/h)^1.0218 (Water 13(11) 1593); holes grow to `water.fall.holes` over the break-up length 6 q^0.32 (Horeni, USBR PAP-1119), not on rock, from the foam texture at
  `water.fall.strand_m`. Seen through: the sheet's own thickness, not the depth behind it; against the sky the sky's image. White water lets light through from behind. Coverage is dither. No SSPR, no mirror plane, no look
  from under water. With `water.foam.look` off a fall is plain white by amount, without holes. Numbers are `Guess` until the owner looks. *Left:* spray, motion vectors, GPU ms.
  **RF-6 Falls, the foot, as built 2026-12-17 (`sf_water/src/network/foot.rs`, `sf_water_bevy/src/fall_foot.rs`):** the nearest `water.fall.near` falls within the foam field's far grid (or the reacting window) feed it each frame: foam bands along the foot (`water.fall.foam` x sqrt(q x drop)) and 1 to 3 pulsing bodies per piece (`water.fall.plunge`, every `water.fall.pulse_s`, own phase) that take only the free places of `WaterBodies` after `feed_bodies`; none on dry ground. Numbers: ledger. Needs the owner's look (WA-36).
  **RF-6 Falls, spray, maths only 2026-12-17 (`sf_water/src/network/spray.rs`):** one `Spray` a sheet (foot, way out, width, drop, run, flow per metre,
  landing speed, time); births a second = per metre x width x sqrt(flow per metre x drop), mist to half of speed^2 / 2g, the nearest within reach, one
  factor for the cap.
  **RF-6 Falls, spray, as built 2026-12-17 (`sf_water_fx_bevy`, `bevy_hanabi` 0.20, GPU particles):** the host spawns one `FallSpray` a sheet at its foot,
  +Z downstream (`water_network::arrive`); the 16 nearest within `water.fall.spray.reach_m` get two effects as children, the others none. Droplets: 40 % off
  the sheet, the rest from the foot, ballistic with air drag, cards drawn out along their way, never under a pixel (they fade). Mist: cards that rise to
  `Spray::rise`, grow and go with the wind, thin by age, height, at the pool's level, at the sheet and at the eye. Simulated in the fall's own frame, so
  an origin shift does not touch them. Light per fall on the CPU (`light_of`: each directional light scattered with a forward lobe, plus ambient and
  `sky_fill`), written per particle in the update stage (properties have no index in the render stage), exposed in the vertex stage. Off on Low and with
  the eye under water. Second half, same day (WA-37): froxel fog (RO-13); shade = the ground's shadow height toward each light
  (`water_network::shade` on `sf_terrain::shadow`, `water.fall.shade_reach_m`/`shade_steps`), asked again once the light has turned 0.02 degrees, takes the
  light's direct part and leaves the sky's; `water.fall.mist_opacity`. Only the ground shades: no rocks, trees, houses. *Left:* GPU ms, the owner's look.
  **The sheet's geometry, as built 2026-12-17 (`sf_water/src/network/sheet.rs`):** `Fall::sheets` gives one mesh per unbroken lip that carries `water.fall.min_flow` or more. It starts on
  the river's own lip vertices (`LipPoint::edge`). Each corner sends one column down in free flight; where the rock is in the way the water slides on it under gravity and the network's Manning friction, and flies again where
  the rock falls away. The surface drawn is the outer one, thickness = flow per metre / speed. It ends 0.15 m under the foot's water. Vertices carry the time of fall, so a pattern laid out by it moves at the water's speed.
- **The sea is the one remaining join**, as it is an endless wave mesh: the network's mesh reaches past the mouth to where it equals the sea (same height
  function, waves stopped by the current as in the older design's 3), and the sea is not drawn under it.
- **To prove first:** the simulation rests (a lake flat and still, the same water through every section) in a build-time cost that fits; the ripples' along/across
  coordinates continuous over lake, river and island; mesh size on x10hs-b2w; the mouth without a crack in a storm.
- **Known limits:** it shows every fault of the ground (water leaves a bed whose bank is too low); a calm deep river like the Odai will look much as with RF-1.

| Step | Done when |
|---|---|
| RF-6a simulation, no Bevy (`sf_water`) | exact tests: still lake stays flat over an uneven bed; mass kept; a uniform channel reaches its Manning depth; dry stays dry; the arms round an island add up to the inflow |
| RF-6b one mesh + test level (lake, river with island and rocks, side river, delta) | passed 2026-12-16 ("it's amazing"); ripples along the current passed (WA-30), the wait at the start still to do |
| RF-6c the Odai, its mouth, calm and storm | the owner looks; RF-1's solve and the dithered fades go |
| RF-6d falls (FL-6); after the water that reacts to the player and objects (owner 2026-12-16); `level-river` first gets more breaks in the terrain, for real falls | the owner looks |
| RF-6e river dressing as a mod (owner 2026-12-16: later, once the main bricks stand) | see below |

**RF-6e, what it asks of the bricks before it.** Owner: "if we want the simulation to be interesting, we'll have to edit a bit the terrain and add rocks in the
rivers [...] as a mod of course. otherwise the river bed is so smooth that the simulation won't be super interesting (crimson desert look is due to that in a
big part)". So the simulation's ground is the terrain *and* the solid objects standing in it, whichever mod places them; a mod that changes either makes
that network's water be solved again, and only that one. Rocks alone stir little where a river hardly falls: shallows, steps and narrows come with them.

### Solids in the simulation (2026-12-17; wired into the bake and the game, on: `water.network.solids`)

**Water let in from outside starts from rest** (`flow.rs` `carried`). A held cell (the sea at a drain) takes part in no momentum equation, so water that came in over it was sped up for nothing: friction alone held it. Over a half-sunk rock at the drain that made a 20 m/s jet, which kept the whole river swinging; the "dams" upstream were its waves, no solid was one. Now what enters from a held cell is charged with starting at speed 0. Test: `the_sea_gives_no_speed_for_nothing` (a strait with a 0.5 m drop: 5.1 m/s before, 2.2 after, 3.1 is all the drop can give). Parts thinner than half a cell dam nothing: `a_pier_and_a_rock_at_the_sea_do_not_dam_the_river` (22 posts: 1.6 cm of backwater).

`sf_water/src/solids.rs` (rule and limits in its module docs): placed meshes -> `SolidTile` (64 m, 12.5 cm columns: how high the solid standing on the bed reaches) -> `solid_ground`, the terrain with them on it, the solver's ground.
Cells covered by more than half are bed; less is a `Stand` (width, top) for foam. Unreal's baked river takes chosen actors as its "bottom contour", Crest renders chosen layers into a seabed height: the same idea. The saved water compares the heights it read, so a moved dock would solve that river again and only that one.
**Wiring.** Step `water.solids` (`SolidsStep`, subject = square | worldspace) makes a tile when a solve first asks for it, from what the host says stands there (`SolidSource`; Morrowind: `mw_bake/src/water.rs`, the navmesh's own per-cell list and the mover's shapes, less doors and items a hand can take). `solve_ahead` lays `solids::baked` on the terrain, the game the same tiles by the manifest (`solids::kept`, `Waters::solids`); the surface mesh is cut against the same ground and runs one cell into a wall, so no gap shows. `water.solids.gap_m` 0.3 (Guess). Not done: foam at the waterline (`Stand` has the width and height for it).

### RF-6 Tiles and the mirror (built 2026-12-17, not seen in the game)
- **Tiles** (`sf_water/src/network/tiles.rs`, `water.network.tile_m` 64): the finished mesh is cut by triangle middle, after the normals; all tiles keep the network's origin, so shared vertices are the same bits. Each has its own box.
- **Plane** (`sf_water/src/mirror.rs`): one weighted mean of the levels of the wet cells' squares (tile / 16): area / distance^5 (softened by one square) x ((1 + cos of the angle to the view) / 2)^4, at least 0.02. A function of place and view: no hysteresis, no clock. The weight must not end at an edge: the first version (eye height as a factor, a view cone down to nothing, three rounds leaving out far levels) jumped 12 m in 2 cm at a fall. Now, 17 m down: an even slope at most 1.2 mm in 2 cm (the river itself: 0.85), a 12 m fall at most 6.7 cm in 2 cm, over some 5 m of way; meanwhile neither water keeps its image. A nearer level body (sea, pool, lake polygon) keeps its exact level; since 2026-12-26 the level slides to another water's while that is at most `water.reflection.blend` farther, and the sea counts only from where it shows (BG-623).
- **Pixel**: `mirror_share` (Rust and `water_common.wesl`): full while the image slips under `water.reflection.slip` (0.02 rad), none from three times that. On an even 4 % slope that is from 3 to about 8 m ahead at eye height, sky image elsewhere; gentler rivers keep more. Level bodies off the plane take the same share by their own height (2026-12-26, BG-623; before: nothing past 0.01 m). Falling sheets mirror nothing, as before the tiles, so at a lip the local image ends where the sheet begins, as it did.
- **One material** for all tiles of one look, another for its sheets; the sky visibility gets one plane for each of the 8 nearest networks.
- **Rest**: with only sloping water shown, snapshot, SSPR and velocity run while a tile is in view (box + `water.gate.margin_m`) or the eye is in it; FFT, foam and wakes also while a tile lies within the fine foam's reach. Independent of `water.gate.visible`.
- **`water.gate.visible`** stays off: owner rule of 2026-11-15, opt-in until its interleaved A/B wins; that A/B and WA-7 never ran. To switch it on for tiles: the A/B shows a gain with a river hidden behind land, and WA-7 is passed. It would add what tiles lack: occlusion, and a frustum test beside a shown sea.
- **Left:** far tiles are not coarsened, GPU ms.

### RF-6a and the mesh of RF-6b: state on 2026-12-16 (`sf_water::network`, test builds only)

**Scheme.** Shallow water on a staggered grid, gravity and levels solved together, the current carrying itself explicitly (semi-implicit after
Casulli; read: Busto & Dumbser 2023, arXiv 2301.08823, eq. 6-20), upstream depth at the faces (Chentanez & Müller 2010, eq. 5-6), Manning friction at
the new speed in closed form. Why not an explicit scheme: its step is bound by the gravity wave (0.055 s on the Odai at 3.7 m), while a lake takes
its area over the outlet's response to fill (a 500 m lake: hours to days of simulated time). Here each face has its own step and the levels' step grows
without end. Cells: `water.network.cell_m` along every shore, doubling where the water is `to_shore` cells wide of it on all sides; one rule, no kinds of water.

**Reuse check** (sources read, versions as named). All have lake at rest, drying and Manning; all step explicitly on one uniform rectangle, none looks for a steady state:
- `bevy_fluid_wave` 2bfa8d7 (MIT, no Bevy, rustfft only): KP07, step `cfl / rate` (`src/swe.rs:335`). **Ran on the Odai** (3.66 m, 32,250 cells, one thread): after 1800 s
  simulated, 705 s of wall time, outflow 17.7 of 19 m³/s, still moving 7.5 cm in 300 s. Its GPU twin (`bevy_fluid_ocean`, read by the coordinator, not here) is the candidate for step 3's live window, and its CPU one our cross-check.
- `hydroflux` 385a860 (MIT or Apache-2.0): HLLC, MUSCL, `update.rs:148` CFL step; one boundary kind per side (`boundary.rs:80`), needs SurtGIS from git. Its Manning channel is also one of our tests.
- `hydr-solver` 0.5.1 (Apache-2.0): step from `cfl / frequency` (`stepping/prepare.rs:152`), on its own `numr` runtime; `arus-hydraulics` 0.1.0 wraps it. `surtgis-flow` 1.10.9: HLL with debris friction, `stepper.rs:388`.
- `pravash` is GPL-3.0-only. Sparse solver: `faer` 0.24 (MIT, 12 required dependencies) was not taken; ours is `network/lu.rs`.

**Odai, 19 m³/s** (8 threads, release): 2 m cells 21 s, 1 m cells 90 s, both stopped at 2000 steps with levels still moving 2-5 mm and currents 2-3 mm/s a step. 19.00 m³/s through every
section; speeds 0.2-0.6 m/s in pools, up to 2.4 in the narrow at (-554, 673). **The water stands 0.7-1.4 m higher than the drawn levels** down to a bar near (-540, 655), where it falls
0.85 m: the drawn river does not let 19 m³/s through. `bevy_fluid_wave` gives the same steps (1.57, 1.51, 1.23, 1.20, 1.10, 0.97, then 0.04 m). No more than 8-32 m² of film leaves the bed.

**Swing: cause proven, removed (2026-12-16, second pass).** A face took its momentum from the one cell upstream, so the equations jumped when its speed changed sign and some faces had no answer to rest at.
With that choice frozen, and nothing else changed, the failing tests settled to 1e-6 m or better. Now the half of each cell beside a face counts, inflow only, with no jump (`flow.rs` `carried`): channel and
side river settle (398-603 steps). The numbers above are from before this; the Odai and the lake network were not run again.
**Levels first (built).** The first steps leave inertia out (friction and gravity only): far fewer steps, most tests stay on their first grid, and the hump, the disturbed lake and the steep step now come out right.
**Rest (built), in visible terms.** Two windows in a row, each a mean over 20, 30, 45... steps, differ by less than 1 cm a minute on 99 % of the wet area, and outflow is within 1 % of inflow
(`water.network.rest_*`). Time past a minute in a cell's own clock earns nothing, so a slowly rising lake is not called still. The result is the last window's mean. `Rest` tells the worst cells and how much of the area
trembles round its mean. Needed because water at its critical depth does not stand still: beside the test island 12 % of the area goes up and down by up to 3.4 cm; the old scheme hid this by cutting its step by 50 and never ended.
**Water nothing feeds is dropped (built).** On the way to rest some could spill into a closed hollow and stay (3.3 m behind a dam in a test).
**Not run on this code:** the Odai, the 500 m lake with 2 km of river (the numbers above are from before), the lake at its outlet's need.

**Many waters (2026-12-17, half built).** Networks are kept by id and spawned at each world entry; an inflow without a way out is left out alone (`Network::dropped`); the query finds networks by box, overlaps go by priority, then id. A first search (a spring's way out, a
pool's cells) ends at `water.network.search_cells` (4 million): `NetworkError::SearchLimit`, told apart from `NoWayOut` (walled in); a failing pool leaves only itself out. All Bevy meshes
are built on the worker, a false-colour view only when `water.network.show` asks. Not built: tiles and the mirror plane of a sloping river (design: `.sessions/water-finish.md`), side-by-side solves.

**Run once, kept on disk (`network/save.rs`, built 2026-12-17).** `solve_or_load(job, folder)`: one folder a network (the level host gives `<bake cache>/water/<name>`, made by `save::folder`: readable part plus a digest, so any name is safe and has its own), each a small `sf_bake` store with its trace, so a world with
many networks solves only those that changed. The key: springs, drains, pools, every setting but the threads, and a digest of the solver's own source files, so an edit there solves again without a version to remember. The ground is a
closure: the solver reads it only at the middles of one lattice's cells (`grid::height`) and depends on nothing else, so the trace records which squares of 32 x 32 cells it looked into and the digest of every height in them; the next start
reads those heights again and compares. Ground it never looked at may change freely; 1 mm inside solves again. A failed solve is kept too. A damaged object (checked against its digest), a cut trace or no folder end in a solve, with a
warning. The network is saved, mesh and sheets are made from it at each start. Not in the key: the compiler and the maths library (`cbrt`, `powf`).
**What the first solve costs (2026-12-17).** Nearly all of it is the LU of the level equations, once per Newton correction. Read from a trace of every correction: the whole net was solved after two or three, then one shore
cell that had just turned wet used up the rest. What leaves a film hardly grows with its depth, so the correction threw that cell up by 0.1-1 m, and each later one took off only a share; 198 of river-lab's 554 steps ran out of
corrections. Now a cell whose depth more than doubles or halves in a correction is solved alone against its neighbours, high ground first, from the level before (nonlinear elimination, `flow.rs` `settle`), unless more than 1 in 32
do: four corrections a step, each far smaller than the one before. The LU follows its own tree (two halves side by side, then the line between them, row by row), and all loops share one pool of `threads` threads instead of starting threads each time.
**Tried, not kept:** the factors of one correction for the next ones. River-lab gained about 10 %, but the disturbed lake went from 103 to 822 steps and rested with 2.2 cm/s left at its shore. **Not tried:** freezing a water above a fall.
**Across grids (2026-12-23, `carried.rs`).** What passes each fine edge goes from grid to grid: a face that is there again goes on as it was, a split cell passes its water evenly. The last grid of a made-up river rests after 95 steps instead of 162.
**A coarse start (2026-12-23, `coarse.rs`, off: `water.network.coarse_starts` 0).** The water is first run on cells of twice the size to 90 % at rest, then handed down: levels to the four fine cells, and two coarse cells further over lower ground; the fine cells run
the same loop to the same test of rest. The ground is still asked at the fine middles only (`Ground::set_step`: a coarse bed is the mean of the fine ones), so solids and the kept water's trace stay as they were. Thrown away, for a cold start to the bit: an outlet
narrower than 1.4 coarse cells, another spring or pool left out than on the fine cells, water lost, more than twice the poured area. Its levels are right long before its currents, so the fine cells are
watched for rest only after 130 steps (`CALM`). 1.4 to 1.8 times faster on made-up rivers, same discharges, levels within 1 mm on 99 %; off because on 1 km the fast currents differ from the cold start's a little more than allowed (ledger 2026-12-23).

**The mesh (`network/surface.rs`, built).** Vertices = cell corners with the water of `sample`; a cell beside smaller ones is a fan over their corners, so no cracks at any size jump; one ring of dry cells is drawn and the ground cuts
the shore; a vertex no wet cell touches lies at least 5 cm under the ground. Per vertex: current, agitation, normal. Lake + outlet + 120 m of river with a rock: 5,608 cells, 4,993 vertices, 9,316 triangles; 1.5 cm most between mesh
and `sample` inside a triangle. Not done: fewer triangles in calm rivers (cells of 1 m everywhere there), tiles for culling.

**Steep narrow water, diagnosis (2026-12-17, nothing fixed yet).** The mesh holds over the ground it was solved on; it does not hold over the ground as it is *drawn* from afar. Terrain draws a height every
0.5 m up to 48 m from the eye, every 1 m up to 96 m, every 2 m up to 192 m (`CdlodSettings::lod0_range`), and 2 m samples cannot show a bed 1 to 3 m wide: the banks' heights lie across the water. Share of the water (over 5 cm
deep) under the drawn ground: synthetic 15 % grade, 1.8 m wide: 0.4, 4.2, 53 %; the Odai's kept brook where it falls 15 to 30 %: 0.3, 2.9, 24 %, over 30 %: 4.0, 5.2, 45 %. There it also falls apart: pieces of 22, 21 and 5 m2 near
(-94 to -109, 116). Ranges and the 1 m and 2 m heights (every second, every fourth of the baked ones) are read from the code; no frame was captured. Two ways, not chosen: terrain keeps its finest heights near thin water, or distant water tiles are laid over the drawn heights.
*Folds are no worse in turns than in straights* (15 % grade: median 2.1 against 2.3 degrees, 95 % 6.8 against 7.6), so the mesh is not what is choppy *in turns*. Open, not measured: the ripple layer, whose pattern changes with every 15 degrees of heading.
*Ground relief* (`terrain.detail.enabled`) is off by default, so it is no cause; on, at the game's 0.25 m, it would stand through 0.15 m of water.
*Tried, not kept:* each cell's level as a leaning plane at the corners (after [Cornel et al. 2019](https://www.cg.tuwien.ac.at/research/publications/2019/CORNEL-2019-IVF/CORNEL-2019-IVF-Paper.pdf), which carries wet levels on into dry cells). Ledger 2026-12-17. Measures: `steep_tests.rs`, and `SURFACE=1` on `odai_water_real_install`.

**The test level and the host (built 2026-12-16, rough).** `sf_level::Land` (`land:` in a level file): hollows, courses, mounds and rocks over a plain, as one function of place, read by the drawn
ground, its colliders and the solve; springs and drains beside it. `mw_environment_bevy::water_network` runs any ground, springs and drains on a worker thread, draws the one mesh with the present water material
(the sea's small waves carried by the current) and answers the CPU query (`WorldspaceWater::add_network`). `water.network.show` paints level, speed or agitation instead. Scene `level-river` (WA-29).

**Ripples without ribbon coordinates (built 2026-12-16, WA-30 passed).** A pattern turned per pixel tears; the flow map techniques give each patch one uniform direction
([Catlike, directional flow](https://catlikecoding.com/unity/tutorials/flow/directional-flow/), after van Hoesel's Tiled Directional Flow), but blend 4 tiles, need a flow texture and show their grid where tiles mix.
Ours: a fixed set of directions (`water.flow.directions`, 24) instead of tiles. A pixel reads the two nearest to its current, each through the ribbon's `ripple_layer` in metres of the mesh turned to that direction, each starting elsewhere in
the pattern. The pattern is Gaussian, so the mix divided by `sqrt(a² + b²)` keeps its contrast (Heitz & Neyret 2018; formula read in [Burley, JCGT 8(4) 2019](https://jcgt.org/published/0008/04/02/), eq. 2, as the paper itself could not be fetched).
Where two neighbours line up by chance (under 1 % of the surface) the mix is up to 1.4 times too strong: Burley names the same limit. Strength follows the current (`water.flow.ripple_full_mps`, 0.25): the ripples' share rises smoothly from 0, the
wind's cascades take the rest, squares summing to 1. Def `WATER_CURRENT` = a flow without ribbon coordinates; the ribbon river's linked shader is unchanged but for one unused uniform slot. 8 texture reads against 4, and no cascades in a river.
Twins: `flow_normals::{headings, heading, current_share}`. Not measured: GPU cost. Foam untouched.

### RF-6c: no seam anywhere (design 2026-12-17, nothing built; replaces "Earlier, sea-only")

*[read]* = in the code or a source, *[guess]* = not measured.
Q `query.rs`, N `network/mod.rs` (`sf_water`); L `lib.rs`, D `medium.rs`, M `water_material.wesl`, C `water_common.wesl` (`sf_water_bevy`).

**What differs today at the line** *[read]*

| | River network beside the sea |
|---|---|
| Who is drawn | both: the sea's clipmap has no cut under a network (M `fragment`). The network ends at its drain (`grid.rs:449`): the straight line |
| Level | same at the drain; upstream the sea's waves come through the river |
| Current | stops dead: the drain's cells get `NetworkSample::default()` (N:578), and with it the ripples' `share` |
| Waves | the mesh vertex is flat (M `vertex` with `WATER_MESH`); the sea has cascades and shore waves (C `surface_at`) |
| Normals | chop 0.12 (L:549) against 1; shore field only for the ocean (L:1334) |
| Colour | one coastal look (`worldgen_water.rs:245`) against the sea's region map (L:1344) |
| Foam | whitecaps, breakers and swash need the shore field, so none on the river; carried foam is born by `sea` 0/1 (`cover.rs`) |
| Reflection | one plane, sea *or* river (L:1533); the sea keeps its image only within 1 cm of it (L:1418), the river by slip: at the line one loses its image at once |
| Motion vectors | only the clipmap is redrawn (`water_velocity.wesl`): waves on the mesh would smear |
| Under water | the look is searched among `WaterSurface`s only (D:501-526): in a network the sea's base look; waterline on a flat level |
| Query | the network answers first, flat, normal up (Q `network_at`); one step on the sea has waves: a swimmer jumps |

| Other pairs | Today |
|---|---|
| River and lake, river and river, at any height, one network | no join: one mesh, one solve. Only a fall cuts it |
| Two networks, or a pool (`WaterSurface`) beside a network | two surfaces, two levels; the query goes by priority, the drawing by height |
| Lake and sea | a lake with an outlet is a network: the table above. A level polygon: hard edge, all of the above |
| 10x guide rivers and lakes | dithered fade (`joins.rs`); they go when those waters become networks |

**The mechanism: one water function, one owner.** Every water pixel, vertex and query evaluates the same function of one *place*: `surface = level + K x waves`, `look = mix(inland, sea, S)`.
A place is (level, current `U`, depth `d`, sea share `S`). The network's mesh carries it per vertex (level, current there today; `S` and `d` new). The sea is the same function with the constant place (sea level, 0, -, 1).
1. **Touching waters are one network.** The only water outside a network is an endless one (the sea, a flooded interior, at any level). So there is exactly one kind of join: a network's drain into an endless water.
2. **The apron.** The network goes on past its drain, over the endless water, to a rim where level = its level, `U` = 0, `S` = 1. There both are the same function, so it does not matter which is drawn: no fade, no dither.
3. **One owner.** The endless water is not drawn where a network owns the place: one channel beside the bed slope (`R16Float` to `Rg16Float`, the parked patch's way), 0 from two texels inside the rim. Between, both are drawn, equal. A texel beside uncovered sea is never cut, or a hole opens.

*Why not the others.* A merged window texture for all water (Unreal, Crest): one level per place, texels coarser than a brook, and our window maps end near the camera. Shares summing to one: every shader needs every body's data, and levels still cross. A cut at shared vertices: the sea's grid moves with the camera.
*Industry (read this run):* Unreal and Crest draw all bodies as one tile mesh over a data layer (level, ground, flow) and damp waves by depth, not by kind of water. Unreal's rivers have no waves; it joins by priority and River To Lake / Ocean materials ([docs](https://dev.epicgames.com/documentation/unreal-engine/water-body-actors-in-unreal-engine); what those blend: not found, the source is closed to us). Crest (MIT, 03cad68) adds heights. Both name our problem as their weak spot: bordering bodies with different looks.

**Waves up the mouth, current out to sea.** `K` per cascade `c` = `S x B_c(U) x (1 - (1 - S)(1 - D(d)))`; at the rim exactly 1.
- `B_c`: a current against the waves stops those whose deep-water speed is under 4 `U` (confirmed in a flume, [sources](../research/water-mouth-contact-foam-2026-12-17.md); waves steepen and break before it, so a ramp, not a step; `current_scale` in `.sessions/parked/sea-join/sea_join.rs`). 0.8 m/s stops all under 6.6 m: chop dies first, swell last.
- `D` = the smaller of `2 d / wavelength` (Crest, `AnimWavesGerstner.shader:76`) and `0.39 d / a`, at most 1, `a` the sea's amplitude: waves break at about 0.78 of the depth (Bosboom & Stive 5.2.5).
- `S` falls up-river with the way through water from the rim, over `water.join.reach_widths` (3, *[guess]*) of the drain's width; the shore field stays on top.
- The apron's current: potential flow on the apron's cells, times a smoothstep to 0 at the rim. It fans out and slows by itself. Apron: half disc of 3 drain widths, at least 15 m *[guess]*.

**The query** samples the network's place and adds `K x` the same twin and shore waves as the sea branch (one function for both, Q `sample`). Kind `Ocean` from `S` 0.5 on. (The twin has only the longest cascade, as at sea.)

**Cost** *[guess, measure in step 2]*: one more channel of a texture the sea reads anyway; waves in the vertices of tiles with `S` > 0 (0.5 m cells, no coarsening there; some 50,000 at a mouth), shore waves in their pixels; under 0.2 ms. Saved: the sea's shading under rivers. Waters without sea keep today's shader (a def).

**Steps**, one commit each; tests walk lines across rim, drain and apron sides, calm and at 20 m/s wind, over 10 s:

| | Built | Test in numbers | Can go wrong |
|---|---|---|---|
| 1 | place: apron, `S`, `d`, owner channel (`sf_water`); level `water-joins` | level, `U`, `S` change by less than 1 cm, 2 cm/s, 0.05 a 0.5 m; at the rim equal to the sea to 1e-4; no point without an owner, none between rim and shore cut | `sf_water/src/network` edits ask for a new bake; aprons round a headland |
| 2 | drawn: waves, chop, regions' colour, foam on the mesh by `S`; the sea cut. **The owner looks** | Rust twins of height, slope, sigma, whitecaps: both bodies equal in the overlap to 1 mm, 1e-3; `K` 0.8 m/s: 5 m wave 0, 60 m wave 1; sea elsewhere bit-identical | swash on the apron's beach: the mesh dives under dry ground (`surface.rs` `UNDER_M`), with `S` > 0 it must lie at sea level instead |
| 3 | mirror: the sea joins the weighted plane and takes `mirror_share` too; motion vectors for moving tiles; wakes raise the mesh | plane moves under 2 mm in 2 cm of camera way across the mouth; calm open sea keeps its exact plane | calm sea far off the plane by a few cm loses its image |
| 4 | query, swimming, floating, waterline and under-water look by `S` | swimmer crossing at 1 m/s: height equals the drawn twin to 1 cm (longest cascade), steps under 1 cm; sigma continuous | the look found by query, not by entity: check interiors |
| 5 | touching waters merged: inputs of networks whose wet cells meet are solved as one; level pools as `pools` | two springs' networks and a pool: one id, one level at the touch | one more solve (bake only); both ids stay known |
| 6 | removed: the dither fade for networks, RF-1 where a network runs; GPU ms in the ledger | census | 10x stays on ribbons |

**Changed 2026-12-17:** no separate level; the end of river-lab gets a sea instead (it already shows every join inside one network). The layout below is kept as a list of cases.
**Level `water-joins`** (`land:`, sea at 0; levels have only pools today, step 1 adds `sea: true`). 320 x 200 m, plain at 6 m, sea in the east, 1:15 beach from x = 100:
A (z = -70) fast mouth: 8 m wide, 1.5 m deep, 12 m3/s, about 1 m/s. B (z = -20) slow wide mouth with a bar: 25 m, 2.5 m deep, bar at -0.8, 10 m3/s. C (z = 30) a lake at 0.4 m, radius 20, with a 5 m outlet to the sea. D (z = 75) a lagoon at sea level, open by a 15 m gap, no spring. E (x = -90) a lake at 4 m, radius 18, with a brook in and one out to A: river and lake up high. F (x = -40, z = 50) two springs whose waters meet, given as two records. G (x = -100, z = 70) a level pool at 4 m touching F's river.
Cameras: low over each line, from 120 m, half under water at A and B. Panel: calm / breeze / storm, hour, "joins" before / after, "show" water / level / current / sea share / owner; a float crosses A, B and C by itself.

## Order

| Slice | Depends | Where it is seen |
|---|---|---|
| RF-V + FL-2 with RF-3 (built, passed by the owner 2026-12-16) | none | the Odai at Balmora |
| RF-0 | parked after the prototype (owner 2026-12-16) | generated rivers |
| RF-1 (built 2026-12-16, awaiting the owner) | a bed: RF-0, or the world's own terrain | any river |
| RF-6a-d (**next**, owner go 2026-12-16) | RF-1's bed and tests | a test level, then the Odai's mouth |
| RF-2 | RF-1 | rocks placed in a river |
| RF-4 | RF-1 (sources from RF-2) | rapids, below falls |
| RF-5 | R2 | wading, later ships |

GPU and CPU costs: unknown until built; each slice gets a switch and one `perf ab` arm against water.md's budget rows.
Tunables are declared per slice when built, with "Sierra Water f154e61" as the source where a default comes from it.

## Not taken

Its caustics (ours are traced from the real wave surface), sediment and erosion, the lake draining, the boat race, the
audio. The shallow-water solver (`src/finite-volume.js`) was on this list; RF-6 reads it. The whirlpool
(`src/vortex-flow.js`, a closed-form funnel and spiral) is a candidate for the storm sea if the owner wants one.
