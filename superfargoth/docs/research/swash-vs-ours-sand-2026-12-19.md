# Swash sand vs our ground deformation (2026-12-19)

Question (owner 2026-12-19): can our game have Swash's sand (wetness, sand that moves easily)? Does it fit our ground
deformation, or should our ground deformation improve? This is a read-only comparison. No code was changed.

Sources. Swash is `D:/Gamedev/swash` @ 3ff9796 (MIT). Its paths are relative to `src/`. Its verified port map is
`superfargoth/docs/research/swash-port-sand-2026-12-18.md`, cited as "map §n". Our paths are from the repo root and were read in
this run. The industry rows cite pages read in this run (section 7). [I] marks an inference that was not measured.

## 0. Short answer

- **The two systems do not conflict today, because they never touch.** `level-beach`, the beach Swash will run on, has no
  streamed terrain. A level's land is its own mesh with a triangle-mesh collider
  (`bevyrrowind/crates/mw_exterior_bevy/src/level/land.rs:1-2`, `level.rs:10-11`, "no terrain" at `level.rs:123-128`). The
  shore spec samples that land once into the sand-height texture (`superfargoth/docs/specs/shore-sim.md:105`). So slice S4 can
  be ported verbatim, as specced, without touching our ground systems.
- **In the open world the two fit together rather than compete.** Our terrain spec already has the canonical height stack
  (`superfargoth/docs/specs/terrain.md:119-126`): (1) base tiles, (2) persistent edits, (3) transient deformation, (4) detail
  displacement. Layer 3 today is the snow and ash trail ring. It stamps prints that refill, draws them without changing the
  collider, and does not conserve mass. For granular ground, Swash's sand would make a much better layer 3. Layer 2
  (persistent edits) exists only as a data model: nothing writes to it, and nothing rebuilds when it changes.
- **Recommendation:** first port S4 verbatim in the level square, as already decided. Then turn Swash's solver into the
  engine's single *active ground window*: layer 3 for sand, later for mud and snow with their own laws. Large changes are
  written back to layer 2, and the colliders and navmesh follow layer 2. Details and slices are in sections 5 and 6.

## 1. Height change: digging and moving sand

| | Swash | Ours |
|---|---|---|
| Model | A mass-conserving GPU heightfield: 2048² cells of 3.5 cm over 72 m (map §0, §1.3). Water moves sand by bed load (Meyer-Peter-Mueller, `sim/sand/common.wgsl:128-141`). Slopes slide at an angle of repose; strength depends on moisture, and the wet repose is 0.31-0.675 (map §2 "Law constants"). Sand packs, and under moving water it recovers toward the undisturbed beach (900 s, map §1.4). In Swash's words, "every flux ... evaluated identically on both sides, so sand is neither made nor lost". The one exception is packing under a body that presses down (`sim/sand/grid.wgsl:7-9`, `:128`). | The snow and ash trail ring: 1024² texels of 6.25 cm over 64 m, toroidal around the camera (`superfargoth/crates/sf_surface/src/trail.rs:5-11`, `:39-41`). Oriented ellipse stamps combine with Min for the depression and Max for a fixed lip profile taken from RotTR (`trail.rs:12-14`). Prints refill only while snow or ash falls (`trail.rs:17-19`, `REFILL` 6.0 at `:54`), and their depth is capped at the cover depth. It does not conserve mass: the lip is a fixed shape, not the displaced volume. A mass-conserving berm, "S2", is planned (`superfargoth/docs/specs/surface-weather.md` "Lip (G)"). |
| Tools | A queue of up to 16 hand operations per step: dig, pour, smooth, press, groove, foot-left/right, rill (`sim/sand/Tools.ts:7-11`). Dig and pour take a volume (`Tools.ts:92-97`, `law.ts`). | No tools. The persistent edits, `HeightEdits`, are 32 m bricks of f32 deltas at 0.5 m (`superfargoth/crates/sf_terrain/src/edits.rs:1-8`, `set_brick` at `:109`). The code says "only the data model for now (no gameplay edits until M10)" (`edits.rs:3`). |
| Cost control | The grid is split into 16x16 tiles. A tile sleeps unless water, a body, a tool or a change wakes it, and only awake tiles are dispatched, by indirect dispatch (map §1.2 steps 4-6). | The ring pass runs only when it has work (surface-weather.md, S1 "Merge"). |

