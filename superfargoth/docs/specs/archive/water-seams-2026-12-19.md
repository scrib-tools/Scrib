# Water seams spec as of 2026-12-19 (superseded)

Superseded 2026-12-19: written on the two-mesh assumption (Swash patches inside a square cut out of our sea), which the
owner rejected. Current design: `../water-seams.md`. Kept verbatim below for history.

# Water seams: one water from the lake to the open sea, with the live shore in between (J1-J7)

Design 2026-12-19 (Opus, owner request: "with the new system taken from Swash, how should we connect the different water
bodies together so we don't see any seam?"). Nothing built. Builder: DeepSeek, slice by slice; review: Opus, once, at the
end. *[read]* = in the code or a source read this run; *[guess]* = not measured.

## Goal

A player walks from a lake down a river, through its mouth on a beach, and swims out to sea, in calm and in storm, and sees
no line anywhere: no step in height, no jump in colour, ripples, waves or foam, no hole, no doubled surface, no pop when the
camera moves, nothing that changes when the head goes under water, and a floating crate drifts across every join without a
jolt. With the live shore (Swash port) running at the mouth, and without it (far away, Low preset, or switched off).

## Three waters, one rule

| Water | Crate, spec | Drawn by | Level and current |
|---|---|---|---|
| The sea, endless | `sf_water(_bevy)`, `water.md` | camera clipmap (7 rings from 0.25 m) | sea level + FFT cascades + analytic shore trains (`water_common.wesl:398`) |
| A network (lakes, rivers, deltas, one mesh each) | `sf_water::network`, `water-river-flow.md` RF-6 | its own triangulation, built once | baked shallow-water solve at rest |
| The live shore square | `sf_shore(_bevy)`, `shore-sim.md` | Swash's CDLOD patches with our material (look plan S3a) | live shallow-water solve on the GPU, rim relaxed to an outside water |

**The rule: every place has one owner, and in the band where two owners meet both evaluate the same function of that
place.** A place is (level, current `U`, depth `d`, sea share `S`, foam). Owner order: a live shore square inside its cut,
else a network where it is wet, else the sea. Meshes never share vertices: each draws a little past its cut, over a band where
both surfaces are equal (to 5 mm), so there are no T-junctions to fix and LOD changes on either side cannot open a crack.
This is how Unreal joins its bodies (one function per place drawn by whoever covers it) and what RF-6c already decided for
network and sea; this spec adds the third water and the joins it creates.

## Reuse check and industry comparison (sources read this run)

- **Unreal Water.** All bodies render through one shared quadtree tile mesh, so "they blend seamlessly together"; LOD tiles
  morph; a priority (-8192..8191) picks the material where bodies overlap; rivers carry "River to Lake" and "River to Ocean"
  transition materials whose colours are matched by hand; two bodies' underwater volumes switch abruptly when their looks
  differ ([Water Meshing System](https://dev.epicgames.com/documentation/en-us/unreal-engine/water-meshing-system-and-surface-rendering-in-unreal-engine),
  [Water Body Actors](https://dev.epicgames.com/documentation/en-us/unreal-engine/water-body-actors-in-unreal-engine)).
  Taken: one function, one material, priority as ownership. Not taken: hand-matched transition materials (our `S` is
  computed), one camera mesh for rivers (texels coarser than a brook: RF-6 decision 1).
- **Crest.** Lakes and rivers are splines that write height and flow into the ocean's LOD data; bodies meet by matching
  heights; material overrides break where a chunk touches two bodies; waves are damped by sea-floor depth, and the docs say to
  slope the bed so deep and shallow meet without a boundary
  ([water bodies](https://crest.readthedocs.io/en/stable/user/water-bodies.html),
  [shallows](https://crest.readthedocs.io/en/stable/user/shallows-and-shorelines.html)). Taken: damping by depth, never by
  kind of water (RF-6c `D(d)`). Crest 5's shallow-water sim and how it hands back to the ocean: not read (not found).
- **Far Cry 5/6.** Simulation output stored as height and flow maps in virtual-texture tiles, drawn by one GPU quadtree with
  baked data; at the border between simulated and baked data they tried "dampening and blending the two types of data" and
  list momentum transfer as future work ([80.lv](https://80.lv/articles/developing-a-next-gen-water-rendering-solution-for-games/)).
  That is our square's rim: no shipped game documents a finished answer, so ours is built and proven here.
- **SWASH.** Boundary kinds: wavemaker, velocity or discharge, Riemann invariants, Sommerfeld radiation, sponge layers; a
  sponge should be at least three typical wavelengths wide; the weakly reflective condition lets outgoing waves leave while the
  wavemaker enters ([manual 2.6, 5.3](https://swash.sourceforge.io/online_doc/swashuse/swashuse.html)). **XBeach** feeds
  rivers as discharge sections on cell borders, positive inward
  ([manual](https://xbeach.readthedocs.io/en/stable/xbeach_manual.html)). Taken: a relaxation (sponge) zone that imposes
  the river's level and current, the same mechanism the square already uses for the sea (`shore_water.wesl:317-330`, Swash
  `water.wgsl:304-322`), so the river needs no second boundary kind. Not taken: a discharge-only inflow (it would let the
  level jump at the rim).
- **Ours, already decided.** RF-6c (`water-river-flow.md` "RF-6c: no seam anywhere"): network to sea by an apron and an
  owner channel, waves up the mouth by `K = S x B_c(U) x (1 - (1 - S)(1 - D(d)))`. The water-look comparison
  (`research/swash-vs-ours-water-look-2026-12-19.md` §4-5): one material, hole rectangles (W1), `sea_at` as the local
  swell outside the square (S3b), sim level readback into `WaterQuery` (S3c), one foam look (F1). This spec reuses both and
  builds only the network-square joins, the level and its panel.

## Today at the joins *[read]*

- **Square, inland rim.** `continuity` relaxes rim cells toward the sea only, and only where the bed lies at least 0.1 m
  under sea level (`sf_shore_bevy/src/shaders/shore_water.wesl:322-329`, `smoothstep(0.1, 0.6, P.seaLevel - C.w)`). The
  outer faces are walls (`:311-312`). A river crossing the inland rim above sea level gets no water: the river stops dead at
  the square's edge and the sim's channel is dry. A river whose bed is under sea level there gets the sea's swell forced
  onto it.
- **Square sources.** 16 `Sources` (x, z, radius, metres; velocity) pour water with momentum (`shore_water.wesl:164-185`,
  `shore_common.wesl:18`), bound with count 0.
- **Network, at the sea.** Outlets hold a level (`sf_water/src/network/mod.rs:343-347`); outlet cells get level and depth
  but no current (`network/mod.rs:578`, `grid.rs:449` `fill_outlets`). A level's drains are discs
  (`mw_exterior_bevy/src/level/land.rs:51`); there is no "the sea is the outlet" yet (RF-6c step 1).
- **Network and sea drawn.** Both, overlapping: the clipmap has no cut under a network; the network vertex is flat; chop
  0.12 on networks against 1 at sea; one reflection plane for either; under water the look is searched among
  `WaterSurface`s only; the query answers the network first, flat (RF-6c table, read 2026-12-17).
- **Square drawn.** Not yet (S3 part 2, `.sessions/swash-port.md`). The look plan puts W1 holes in our clipmap; whether they
  also cut network meshes is not written anywhere.
- **No level** has a river, a sea and a shore square together: `beach-lab.ron` (sea, shore, no water network),
  `river-lab.ron` (network, drain disc at -2 m, no sea).

## Design

### 1. The outside of the square (`sf_shore::rim`)

At load the host samples, for every cell of the square's rim band (and one cell past the edge), what water owns that place
outside the square's simulation: the network (its baked level and current, `Network::sample`), else the sea, else nothing.
Written as `RimTargets`: per cell (target level relative to sea level, `Ux`, `Uz` in the square's local frame, kind) with kind
0 = dry, 1 = sea (live: the swell `sea_at` is evaluated in the kernel as today), 2 = held water (a network). A network cell
wins over the sea where both cover it (a river's drain disc reaching into the sea). Static: networks are baked at rest; a
re-solve (a mod changed the ground) rebuilds it.

### 2. Relaxation by kind (`continuity`)

Kind 1: today's code, unchanged (bit-identical). Kind 2: the same law, `f = 1 - exp(-dt x 14 q^2)`, toward depth `level -
bed` and velocity `U`, with no sea-level gate, over its own width `shore.join.river_rim` (a river is narrow, so a wider
sponge costs nothing and swallows bores running up the river, per SWASH's sponge guidance). Kind 0: no forcing (walls,
as today). Mass enters through the relaxation, so the river's discharge flows in and the sea rim takes it out: one
mechanism for both boundaries. Swash's bucket `Sources` stay for later users (a spring inside the square).

### 3. Sea share `S` inside the square (`sf_shore::rim`)

`S` (1 = sea, 0 = river) is the colour, chop and wave weight of RF-6c. On the sim grid it is computed once at load: a
distance through cells wet at rest from the kind-1 rim cells, against the same from the kind-2 cells, `S = smoothstep` over
`water.join.reach_widths` (RF-6c's tunable, `Guess` 3) x the river's width at the rim. Outside the square the network's own `S`
(RF-6c step 1) holds; at the rim both are 0 on the river side, so they agree. A plume that moves with the water is an owner
decision (below), not built.

### 4. Drawing (one material)

The square's patches use our material (look plan S3a). Its vertex function returns the same varyings as a network vertex
(level, `U`, depth, `S`, ripple share), read from the sim's state and the `S` texture. Height inside = `mix(sim, outside,
mask) + K x chop`, `outside` = by kind: `sea_at` (S3b), the target level (kind 2), or under the bed (kind 0). So the river's
ripples (RF-3, driven by `U`), its chop (`mix(0.12, 1, S)` instead of a constant per mesh), its colour (`mix(inland, sea,
S)`) and its foam are the same functions on both sides of the inland rim. W1's hole rectangles cut every water drawn by the
material, network meshes included, with the same overlap as the clipmap: inside the square, only the square draws.

### 5. Query, swimming, floating, under water

`WaterQuery` asks the square first inside its cut (sim readback, look plan S3c), else the network, else the sea, by the same
cut as the drawing. The medium (`sf_water/src/medium.rs`), waterline and under-water look take their level from the query
and their look from `S` (RF-6c step 4). Kind `Ocean` from `S` 0.5.

### 6. Foam across the rim

The network's carried foam at the inland rim is the target of a foam relaxation in the sim's foam state (kind 2 cells); the
sim's foam leaving at the sea rim is a source of our foam field (look plan §4 rule 3). After F1 (one foam look).

### 7. Without the square

The mouth falls back to RF-6c steps 1-2 (apron, owner channel, `K` with current blocking). The level's "live shore" switch
shows both at the same mouth. That is the water session's design; this spec only places it on the test level (J8).

## Tunables (declared with unit, range, source; catalog line in `mw_devtools_bevy/src/perf/tunables.rs` `CATALOG`)

| Key | Unit | Default | Range | Source |
|---|---|---|---|---|
| `shore.join.river_rim` | m | 12 | 4..30 | Guess; SWASH manual 5.3 (sponge >= 3 wavelengths) scaled to a river's short waves |
| `shore.join.min_depth` | m | 0.02 | 0.005..0.2 | Guess; below it a network cell counts as dry for the rim |
| `water.join.reach_widths` | widths | 3 | 1..10 | RF-6c (declared there; reused, not duplicated) |

The 14 in the relaxation rate is Swash's scheme constant (`water.wgsl:304-322`): `const`, as in `shore-sim.md`.

## The test level `level-estuary` (built in J1, completed in J7, looked at once)

`bevyrrowind/base/levels/estuary-lab.ron` + its `.kit.ron`, `scenes.ron` entry `level-estuary` (next to `level-beach`,
`scenes.ron:1367`). Places (x east, z south), metres; the sea in the west at y 0, swell from the west (as `beach-lab`).

- **Land** 360 x 240 at (0, 0), plain at 4 m, `cell: 0.5`. The beach: `beach-lab`'s course profile, flatter (1:40) from
  -4 m at x -100 to the waterline at x 0 and 2 m at x 80; 17 m deep at the west edge.
- **Lake** at x 140, level about 5 m, radius 20, spring 6 m3/s in it (copy `river-lab`'s lake construction).
- **River** from the lake's outlet (x 118) to the sea: 12 m wide, about 1.2 m deep, bends once, one riffle; its course
  carves through the beach to a bed of -1.5 m at x -20. Tune so the current at x 40 is 0.5-1.5 m/s (J1 test prints it).
- **Drain:** the sea as the network's outlet: a drain disc at (-90, 0), radius 50, level 0 (until RF-6c step 1 gives `sea` as
  an outlet; then the disc goes).
- **Shore square** `shore: Some((at: (-10, 0), size: 96))`: the inland rim (x 38) crosses the river above sea level, the sea
  rim lies in 3-4 m of water; the river mouth, its bar and the beach on both sides are inside.
- **Objects:** two dynamic crates (`dynamic: Some(50.0)`) held 30 m upstream until the panel drops them; three posts in the
  mouth's shallows (solids for the sim).
- **Cameras:** `mouth` (south bank at the inland rim, low, across the river), `upstream` (by the lake, down the river to the
  sea), `sea-rim` (on the beach, along the square's sea rim), `under` (half under water at the mouth), `overview` (90 m up).
- **Panel** (kit, buttons, no keys): Live shore on / off (the S3 kit toggle); Sea calm / breeze / storm (wind 2, 12, 22 m/s
  with the swell preset); Drop crates; Seam view off / owner / sea share / current (a debug tint by def, one line on screen
  saying which is live). Hour fixed at 10, weather clear.

## Slices (tagged for the builder; one commit each; compile only through `bash bevyrrowind/tools/cargo_turn.sh`)

Prerequisites, not in this spec: S3a (patches with our material), S3b (`sea_at` outside the square), S3c (sim readback into
`WaterQuery`), W1 (hole rectangles), F1 (foam look): `swash-vs-ours-water-look-2026-12-19.md` §5. RF-6c steps 1-2: the
water session's. J1-J3 need none of them and go first.

**J1 [builder] The level.** `estuary-lab.ron`, `.kit.ron` (cameras, the switches that exist today), `scenes.ron` entry.
Test `estuary_lab_tests.rs` in `mw_exterior_bevy/src/level/` (pattern: `beach_lab_tests.rs`, `land_tests.rs`): the level
validates; the network solves to rest; discharge out = in to 5 %; the river is wet at the inland rim cells; the seaward rim is
deeper than 2.5 m; a `#[ignore = "measurement: ..."]` test prints the current and level at x 40, 0, -20. Done: tests green by
name, clippy clean on the crates touched, the scene starts (a sub-agent never launches it; give the scene name).

**J2 [builder] `RimTargets` and `S`, no GPU.** New `superfargoth/crates/sf_shore/src/rim.rs`:
`RimTargets::build(setup: &ShoreSetup, rim: f32, river_rim: f32, outside: impl Fn(Vec2) -> Outside) -> RimTargets`, `Outside
{ Dry, Sea, Held { level, current } }` (world frame in, local frame stored via `ShoreFrame::dir_to_local`), and
`sea_share(&self, bed, reach_m) -> Vec<f32>`. Tunables `shore.join.river_rim`, `shore.join.min_depth` in
`sf_shore/src/tunables.rs` + catalog line. Host: `mw_exterior_bevy/src/level/shore.rs` builds `outside` from the level's
network (`Waters`) and sea. Exact tests in `sf_shore/src/tests.rs`: a straight channel across the inland rim gives kind 2 with
the network's level and current to 1e-4; open sea gives kind 1; land kind 0; a network over the sea wins; cells inside the
band only; `S` = 1 on the sea rim, 0 on the river rim, monotone along the channel; an override of `shore.join.river_rim`
changes the band.

**J3 [builder, escalate to Opus if it fails twice] Relaxation by kind.** `sf_shore_bevy`: upload `RimTargets` (`rgba32float`,
n x n, once per build), bind it in `continuity` (`shore_water.wesl`), branch by kind as in Design 2; kind 1 path unchanged.
Uniform field `riverRim` in `WaterParams` (layout in `shore_common.wesl:3`, keep Rust and WGSL in step). GPU tests in
`sf_shore_bevy/src/gpu_tests.rs`: a tilted channel crossing the inland rim, still sea, 60 s: 10 m inside the rim depth within
3 cm and speed within 0.1 m/s of the target; discharge through a section inside within 5 % of the target; the sea-only case
bit-identical to before (existing tests unchanged); no NaN; dry cells stay dry. Measurement test (ignored): a bore sent
up the channel, reflected amplitude at the rim printed. Done: tests by name green; ledger line in `docs/ledger/water.md`.

**J4 [builder, after S3a, S3b, W1] Drawn across the inland rim.** The `SHORE` vertex path outputs the network's varyings
(`U`, depth, `S`, ripple share) from the sim state, the `S` texture and the rim target; `outside` by kind; chop weight
`mix(0.12, 1, S)` replaces the per-mesh constant where the def is on; W1's discard applies to network meshes too
(`water_material.wesl`; the water session's file: note it in the session file first). Test: Rust twin of the vertex function
(next to S3a's twin) on lines across the inland rim, calm and 22 m/s wind, 10 s: square and network surface equal to 5 mm in
the overlap, ripple share and chop weight steps under 0.05; the sea outside unchanged; shader compile log clean.

**J5 [builder, after S3c] Query and under water across the rim.** `WaterQuery` order square > network > sea by the same cut;
medium and waterline from the query, look from `S`. Test (`sf_water` query tests or `mw_exterior_bevy` level test): a
swimmer path at 1 m/s from the river into the sea through the inland and sea rims: height steps under 1 cm, current steps
under 5 cm/s, kind changes once at `S` 0.5; a floater crossing does not jump (velocity change under 0.2 m/s per step).

**J6 [builder, after F1] Foam across both rims.** Foam relaxation toward the network's carried foam on kind 2 cells; the sim's
foam at the sea rim feeds our foam field. Test: foam put upstream reaches 10 m inside the square with half its amount or
more; still water births none at the rim.

**J7 [builder] Panel, seam view, visual check.** Kit switches (Design, Panel), the `WATER_SEAM_VIEW` debug def (owner /
`S` / current tint, off by default, never in release presets), a reach test that the level loads the shore, the network
and the switches, and the entry in `bevyrrowind/docs/visual-checks/water.md` + its `visual-checks.md` line, "awaiting owner",
with the cameras and the questions below. Done: the brief prints (`owner_launch.sh --brief scene level-estuary`).

**J8 [water session or engineer] Square off = RF-6c steps 1-2 on this level** (apron, owner channel, sea as outlet). The
drain disc goes. Without J8 the "Live shore off" arm shows today's overlap: the owner is told so in the brief.

## The owner's look (one sitting, after J7; J8 if built)

Brief: a lake, its river and its mouth on a beach, live surf at the mouth. Questions: (1) From `upstream` and `mouth`, can
you see where the river ends and the surf begins? (2) In storm, do waves run up the mouth and die before the bend without a
line? (3) Swimming from the river into the sea (`under`), does anything jump at the surface or under water? (4) Do the
crates drift out to sea without a jolt? Seam view shows who draws where, if a line is seen.

## Risks

- **Two solvers disagree.** The baked network (Manning, 0.5 m cells) and Swash's friction give different steady depths; a
  step appears just inside the rim. Bound in J3 (3 cm); hidden by the draw's mask over the rim band. If larger: relax over a
  wider river rim, then (Opus) match the friction laws.
- **Bores reflect** off the inland sponge; J3 measures it. Widen `shore.join.river_rim`.
- **Plume cut at the sea rim.** The sea rim relaxes the river's current to the swell's in 6 m; foam drift stops there.
  Size the square so the plume dies inside; J6 hands the foam to our field.
- **Ownership by rectangle** fails where a network crosses the square but is not in the sim (bed above the square's
  water): kind 2 targets fill it, so the sim carries it; a spring inside the square needs a `Source` (not built; no level
  needs it).
- **Shared files.** J4 and J5 touch `sf_water_bevy` and `sf_water` (the water session's scope, stopped for the week):
  register in `.sessions/` before editing.
- **Cost** *[guess]*: one texture fetch per rim cell per substep and a few varyings; under 0.05 ms. Measured with S3's
  `perf ab` arm, not separately.

## Owner decisions (player terms)

1. **Tides?** Should the sea rise and fall over the day, pushing salt water and waves up the river mouth? Default: no (our
   sea has no tide today; a tide needs the river solved for each sea level).
2. **A visible plume?** Should a river's water stain the sea at its mouth in a cloud that drifts with the current (a little
   more cost), or blend by distance only? Default: by distance.
3. **Far mouths.** Mouths away from the player use the calm blend (waves fade going up the river, no live surf). Is that
   right, or should every mouth within sight have live surf (several shore squares, more cost)?
