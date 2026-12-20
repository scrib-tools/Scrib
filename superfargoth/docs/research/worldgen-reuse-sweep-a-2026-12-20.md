# Worldgen reuse sweep A (pipeline generators, climate/biome, flora/rock ecology, learned worlds) - 2026-12-20

Scope: whole-pipeline generators and PCG frameworks, climate/biome fields, vegetation/rock/ground-cover placement, learned world generation. Settlements/roads/POIs are another sweep. Method: `gh search repos` by topic/updated, web search, then shallow clones into the session scratchpad (`sweep-a/`) and code reading. "Read" = cloned and code read this run; "U" = not verified beyond a search snippet. Stars/dates from `gh api` on 2026-12-20.

> **Correction (2026-12-20, after review against our code).** The brief called climate/biome a gap and flora/rock
> scatter "thin", from the 2026-11-26 suite doc. Both were built since: `sf_worldgen/src/climate*.rs` (lapse
> temperature, mapgen4-family upwind moisture sweep with rain shadow, Whittaker class table as data, region overrides)
> and scatter v2 (`scatter*.rs`: species file, Thomas clusters, layered competition, canopy light, rock processes,
> nested budgets). So davudk and ochre are cross-checks of the same family, not fills; common-procedural is a
> comparison and idea source (rockfall shadow angle, erratics, downslope size sorting, Matern-II halo), not a
> replacement. Read "What this changes" below with that in mind.

## Table