**Swash is far better for any granular ground.** Ours is the console-era method for snow prints (Arkham Origins, RotTR:
surface-weather.md industry table). It does what it was built for, prints that refill in falling snow, but it cannot dig, pile,
slump or wash away. Swash is a full granular heightfield model. It is an angle-of-repose relaxation, the sandpile cellular
automaton, combined with sediment transport by water. It runs on the GPU and lets quiet tiles sleep. A Swash footprint
conserves mass, so the sand pushed out of the print rises around it. Our planned S2 berm only approximates that.

## 2. Wetness and swash marks

| | Swash | Ours |
|---|---|---|
| State | Each sand cell holds moisture, film (mirror), ripple amplitude and packing (the `state` texture, rgba16float, map §0). A ground-water table on a 512² grid diffuses, relaxes toward a resting level that rises inland, gains water from the sea above and loses it by seepage (map §1.7, `sim/sand/ground.wgsl:44-96`). | Each climate holds one `wet` and one `puddle` value; snow and ash are stored per 32 m cell (`superfargoth/crates/sf_surface/src/lib.rs:3-5`). Only rain drives them. Shelter maps gate them per pixel (surface-weather.md "GPU resources"). |
| Laws | Sand under water wets in about 0.1 s (`grid.wgsl:1017-1023`). Free water drains with a time constant of about 3 s, then the sand dries slowly. Water rises by capillarity below the rest band, and retention follows van Genuchten (map §2). On the swash the film lasts 2.3-3.3 s, longer where ground water seeps (map §2 "Film"). | The Lagarde wet model: darkening weighted by porosity, a lower roughness, and the normal flattened toward the macro normal (surface-weather.md "Design rules" 1). |
| Swash marks | The marks come out of the state itself: the damp band, film patches, ripples wiped by the backwash, packing loosened by water (map §2 "Swash marks"). | None on the ground. The shore draws an analytic swash band in the water only (`superfargoth/crates/sf_water/src/shore.rs:40-50`; `swash_edge` is re-exported at `sf_water/src/lib.rs:88`). |

**Swash is better where water reaches the sand; ours is better for weather.** The two answer different questions, so they
can be combined. Swash's moisture is a local field per texel, driven by water bodies. Ours is a regional value driven by rain.
The clean seam is generic: the surface layer's `wet` input becomes `max(climate wet x exposure, local moisture field)`. Any
local water system can write that field: the shore sim first, rivers and overflowing puddles later. Swash's film maps onto our
puddle shading (flat normal, F0 0.02), and its moisture maps onto our Lagarde darkening. Inside the sand window, Swash's own
sand BRDF (section 3) replaces the Lagarde model, which suits any porous surface but is not specific to sand.

## 3. Sand material look

- **Swash** has a dedicated sand BRDF (map §3; `shaders/sand.wgsl:559`, `:391-420`, `materials/sand.wgsl:167-213`):
  - six grain, detail, noise and ripple maps, baked on the GPU at start-up and never stored;
  - a Hapke-style moist albedo, `sand_moistAlbedo`;
  - film coverage that stays soft below one pixel;
  - wind and wave ripples;
  - near-field sun-shadow and enclosure marches.

  It depends on Swash's sky, shadow cascades, caustics and frame uniforms (map §3 "Dependencies"). Shore-sim.md decision 4
  replaces those with ours.
- **Ours** draws the terrain's splat layers (`TerrainLayer`: BC7 texture arrays, height-blended, with per-layer detail
  displacement up to 0.5 m; terrain.md:96-118, 128-138), with the surface-weather layers on top. It is generic: it handles
  any material, it streams, and displaced ground already writes the motion vectors DLSS needs (surface-weather.md "Motion
  vectors").
- **Which is better:** Swash for sand seen close up, because grain, moisture, film and ripples are what make it read as
  sand. Ours for every other material and for distance. At the seam, Swash fades into the far ground with `domain_mask`
  (shore-sim.md:138). Beyond the window, our sand `TerrainLayer` must match Swash's dry albedo (`sand_DRY`,
  `shaders/sand.wgsl:42`) and its tiling, or the edge will show. In the long run, Swash's moist albedo and film are worth
  moving into our terrain material for every porous layer. That would be a generic upgrade of the wet model, not a sand-only
  case.

## 4. Interaction with the water solver, with characters, and scale

**Water.** Swash couples sand and water both ways, one frame apart: the water uses the sand height as its bed and receives
seepage, and the sand reads the water's depth and flow (map §1.1, §1.7). Our shore solver S1b samples a static bed from the
level's land at load (`superfargoth/crates/sf_shore/src/solids.rs:67`, shore-sim.md:105). It binds `seepage` as a 1x1 zero
texture "until S4" (shore-sim.md:95). That seam was left on purpose, and S4 plugs the sand height in as the bed. Our open sea
(`sf_water`) is analytic over a baked shore field and has no moving bed. It is compatible, and nothing there needs to change.

