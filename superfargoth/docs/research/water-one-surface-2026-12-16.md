# One surface fed by data vs one mesh per body (research notes, 2026-12-16)

Adds to [water-joins-2026-12-16.md](water-joins-2026-12-16.md) (not repeated). Every claim has a source opened in this run; "Inference" is my own reasoning; "Not found" is a gap. Clones live in the session scratchpad `water-src/{crest,waterways,aqua}`.

## 1. The two architectures

**A. One surface, bodies written into fields (UE Water, Crest, bevy-aqua; Unity HDRP partly).**
**B. One mesh per body, joins matched by hand (Waterways, CryEngine River Tool, Skyrim cells, our current renderer).**

## 2. Crest (MIT, commit 03cad683) - read in source
- Fields: per-LOD texture arrays. Sea-floor depth array holds `.x` terrain height and `.y` "sea level offset" (the water's height above the ocean's centre plane): `Shaders/OceanHelpersNew.hlsl:125-139` (`SampleSeaDepth`: `waterDepth = _OceanCenterPosWorld.y - terrainHeight + seaLevelOffset`). Water depth is therefore per point, from one level per XZ.
- A lake at another altitude: `AnimWavesSetHeightToGeometry.shader:60-72` writes `height = worldPos.y - _OceanCenterPosWorld.y - seaLevelOffset` into the displacement texture with `Blend Off` (the input sets, not adds). Docs: lake at another altitude = spline with RegisterHeightInput covering more than the lake, so LOD effects at distance are less visible; waterfalls are not described; bordering bodies and the ocean work poorly with material override; override applies to whole chunks. https://crest.readthedocs.io/en/4.23.0/user/water-bodies.html
- Resolution and distance: default 7 LODs, 384 texels per LOD (`Scripts/OceanRenderer.cs:248-256`), LOD scale doubles per level (`:422-423`, `CalcGridSize = CalcLodScale / LodDataResolution`), ocean scale clamped 8..256 (`:240-243`) and changes with viewer altitude. Data exists only near the camera: a narrow far river is simply not represented (inference from the clipmap design).
- Clip: `Shaders/Ocean.shader:474-509` samples a clip-surface LOD array and `clip()`s the fragment; `:610` clips by sea depth.
- CPU queries: GPU compute plus `AsyncGPUReadback` (`Scripts/Collision/QueryBase.cs:36,46-47,202`), query count capped by a setting (`:51,223-225`): latency of frames, not instant.
- Earlier doc already has: flow only advects normal maps and foam, waves attenuate by depth only, inputs combine with `Blend One One` / `Blend Off`.
- Failure (Crest docs): chunks overlapping two bodies cannot take two material overrides.

## 3. Unreal Water (public docs only)
- All bodies share one mesh and "blend seamlessly together"; mesh = quadtree traversed each frame, tiles morph between LODs, spline defines where tiles are drawn; river-to-lake and river-to-ocean use transitional materials, colours matched by hand; underwater post process has a "hard transition as the camera moves between the two post processing volumes"; each body has a hard size limit. https://dev.epicgames.com/documentation/en-us/unreal-engine/water-meshing-system-and-surface-rendering-in-unreal-engine
- Info texture: public API pages show a per-WaterZone velocity/height texture with a max size setting (`MaxWaterVelocityAndHeightTextureSize`), a force-update CVar; community says render targets for flow, velocity, height. Exact channel packing: **not found** in public docs. https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/WaterEditor/UWaterEditorSettings (via search result summary)
- 2048 zone resolution caused render-target memory spikes (user report): https://forums.unrealengine.com/t/rt-memory-spike-when-water-bodies-markforrebuild-due-to-viewfamily-extent-resize/2683716
- The "Inside Unreal: Water System Deep Dive" thread has no transcript; nothing on joins. https://forums.unrealengine.com/t/inside-unreal-water-system-deep-dive/155934.md
- River/lake seams are user-reported (see earlier doc).

## 4. bevy-aqua (MIT OR Apache-2.0, https://github.com/sayhisam1/bevy-aqua, commit 98d755f; Bevy 0.19; one-commit history, "AI disclosure" in README - treat as young)
The closest thing to our target, in Bevy:
- `crates/bevy-aqua-core/src/fields.rs:1-9`: "The camera-centred ring tiles are the only water mesh. Each texel resolves which body owns the point: layer 0 stores surface level (r) and one-based body slot (g); layer 1 stores per-texel river sample (xy current, z signed bank margin, w channel half-width)". Format Rgba16Float, 2 layers (`:24-26`), max 16 bodies (`:21`), CPU bake only when the body set changes (`:56-60`, `AmortizedBake`).
- Level is filtered, ownership is not: slot ids are categorical, "interpolating slots 0 and 2 invents body 1" (`cascade/common.wgsl:424`, test `fields.rs:91-103`). So a drop between two levels is a hard edge by design.
- README (lines ~200-235): one horizontal level per body; tilted water rejected; per-body optics override; moving a body rebakes shoreline fields; `WaveSurface::valid` false where no body owns the point; queries by GPU readback, ~1 frame latency, 256 probes/frame; river queries use an analytic path.
- Not found: any treatment of blending between two bodies' waves or looks at a join (ownership is binary per texel).

