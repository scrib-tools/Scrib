# 03 World scale: streaming, LOD and far field, terrain, vegetation, procedural worlds

Written 2026-11-27. General renderer features are in 01; snow, wind and water in 02; city density and interiors in 04;
tooling in 14. At 10x our test island (~1,100 km² of land, D) is already larger than the biggest maps quoted below; the
gap is rendering, content and polish at that size. Status: `built` / `partial` / `specced` / `missing`. Evidence:
`V` = seen in code this pass, `D` = docs only (all frame and bake numbers are from our ledgers, D). **Every web source
below was read as a search summary only (or through our own wiki), so all external claims are U** (not read in full).

## Top of the art

- **Cyberpunk 2077:** world streams as sectors, then nodes and entities; decompression runs on throttled lowest-priority
  jobs that no frame job waits on ([Tremblay, GDC 2024](https://media.gdcvault.com/gdc2024/Slides/GDC+slide+presentations/Tremblay_Charles_Anatomy_of_a.pdf),
  via [our survey](../wiki/industry/open-world-streaming.md), U).
- **UE5:** World Partition grids with per-grid ranges, HLOD layers, large world coordinates
  ([docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/world-partition-in-unreal-engine), U). 5.7 adds
  Nanite Foliage (distant voxels, instanced assemblies; experimental) and production-ready PCG
  ([docs](https://dev.epicgames.com/documentation/unreal-engine/nanite-foliage),
  [release](https://www.unrealengine.com/news/unreal-engine-5-7-is-now-available), U). The Witcher 4 tech demo (not a
  shipped game) shows FastGeo streaming and ray-traced dense forest at 60 fps on PS5
  ([PC Gamer](https://www.pcgamer.com/hardware/the-witcher-4s-leafy-glory-is-all-down-to-epics-nanite-foliage-and-largely-so-is-the-fact-it-can-run-ray-traced-at-60-fps-on-a-lowly-ps5), U).
- **Anvil (AC Shadows):** shipped micropolygon geometry with GPU-driven streaming, no hand-made LODs, no visible pop of
  distant landmarks ([talk listing](https://schedule.gdconf.com/session/micropolygon-rendering-in-anvil/917310),
  [Ubisoft](https://www.ubisoft.com/en-us/game/assassins-creed/news/3aw71nNlR7kZJzoCATuNtm/inside-anvil-the-technology-powering-assassins-creed-shadows), U).
- **Decima:** all nature placed on the GPU at run time from streamed, paintable 2D density maps; deterministic and
  locally stable, a few MB per km² ([van Muijden, GDC 2017](https://www.guerrilla-games.com/media/News/Files/GDC2017_VanMuijden_GPUBasedProceduralPlacementInHorizonZeroDawn.pdf), U).
- **Far Cry 4/5:** adaptive virtual texturing, about 10 texels/cm over 10 × 10 km
  ([GDC 2015](https://gdcvault.com/play/1021761/Adaptive-Virtual-Texture-Rendering-in), U); GPU-driven terrain LOD and
  culling; a Houdini pipeline regenerating biomes, terrain materials, fresh water and cliffs over 100 km² as terrain
  changed daily ([GDC 2018](https://gdcvault.com/play/1025557/Procedural-World-Generation-of-Far), U).
- **Ghost of Tsushima:** procedural GPU grass blades in large fields
  ([GDC 2021](https://gdcvault.com/play/1027214/contactUs), U).
- **Crimson Desert (BlackSpace):** about 200 km², no loading screens in exploration, hierarchical proxy loading,
  priority by movement, view and scene complexity
  ([G-CON 2026 report](https://www.digitaltoday.co.kr/en/view/128096/pearl-abyss-reveals-how-it-built-200-sq-km-open-world-for-crimson-desert),
  [community wiki](https://thegameswiki.com/crimson-desert/wiki/blackspace-engine), U).
- **GTA VI (as announced):** about twice GTA V's map, many more enterable interiors
  ([press](https://www.guru3d.com/story/gta-vi-map-will-be-twice-the-size-of-gta-v-rockstar-says/), U). RAGE unloads
  each object type at its own `lodDist` ([our survey](../wiki/industry/open-world-streaming.md), U).
- **IO:** DirectStorage GPU decompression has shipped (GDeflate); 1.4 adds Zstandard, in preview since March 2026
  ([Microsoft](https://devblogs.microsoft.com/directx/directstorage-1-4-release-adds-support-for-zstandard/), U).

## Feature table

`sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`. Size: S days, M 1-2 weeks, L 1-2 months, XL more.

### Streaming and coordinates

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Cells, rings, hysteresis, velocity and view lookahead, ms budgets, many anchors | UE5, RAGE | built | `sf/sf_world/src/scheduler.rs`, `sf_world_bevy/src/stream.rs` | V | walks still ~17-20 stutters/min (uploads, reveals) | M | ledger streaming, H1 |
| Large-world coordinates | UE5 LWC | built | `big_space`; `sf_world_bevy/src/origin.rs` (motion-vector rebase) | V | origin shift re-collects every instance (audit 29) | L | Bevy upstream |
| Door loads and teleports behind a fade, reveal gate, warm-up | all | built | `sf_world_bevy/src/{reveal,precache,resident_warm}.rs` | V | the streaming side only: no player fast travel or travel service (09) | M | map |
| Changes persist across streaming | all | built | `sf_world/src/overlay.rs` | V | growth on long saves unmeasured (D) | S | saves |
| Size-scaled draw distance | UE5, RAGE | built | `sf_world_bevy/src/spawn.rs` `size_culled_end` | V | audit rows 1 and 10 still say missing: stale | S | |
| Size-tiered loading (do not spawn what cannot be drawn) | RAGE, UE5 grids | missing | `sf_world/src/rings.rs` has 4 levels, none by size | V | near cells spawn every placement | M | audit 2 |
| Memory budgets with priority and eviction | UE pools, RAGE | partial | page-cache byte cap (`sf_world/src/reader.rs`) | V | no RAM/VRAM budget for cells or models | M | textures S4 |
| Interior prefetch by intent, within a budget | RAGE, UE5 | partial | `scheduler.rs` `door_prefetch` 24/32 m | V | every near door loads, no cap | S | ROADMAP 1.1 |
| Seamless interiors | GTA VI, Crimson Desert, KCD2 | specced | `specs/portals.md`; no portal crate | V | door fades; spike deleted | XL | Phase 4, parked |
| Compressed IO, GPU decompression | DirectStorage titles | missing | no codec in bake, world, VFS or terrain crates | V | measure whether IO or decode binds first | M | wgpu |
| World-state layers (a quest swaps a district) | UE Data Layers | missing | no layer concept (grep); only per-placement overlay | V | | M | quests, mods |

### Distance rendering

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Mesh LOD chains, dithered fades, live bias | all | built | `sf/sf_lod`, `sf_world_bevy/src/lod_live.rs` | V | | | |
| Near merging or retained instance batches | UE ISM, RAGE | built | `sf_lod/src/near.rs`, `sf/sf_scene_bevy` | V | off in generated worlds | | row "playable generated world" |
| HLOD proxies, octahedral impostors, distant light sprites | UE5, GTA V | built | `sf/sf_lod_bevy` (3 proxy levels) | V | baked worldspaces only | | same |
| GPU-only culling of statics | UE GPUScene | partial | `NoCpuCulling` opt-in (`spawn.rs`) | V | loses on stutters and lamp work today | M | H1 |
| Occlusion culling, terrain horizon culling | UE5 HZB, RAGE | partial | `OcclusionCulling` with `--prepass` (`mw/mw_exterior_bevy/src/exterior.rs`) | V | measured slower in Balmora (D); no horizon cull | M | prepass cost |
| Virtualized geometry | Nanite, Anvil | missing | no meshlet use | V | Bevy meshlets rejected: opaque, no wind | XL | Bevy |
| Far terrain shadows | all | built | `sf/sf_terrain/src/shadow.rs` (6 km) | V | reach at 10x untested | S | |
| Planet curvature, view distance at 10x | RDR2, flight-capable worlds | specced | worldgen WG-6, WG-7; no code | V | horizon is flat | M | far field |

### Terrain

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Streamed heightfield, CDLOD + clipmaps, CPU height queries | FC5, UE5 | built | `sf/sf_terrain`, `sf_terrain_bevy` | V | | | |
| Height blend, triplanar cliffs, hex tiling, normal/AO/roughness arrays | Decima, UE5 | built | `sf_terrain_bevy/src/shaders/surface.wesl` | V | terrain parallax open (1.20) | S | |
| Terrain virtual texture (cached splats, baked-in decals and roads) | Far Cry 4, UE RVT | missing | splats every pixel (audit 25) | V | terrain is a top GPU item (D) | L | |
| Rock-to-ground blending | UE RVT | missing | WISHLIST §13; first try removed on cost (D) | V | rocks sit on the ground | M | virtual texture |
| Transient deformation (trails, snow) | RDR2 | built | `sf/sf_surface_bevy/src/{deform,trail}.rs` | V | see 02 | | |
| Persistent terrain edits (craters, digging, paths) | TotK, UE5 | partial | `sf_terrain/src/edits.rs` `HeightEdits` | V | only tests write it | M | physics, saves, net |
| Caves, overhangs, terrain holes | Crimson Desert, TotK | specced | rockgen RG-5/6; no holes in `sf_terrain`, no cave code in `sf_rockgen` | V | nothing walk-in | L | collision, nav |

### Vegetation

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Grass and small plants: GPU instanced, wind, trampling | Tsushima, Horizon | partial | `sf/sf_groundcover(_bevy)`; blades default off (`tunables.rs`) | V | ~+1.4 ms in a meadow vs 0.8 budget (D) | M | GC-3e, GC-V |
| Millions of trees: no entities, mesh/impostor/canopy tiers | Nanite Foliage, Decima | partial | `sf/sf_bigworld` core; `sf_bigworld_bevy` is an empty lib + bench | V | nothing draws; bench 13.97 ms vs 2.0 budget, 2.5-3.3 expected with the fixes (D) | L | BW-3..10 (parked) |
| GPU run-time scatter from density maps | Decima | specced | BW-3 producer; today CPU scatter at load | V | load time and memory grow with world | L | above |
| Own tree generator (SpeedTree-like): species as data, meshes, LODs, wind | SpeedTree | planned | none; `bevy_procedural_tree` (Bevy 0.19) and the ez-tree port noted in `docs/roadmaps/bigworld.md` §7 | V | owner 2026-12-20: "our own speed tree solution", an entire slice | L | vegetation tiers |
| Foliage backlight and transmission | Decima, UE5 | built | `diffuse_transmission`, `mw/mw_assets/src/lib.rs:535` | V | WISHLIST §11 still lists it | | 01 |

### Procedural worlds

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Landforms: stream power erosion, DEM import, volcano, cliffs, detail filter | FC5 | built | `sf/sf_worldgen` (`stream.rs`, `lem/`, `filter.rs`, `dem.rs`, `cliffs.rs`) | V | owner looks still open (D) | | |
| Generated terrain in game: GPU tile fill + CPU twin | few | built | `sf_worldgen/src/tiles.{rs,wgsl}`, `sf_terrain_bevy/src/gpu_fill.rs` | V | | | |
| Climate, geology, lakes and rivers | FC5 | partial | `sf_worldgen` `climate*.rs`, `geology.rs`, `water.rs` | V | default water stage (WG-W1) specced; carved river beds parked (D) | L | |
| Ecological scatter: biomes, competition, rocks, clearings | Horizon, FC5, UE PCG | partial | `sf_worldgen/src/scatter*.rs`, `mw/mw_worldgen/src/flora.rs` | V | forests under density target; first load ~5 min; 200 k budget (D) | M | vegetation tiers |
| Procedural rocks, variant library | FC5 (Houdini) | partial | `sf/sf_rockgen(_bevy)` | V | not solid (RG-P5b, D); no cliff-band meshes | M | physics |
| Points of interest with reachability checks and pads | RDR2 (hand-made) | partial | `sf_worldgen` `sites.rs`, `reach.rs`, `site_pads.rs` | V | generated site list and content pending (WG-P1b..P3b, sibling repo, D) | L | quests |
| Settlements and roads | GTA, Magna Urbis | partial | readers `sf_worldgen/src/roads.rs`; generator in sibling repo | V/D | draped ribbons; towns not yet lived in | L | 04, kits |
| Interiors and dungeons for generated sites | Starfield-class kits | missing | nothing in `sites.rs` | V | | XL | kits, portals |
| Playable generated world: baked index, far field, instancing, navmesh | all shipped worlds | missing | scaffold `WorldgenPlacementStatics` (`mw_exterior_bevy/src/worldgen.rs`); no worldgen in `mw_bake` | V | one entity per placement, no far field, no baked NPC nav | XL | WG-4, nav |

## Christmas list

1. A 1,000 km² island with no loading screen: forests of single trees to a curved horizon, then dive from the sky to a
   doorway and walk in.
2. Living forests: near trees sway, bend around riders, fall to axe or fire, regrow over seasons.
3. A world recipe modders edit live: drag a mountain and rivers, biomes, roads and towns re-settle in minutes,
   deterministic from a seed so co-op players get the same ground.
4. Ground you can change: craters, snow tunnels, mud ruts, paths worn by NPC traffic, saved and replicated.
5. Caves opening from the hillside into streamed underground regions (sky, surface, depths).
6. Rocks, roots and foundations that merge into the terrain; roads and decals at no per-pixel cost.
7. A world that changes with the story: a town burns, a causeway rises, a lava flow cuts a road.
8. Flight-speed streaming (flying mounts, airships) with no pop, and map teleport in seconds.

## What's left (priority for this project)

1. **Make the generated world a real worldspace:** one bake step writing index, far field, instance tables and navmesh
   (per-tile or on demand, within the bake rule). It removes the scaffold; scale work measured before it is suspect.
2. **Walk smoothness:** upload pacing, size-tiered loading, a door-prefetch cap and memory budgets (also what a co-op
   host with 2-4 anchors needs).
3. **Vegetation tiers** (BW-3..BW-9, needs the owner's go): GPU producer, impostors, canopy, shadow proxies, trunk
   colliders; then blades on by default inside budget.
4. **Finish worldgen content:** first-load time back inside a few minutes, forest density, solid rocks, water stage,
   site placer; every rule stays adapter data so mods can ship biomes.
5. **Texture streaming S4** (see 01) before HD packs or a dense 10x world.
6. **Distance costs by measurement:** occlusion and horizon culling, GPU-only culling default; then curvature and 10x
   view distance.
7. **Terrain virtual texture**, which then pays for roads, decals and rock blending.
8. **Later:** persistent edits, caves, generated dungeons, seamless interiors, world-state layers; revisit virtualized
   geometry only when Bevy meshlets handle alpha and wind.