**Characters and bodies.**
- *Swash:*
  - Footprints are tool operations that conserve mass (`FOOT`, `sim/sand/shapes.wgsl:40`, `:173`).
  - Rigid bodies are rasterised top-down into the `solids` texture (map §1.3). Its four channels are the top, the resting
    top, the *negated bottom of moving bodies*, and the lowest point (`sim/SolidMap.ts:33`).
  - Sand never stays above a body's underside: it is pushed to the neighbouring cells (`grid.wgsl:11-12`).
  - Physics has **no sand collider**. CPU point probes are read back 2-3 frames late, and each body extrapolates the value
    and its gradient (`physics/Ground.ts:1-5`, `:218`).
- *Ours:*
  - Characters stand on rapier heightfield chunks, one set per R0 cell
    (`superfargoth/crates/sf_physics_bevy/src/stream.rs:22`). The chunks are built at `:1139` from resident heights (`:1171`),
    with the spacing set by a tunable (`sf_physics_bevy/src/lib.rs:99-101`). In a level, they stand on its triangle mesh
    instead.
  - CPU height queries read base + persistent edits and never layer 3 (`superfargoth/crates/sf_terrain/src/query.rs:1-8`).
  - Foot IK takes `GroundSample`s from the controller (`superfargoth/crates/sf_controller_bevy/src/lib.rs:1034`,
    `sf_anim_graph/src/instance.rs:147`).
  - Trails come from foot-down stamps plus the S1 deformer capture: an orthographic depth view *from below* of whole legs,
    bodies and held items (`superfargoth/crates/sf_surface/src/deform.rs:5-10`).
  - Feet look sunk in snow because the collider stays on the ground and the snow is drawn as raised geometry
    (surface-weather.md "Trails").
- **A match worth keeping:** our deformer capture is the same data as Swash's moving-body underside channel (`solids.b`):
  a depth taken from below of whatever presses into the ground. One capture can feed both systems. Actors outside the
  capture can still drive Swash's foot operation from our existing `TrailStamp` stream
  (`bevyrrowind/crates/mw_exterior_bevy/src/trails.rs`).
- **The gap:** a hole dug 40 cm deep in Swash's field is invisible to our collider, our foot IK and our navmesh.
  - Shallow prints, under about 8 cm, can stay render-only. That is the limit terrain.md:135-137 already accepts for detail
    displacement.
  - Deeper changes need the collider to follow, and nothing in our code rebuilds physics after an edit. `TerrainEdited` only
    resets every height clipmap window (`superfargoth/crates/sf_terrain_bevy/src/lib.rs:1762-1765`). Physics chunks are built
    only when tiles become resident. Nothing in `sf_nav*` reads `TerrainChanged`. Terrain.md:174-178 designed all three; none
    is built.

**Scale.**
- **Swash** simulates one fixed square. At 2048 cells, the sand alone takes about 155 MB of textures: the height and state
  ping-pong pairs, hidden, ground, origin and seepage [I, sizes x formats from map §1.3 and §3]. The optional 4096² detail
  field adds about 90 MB and the baked sand maps about 100 MB [I]. At 1024 cells, Swash's "low" quality, it takes a quarter
  of that.
- **Ours** streams 256 m tiles at 0.5 m, with CDLOD reaching 1.6 cm vertex spacing near the camera (terrain.md:128-131).
- **Consequence:** 3.5 cm cells over a 1 km² beach would be 800 M cells. Swash's sand can only ever be a **local window**
  on our terrain, never the terrain itself.

## 5. Compatible as is? The clean way in

**As is:** compatible in the level square (S4 as specced), but not in the open world. Swash assumes a fixed square, an
original height it can always recover toward, and its own patch mesh. It has no streaming, no saving and no collider.

**Option A: Swash sand as a local high-resolution layer over our terrain, only where a shore square is placed.** This is
what S4 builds. It is the cheapest option and exact to Swash. The downsides:
- sand is alive only on placed beaches, and digging into an inland dune does nothing;
- the trail ring and the sand sim are two separate deformation systems side by side.

**Option B (recommended): one engine-wide deformable-ground system, with Swash's solver as its core.** Terrain.md's layer
3 becomes an *active ground window*. The window follows the camera, snaps to the world grid and wraps toroidally, using the
trail ring's addressing (`trail.rs:5-8`). It runs Swash's solver over base + layer 2, on texels whose
`TerrainLayer.surface` is deformable (terrain.md:102 already lists snow, mud, ash and sand). A placed shore square is the
same window pinned to the shore and coupled to the shore water. It needs:
- *Materials as data.* Swash's law constants (repose, cohesion, retention, drying, recovery) become a `GroundMaterial`
  record per surface type, with sand using Swash's numbers verbatim. Snow and mud get their own rows later. The snow ring
  stays until a snow row passes the owner's look. Its refill from snowfall then becomes "falling snow adds height".