## 5. Other readable source
- Waterways (Godot, MIT, `Arnklit/Waterways` commit cd2e2193): architecture B. Rivers are separate meshes; `addons/waterways/water_system_manager.gd:102-130` bakes all rivers into one "system map" (flow RG, height B, resolution `2^(bake_resolution+7)`) used for CPU queries and buoyancy (`:151-189`), not for drawing. Queries outside the map return a global `minimum_water_level`. Joins between rivers: none in code I read.
- Skyrim: seams reported are between adjacent water types per cell and between near and distant LOD water; fixes are record conflicts (xEdit). Sources: https://forums.nexusmods.com/topic/9209583-weird-seam-with-water-in-custom-worldspace and search summaries. Architecture B with per-cell water type.
- CryEngine docs (search summary): River Tool is 2D, no waterfalls, slopes hard; ocean and water volumes separate. https://www.cryengine.com/docs/static/engines/cryengine-3/categories/1114113/pages/1048840
- GTA V `water.xml` quads (height, calming/wave quads): format details **not confirmed**; only modder forum posts found.

## 6. Games and talks
- Horizon Forbidden West (Malan, SIGGRAPH 2022, PDF opened, https://www.advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf, notes lines 25-45, 350-440): hybrid, Houdini sims of localized areas baked and instanced; rivers/lakes use animated 2D regions baked as volumes, "triangle density wasn't high enough", so river deformations are flat; foam in vertex colour cannot show features smaller than a triangle. Nothing on how river meets lake or sea: **not found**.
- An 80.lv profile of a UE-based water system (https://80.lv/articles/developing-a-next-gen-water-rendering-solution-for-games/): shallow-water solve on a 2D height grid; results stored as height and flow maps in tile-based virtual textures, runtime data written into the same pool; "pre-computed and runtime data currently meet through dampening and blending at the border", not yet seamless; ~2 ms with water on most of the screen. This is data-driven single surface with a tiled field and admits the join between two data sources is its open problem.
- Far Cry 5: talk exists; 80.lv summary and the deck (too large to open, 10 MB limit) give no join detail; only: sloped river water broke planar reflections. **Slides not read.**
- Planet Coaster 2 (https://gamedeveloper.com/programming/deep-dive-crafting-detailed-and-dynamic-water-in-planet-coaster-2): shallow-water sim on grid textures for pools; no body joins.
- Not found: RDR2, Witcher 3, Ghost of Tsushima, BotW/TotK, Frostbite, Assassin's Creed (Odyssey/Valhalla) river-lake systems.

## 7. Physics at joins (additions to the earlier doc)
Earlier doc already covers waves against current. Real-time sources for a flow field spanning both bodies: Peytavie et al. 2019 (river network from slope and drainage, blend-flow tree of procedural flow primitives; https://www.cs.purdue.edu/homes/bbenes/papers/Peytavie19CGF.pdf, search summary only, not read); the 80.lv shallow-water above. A potential-flow or diffusion continuation of the current into a lake: **no shipped source found**; our RF-1 streamfunction and the spec's RF-6 `U` blur are my/our inference.

## 8. Failure modes by architecture
| | A: one surface + fields | B: meshes per body |
|---|---|---|
| Seams | at ownership borders (binary ownership: bevy-aqua; "dampening and blending at the border": 80.lv); Crest chunk-level overrides | everywhere two meshes meet (UE user reports, Skyrim threads) |
| Narrow rivers | field texel must be finer than river width; Crest only near camera; HFW "not enough triangles" | ribbon resolution is free |
| Stacked / overhanging water | one level per XZ in Crest and bevy-aqua (inference: Crest stores one offset per texel); needs a second layer or a mesh | free |
| Drops, waterfalls | not in the field; every system uses a separate effect (HFW instanced regions, CryEngine none, Crest undocumented) | same |
| Motion vectors | one surface function gives consistent vectors (our `surface_at`); two meshes need both | per-mesh |
| CPU queries | GPU readback with latency (Crest, bevy-aqua) or a CPU twin of the field | CPU spline/mesh query (Waterways map for rivers) |
| Memory/cost | RT size grows with extent (UE report); rebake on change | per-mesh draws |
| Underwater | UE: hard step between volumes | same |