| Project | What it does | Lang | Licence | Last push | Stars | Our stage | Verdict |
|---|---|---|---|---|---|---|---|
| [true-sim/common-procedural](https://github.com/true-sim/common-procedural) (`ecology/`, `ecology-terrain/`, `water/`) | Species-envelope ecology (temperature/moisture/snow/exposure/soil/scree/riparian), layered competition, jittered candidates + Matern-II thinning, tile-streamed and seam-exact; talus/rockfall/stream/clearance/erratic rock fields with power-law sizes; ground-cover maps | Java 21 (Gradle) | MIT | 2026-11-09 | 0 | flora + rock scatter, ground cover | **feed (offline tool) + port ideas**: closest match to our thin stage |
| [davudk/procedural-world-generation](https://github.com/davudk/procedural-world-generation) | Full planet/region pipeline: plates, stream-power LEM, upwind moisture advection, orographic rain/shadow, ocean currents, 28 biome classes, hydrology, landforms; Node-runnable headless | TypeScript | MIT | 2026-11-24 | 0 | climate/biome fields | **feed**: `computeClimate(h, fixed, grid, ...)` takes a DEM and returns temp/precip/PET; `classifyBiomes` returns biome + canopy raster |
| [FORCOSS/worldgen-core](https://github.com/FORCOSS/worldgen-core) | Terrain+climate+drainage library; `cover.py` places talus, blocks, dry tufts, damp cover on a fine surface with stable IDs | Python+C++ | MIT | 2026-12-15 | 0 | rock/ground-cover scatter, tiling | **port idea** (hash-lattice, crop-stable IDs); its inputs are its own soil/fracture fields |
| [rornic/ochre](https://github.com/rornic/ochre) | Bevy 0.20 procedural wilderness: seed-drawn climate, wind-moisture + rain shadow, Whittaker `classify`, biome edges, water-closeness/exposure shifting vegetation vigour | Rust (Bevy) | MIT or Apache-2.0 | 2026-12-17 | 62 | climate, vegetation modifiers | **port idea** (voxel-bound, but same Bevy version; docs/climate.md is a readable recipe) |
| [Antonetti-Lucas/terrasylva](https://github.com/Antonetti-Lucas/terrasylva) | Python worlds: rivers, wind-fed rainfall, configurable biome table -> biome map, per-biome weights, RGBA splat map | Python | PolyForm Shield 1.0.0 (source-available) | 2026-11-26 | n/a | biome -> ground splat | **skip (ideas only)**: licence is not open |
| [princeton-vl/infinigen](https://github.com/princeton-vl/infinigen) (scatter side) | `placement_mask` = noise threshold x normal facing x surface tag x altitude; Blender-bound | Python (Blender) | BSD-3 | 2026-12-09 | 7615 | scatter | **skip for placement**: no ecology, unseeded `np.random`; idea only (domain tags land/underwater/cave) |
| [PCGEx](https://github.com/PCGEx/PCGExtendedToolkit) | 200+ Unreal PCG nodes (graphs, pathfinding, sampling) | C++ (UE) | MIT | active (UE 5.8) | U | tooling | **skip**: needs UE runtime; graph/spatial-query idea only |
| Epic PCG Biome Core/Sample, Biomecraft, PCG Layered Biomes, Agentic Biomes | UE biome layers via PCG graphs | C++/BP | Epic EULA / Fab paid (Biomecraft repo licence unseen, U) | 2026 | 31 (Layered Biomes) | scatter rules | **skip**: engine-bound, mostly paid |
| [Zirich90/bevy_arc_studio](https://github.com/Zirich90/bevy_arc_studio) | Bevy 0.20 editor: noise terrain, droplet erosion, 6-layer splat, Poisson props | Rust | MIT/Apache | 2026-12-14 | 10 | tooling | **skip**: nothing beyond what we have (read README only) |
| [callumnewlands/ForestGenerator](https://github.com/callumnewlands/ForestGenerator) | L-system trees + EcosystemSimulation.java (2022) | Java | GPL-3.0 | 2022-08-10 | 37 | flora | **skip**: old, superseded by common-procedural |
| [StaffsUniGames/pcg-forests-ecs](https://github.com/StaffsUniGames/pcg-forests-ecs) | Plant-competition forest growth in Unity ECS (CGVC 2024) | C# | LICENSE present (type unseen, U) | 2024 | U | flora | **port idea** if needed (competition by growth sim); not read |
| [omegafantasy/ControllableLandscape](https://github.com/omegafantasy/ControllableLandscape) | LLM-optional landscape layout for Chinese gardens, exports Unity JSON (MM24) | Python | Apache-2.0 | 2024-11-22 | 12 | layout | **skip**: garden-specific, 2000-line imperative `pcg.py` |
| [sunsided/fauna](https://github.com/sunsided/fauna), [bagobor/verdant](https://github.com/bagobor/verdant) | Seeded plant mesh generators in Rust/Bevy | Rust | MIT/Apache/EUPL; Apache-2.0 | 2026-12 | 0 / 9 | flora meshes (asset side, not placement) | **noted**, not read in depth |
| [ProtonScatter](https://github.com/HungryProton/scatter), Gaea (Godot), Terrain3D, SimpleXTerrain, MapMagic, Gaia-likes | Editor-time scatter/graphs inside Godot/Unity | GDScript/C#/C++ | MIT mostly (Gaea listed MIT; a mirror says AGPL, U) | varies | varies | scatter | **skip**: editor-bound, rule sets we already have |
| Meta WorldGen (arXiv 2511.16825), WorldClaw (2608.05248), Holodeck 2.0, LatticeWorld, AutoUE | LLM layout + diffusion assets -> engine scenes | - | no code found | - | - | - | **skip**: no public code found; outputs are meshes, not deterministic data |

## Depth

### 1. true-sim/common-procedural ecology (the one that changes the plan)
- Package doc: conditions from altitude/aspect, hydrology from the heightfield, snow, wind exposure, substrate -> species envelopes -> suitabilities -> competition between layers -> instances "in tiles that stream deterministically" (`ecology/.../ecology/package-info.java:2-6`).
- Species are Java records: `Envelope(temperature, moisture, snowDays, exposure, soil, scree, rock, riparian)`, `Habit(height, crown, weight, cluster, clumping, krummholz)`, Ellenberg `Indicators` (`Species.java:17-56`). The `.ecology` recipe text file selects species by `AlpineSpecies` id and sets lapse, latitude, aspect warming, meadows, weights, model paths (`EcologyRecipe.java:11-36`). So parameters are data, but a NEW species set (non-Alpine, fantasy) is Java code (`AlpineSpecies.java`, 252 lines): a port/fork cost, not a config edit.
- Placement: jittered candidate grid per layer, seeded from seed+cell, Matern type-II hard-core thinning with a halo so any tile equals any other tile covering the same area, seams exact (`Ecology.java:40-45`, `halo` at :112, region+halo at :591-611).
- Input contract is small: `EcologyTerrain.altitude(x,z)` required; `height`, `ground(x,z,fractions)`, `snowDays` default (`EcologyTerrain.java:13-36`). Hydrology analysed from heights (`TerrainAnalysis.java`, `EcologyParameters.Hydrology.DEFAULTS` :92).
- Rocks: talus below cliffs (24 deg to repose 42), rockfall to shadow angle 27.5 deg (Evans and Hungr 1993), stream boulders, clearance piles, erratics; power-law sizes sorted downslope; same hash-halo tiling (`README.md` "Rocks in the ecology", ~lines 615-690; code `rocks/RockField.java` 874 lines, `RockScatter.java` 343 lines). Plants keep off rocks via `Ecology.avoiding(Obstacles)`; woody plants excluded above 48 deg slope / under 25 cm soil (`EcologyParameters.Woody.DEFAULTS` :42).
- Output: `RockInstances`/plant instances with x,y,z, quaternion, scale, kind, variant (README rocks section) - trivially dumped to a file for our bake.
- Risks: single squashed commit, 0 stars, one author, Alpine-tuned (Lauterbrunnen), depends on sibling `common-math` repo (MIT, same org), Java toolchain in the bake machine. Tests exist (`ecology/src/test`: tile-seam, concurrency, rock field).
- Verdict: run as an offline bake tool in scrib-worldgen (a thin Java `main` implementing `EcologyTerrain` over our height/soil files, writing instances), and port the rock-field maths (shadow-angle talus, power-law sorting) into our own stage regardless. Licence MIT, so the code can also be ported to Rust directly.

### 2. davudk/procedural-world-generation climate and biomes
- `computeClimate(h, fixed, grid, params, noise, checkpoint)` consumes a DEM `h` (m) and a sea mask and returns `temp, tAmp, precip, pSummer, pet, marine, coastKm, fog` (`src/gen/climate/model.ts:73-132`). Summer and winter upwind moisture sweeps with orographic uplift, snow-out, recycling, cross-wind mixing (`model.ts:1-50`, constants documented with reasons).
- `classifyBiomes(BiomeInput)` takes the DEM plus climate plus water class and discharge, returns `biome` (28 ids, `src/shared/biomes.ts:6-35`), `canopy`, `aridity`, `snow` (`src/gen/climate/biomes.ts:31-72`).
- Seeded: noise from `ctx.rng('noise')` (`src/gen/stages/climate.ts:57`). Headless: `npm run metrics` runs the pipeline in Node (`package.json` scripts).
- Fit: a macro-scale (km cells, SWEEP_KM=2) model. Our worlds are tens to hundreds of km, so the scale matches the climate stage. Check coarse-grid handling for small maps first (U).
- Verdict: feed. Wrap `computeClimate` + `classifyBiomes` in a Node script that reads our 16-bit heightmap and writes temp/precip/biome rasters. Risk: one commit, one author, 0 stars; MIT.

### 3. FORCOSS/worldgen-core cover placement (idea source)
- `generate_cover` returns "deterministic potential placements" in a half-open window with a 2.3 m halo; IDs anchored to an absolute lattice in millimetres so crops match (`cover.py:270-286`); counter-based hash streams (`cover_seed.py:1-40`); per-kind probability = f(soil, depth, fracture, exposure, incline, wall height, moisture, wet/dry/thaw, shelter, cluster, talus) (`cover.py:64-100`); route clearance rejects placements near roads (`cover.py:253`). Output dtype with normal, radius, vigor, slope, age (`cover.py:20-50`).
- It depends on its own G3 soil/fracture fields, so it is not a drop-in; the lattice-hash and clearance pattern is worth copying. Verdict: port idea.

### 4. rornic/ochre (same Bevy 0.20)
- `docs/climate.md`: warmth = baseline + warped gradient + continentality, lapse `1/3500` per block (`worldmap/climate.rs:11`), moisture from the sea along the wind with rain shadows, Whittaker `classify(temperature, moisture)` (`climate.rs:264`), biome margins at class edges (`climate.rs:514`).
- Vegetation vigour: `tree_lie = clamp(1 + TREE_VIGOUR * vigour)` where vigour = `BANK_WETTING*water_closeness + EXPOSURE_DRYING*(0.5-exposure)*2` (`worldmap/source.rs:61-62, 1317-1318, 1339`). A cheap, general rule for banks/hollows/crests.
- Voxel-bound; the world map is a 2D raster pipeline though. Verdict: port idea; it also shows another Bevy 0.20 team solving the same stages.

### What did not pan out
- Infinigen scatter: `density.placement_mask` is noise x facing x tag x altitude, built from Blender nodes with `np.random.normal` thresholds (`src/infinigen/core/placement/density.py:55-100`), and trees use `np.random.randint` seeds (`infinigen_examples/generate_nature.py:140`). Not deterministic, no ecology.
- ControllableLandscape: a hand-written garden layout (`pcg.py` functions such as `add_pavilion`, `add_bamboos`).
- Learned worlds: WorldGen (Meta), WorldClaw, LatticeWorld, AutoUE - no code release found (HF page and web search); WorldClaw runs in Blender 5.1.1 and exports textured meshes; none yields deterministic heightfield/placement data. Terrain Diffusion is already covered.

## What this changes
1. Flora/rock scatter should stop being "rules + point processes, thin": common-procedural already has a published-literature-backed design (envelopes, layer competition, Matern-II with halo, talus/rockfall physics). Decide: run it as a bake tool, or port `Ecology` + `RockField` to Rust (MIT allows either). A short spike over a Vvardenfell-scale heightmap would settle it.
2. The climate/biome gap has a runnable MIT answer (davudk) for the macro field; ochre gives a second reference. Biome ids still need a mapping to our ground-material/splat rules (gap stays for that mapping, but the inputs now exist).
3. Neither source ships fantasy species; the species table (Java records in common-procedural, a biome table in davudk) is the content we must author as data anyway.
4. Learned/AI world generation: nothing usable for a deterministic bake. Say so and stop looking in that direction.
5. Caveat for every top candidate: 0 stars, one author, one commit, built Oct-Dec 2026. They are young, but they are MIT and their code reads well; pin by commit hash and vendor.

## Open questions / unverified
- Whether davudk's climate sweeps behave on a 30-100 km DEM (cell size floor) - needs one headless run (not done: no builds this sweep).
- common-procedural: how heavy is a 10 km x 10 km tile bake (its benchmark env `TRUESIM_BENCHMARK` exists, `ecology/build.gradle.kts`); not run.
- Not read: pcg-forests-ecs, Biomecraft repo licence, Gaea licence conflict, kosmos, proof-engine (Rust climate sim, search snippet only), DMadan54/procedural-world-generator (Rust, snippet only).
- Search coverage limit: GitHub search quota (30/min) cut the last sweep batches; Reddit/80.lv/GDC 2024-2026 were not searched separately.