- *Window scroll.* Rows entering the window start from base + edits (Swash's `bake/init`, map §1.2 "Reset"). Rows leaving it
  hand their significant changes to layer 2. Swash already does this one level down: it banks evicted detail tiles
  (`DetailField.ts` save/restore, map §1.2 step 8).
- *Write-back to layer 2 (saving).* When a tile falls asleep with |sim - base| above a threshold, it writes its delta,
  filtered to 0.5 m, into `HeightEdits`, which is saved (terrain.md:123). Fine detail such as prints and ripples is not
  saved, just as trails are not saved today (surface-weather.md "Persistence").
- *Collider and navmesh follow layer 2, plus a near collider for the window.* Dirty awake tiles are read back with Swash's
  2-3 frame latency into a rapier heightfield patch at about 0.125-0.25 m around the player. This happens only where a
  change exceeds the render-only threshold. It also builds the `TerrainChanged` consumers terrain.md designed: a physics
  chunk rebuild of the changed rectangle, a navmesh tile rebuild, a groundcover tile refresh, and a clipmap region upload
  in place of a full reset.
- *Rendering.* Our CDLOD terrain reads the window's height as a displacement layer, exactly as it reads raised snow today
  (`superfargoth/crates/sf_terrain_bevy/src/shaders/common.wesl:525-549`, `surface_raise_at`). Shadows, motion vectors and LOD
  then stay on one path. Swash's own sand patches (shore-sim.md S3) remain for the verbatim level port. They are retired once
  the terrain path draws the same field.
- *Net-ready.* A GPU float simulation does not give bit-identical results across GPU vendors, so the sim is local
  presentation (net.md rule 3, like trails). Player actions (dig, pour) travel as commands; Swash's tool operation is
  already a small struct (`Tools.ts:104-108`). Every peer runs them on its own sim. The host's layer-2 write-back is
  authoritative and is resent, like `SurfaceSave` (surface-weather.md "Persistence and co-op").

**What it replaces or upgrades in our code:**
- Trail ring stamps, lip and refill: replaced by the solver for sand and mud, and later for snow.
- Deformer capture: reused as `solids.b`.
- Foot stamps: reused as `FOOT` operations.
- Kick-up: reused, with its strength taken from moisture (dry sand puffs, wet sand does not).
- Wet layer: gains the local moisture input.
- `HeightEdits`: gets its first writer.
- `TerrainChanged` consumers: built.

## 6. Plan in slices (one deliverable each)

| # | Deliverable | Port |
|---|---|---|
| S4a | Sand solver in the level square: bake/init/fill/soak/seep/scan/list/evolve, water-only terms, frozen-stone logic; bed and seepage plugged into the shore water | verbatim (map §1.6) |
| S4b | Swash sand material on Swash's patches, with sky, sun and shadows from ours; owner look | verbatim maths, adapted bindings |
| S4c | Our actors press the sand: deformer capture into `solids.b`, `TrailStamp` into `FOOT` operations | adapted (seam) |
| G1 | `GroundMaterial` records; Swash's law constants as the sand row, tunables declared | verbatim numbers, as data |
| G2 | Window scroll over sf_terrain (start from base + edits, eviction), on a synthetic dune level | adapted |
| G3 | CDLOD terrain draws the window height (main pass, prepass, motion vectors); Swash's patches retired | adapted |
| G4 | Local moisture field fed into the surface wet layer (generic input) | new seam |
| G5 | Write-back to `HeightEdits` + `TerrainChanged` consumers (physics rectangle, navmesh tile, groundcover, clipmap region) | ours, terrain.md M10 |
| G6 | Near-window collider from readback for deep changes; foot IK on it | ours, after the probe idea in Swash's `Ground.ts` |
| G7 | Tools (dig, pour, smooth) as replicated commands; ask the owner first (shore-sim.md S10) | verbatim operations |
| G8 | Mud row, then snow row of `GroundMaterial`; snow ring retired if the look passes | research slice first |

S4a-c stay inside the decided verbatim port. G1-G8 are a new lane and need the owner's go before G1. S4c needs the S1
deformer capture to be running in the level, so check that it does before starting S4c.

## 7. Industry comparison

Source strength: **read** means the page was opened in this run. **Snippet** means only a search-result summary was seen,
which is weak evidence; verify before relying on it.

| Reference | Technique | Physics follows? | Persistence | Source |
|---|---|---|---|---|
| Unreal Engine 5 Landscape | Edit layers in the editor. At runtime, `UpdateHeightfieldRegion(X1,Y1,X2,Y2)` rebuilds a sub-rectangle of the Chaos heightfield collider (but not its physical material) | yes, by region | up to the game | read: dev.epicgames.com `ULandscapeHeightfieldCollisionComponent/UpdateHeightfieldRegion`; Chaos `FHeightField::EditHeights` snippet |
| Valheim | Each hoe or pickaxe strike creates a `TerrainModifier`. Height and paint deltas are stored per zone (`TerrainComp`) over the generated base. A rebuild re-applies every modifier in range, which is slow; the BetterTerrain mod bakes them into a saved heightmap instead | yes (collider rebuilt per zone; a community patch bakes it on a worker thread) | per zone, in the save | read: github.com/74oshua/BetterTerrain README; snippets: Valheim Community Patch, TerrainMistile (thunderstore) |
| Spintires / MudRunner / SnowRunner | A vertex grid displaced by a height map, plus a mud layer. Wheels dig holes that increase resistance. SnowRunner adds snow depth, viscosity and a painted wetness mask | yes (wheel-terrain forces approximated from the mud layer) | per map session | snippets: 80.lv "MudRunner: porting a successful title to console"; Epic Store SnowRunner article |
| Arkham Origins, RotTR (the model for our snow ring) | Orthographic depth capture from below into a height render target, refilled over time. RotTR clamps it to the snow depth | no (render only) | refill only | our spec's sources (surface-weather.md industry table), not re-read in this run |
| RDR2 snow | No Rockstar talk found. A public recreation uses an orthographic depth pass from below, then compute blur and normals; render only | unknown | unknown | read: pappaniels.github.io 2025-01-23 "Snow Deformation" (a fan recreation, not Rockstar's) |
| Journey (GDC 2013, Edwards) | Sand *rendering*: diffuse contrast, normals, glitter, ripples. Nothing found on simulation | n/a | n/a | read: alanzucconi.com Journey sand shader series; the GDC Vault talk requires a login |
| Horizon Zero Dawn Remastered (Decima) | Adds deformable snow and sand. No published technique found | unknown | unknown | snippet: gamebanshee |
| Su et al., SIGGRAPH Asia 2023, "Real-time Height-field Simulation of Sand and Water Mixtures" | GPU heightfield sand coupled with water, with fine detail embedded on a coarse height field. This is the published family Swash belongs to | n/a (research) | n/a | snippet: par.nsf.gov/servlets/purl/10493926 |
| Leach (UCT, WSCG), "GPU-based LOD for large-scale granular terrain" | A particle granular simulation around dynamic objects, a heightfield elsewhere, rendered with geometry clipmaps | yes, locally | n/a | snippet: pubs.cs.uct.ac.za eprint 943 |

**What this shows.** For ground that players change *and* stand on, shipped games (UE, Valheim) store sparse deltas over an
immutable base, save them per region, and rebuild the collider for each changed rectangle. That is exactly terrain.md's
layer 2 and its `TerrainChanged` consumers, which are designed but not built. For prints, the shipped pattern is a
render-only capture ring, which is what we have. No shipped game we could source runs a mass-conserving granular solver as
its ground. Here Swash is ahead of shipped practice, closest to the research line (Su et al. 2023) and to MudRunner's mud
that wheels dig into. We found no published example of a shipped high-resolution sim window nested in a coarse streamed
terrain; Leach's particle window is the nearest. One gap belongs in `industry-audit.md`: rebuilding the runtime collider
after terrain edits (UE and Valheim do it; we do not).

## 8. Decisions only the owner can make (in player terms)

1. **Is digging part of gameplay, or only part of the look?** Gameplay means a player can dig a hole and stand in it, bury
   something, or build a wall the sea washes against; the collider, saves and co-op then follow. Look-only means hands and
   feet mark the sand, but the ground you walk on stays where it was.
2. **Do changes stay?** One option: after you leave and come back, or reload, big changes (holes, mounds) stay until the sea
   or rain smooths them, and small marks are gone. The other: everything heals back, as on Swash's beach (900 s under moving
   water).
3. **Where is the ground alive?** Only on beaches with simulated surf, or on all sand near the player (deserts, riverbanks)?
   And later, should mud and snow get the same feel?
4. **What can move it?** Only feet and bodies, or also hands, tools (spade, pail), spells and explosions?
