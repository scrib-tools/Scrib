# Terrain

Status: agreed (2026-10-11)
Crates: `sf_terrain` (new, Bevy-free: tiles, height stack, CPU queries,
bake steps, CDLOD selection), `sf_terrain_bevy` (new: clipmap textures,
material, colliders)

<!-- agent-summary -->
> **Agent summary (2026-10-26).** Status: agreed (2026-10-11); built and in use (Morrowind exterior). Open: ROADMAP 1.8 far-field bugs; TR-3 glossy terrain (1.12). Object-terrain blending was built then removed 2026-10-20 (TB-1..3 rejected, 10-13 ms render thread).
> Crates / key types: `sf_terrain` (Bevy-free: tiles, height stack, CPU queries, bake steps, CDLOD selection), `sf_terrain_bevy` (clipmap textures, material, colliders); `TerrainSource` adapter trait.
> Decisions that matter ("Canonical technique", "Decisions made"): CDLOD selection plus toroidal geometry-clipmap height stack; base spacing stays 0.5 m; clipmap storage R32Float; height-based splatting, layer map 1 m; Solari RT proxies sized by VRAM budget per preset.
> Read next: "Data model" and "Interfaces" for tiles and queries; "Open questions" for hex tiling; world-adapter spec for Morrowind.
<!-- /agent-summary -->

## Goal

Render heightfield terrain from any source spacing as one continuous
surface out to the horizon, with ~0.5 m detail near the camera, and serve
the *same* heights to rendering, physics, navigation, foliage, and water.
This settles WISHLIST early decision 3: **terrain is a layered stack that
every consumer reads.**

Non-goals for M2 (hooks only): erosion (M7), persistent height edits (M10;
the data model is fixed now), transient deformation (M6), virtual texturing
of the splat result (M7), overhangs and caves (heightfield only; a hole mask
covers cave entrances).

## Canonical technique

- **Geometry: CDLOD** (Strugar, *Continuous Distance-Dependent Level of
  Detail for Rendering Heightmaps*, JGT 2009). A quadtree is selected by
  3D distance ranges, one shared grid patch is drawn instanced per node, and
  the vertex shader morphs between levels so there are no cracks or popping.
  It adapts to camera height, which matters for the M2 fly-over.
- **Height residency: geometry-clipmap texture stack** (Losasso & Hoppe,
  SIGGRAPH 2004; Asirvatham & Hoppe, *GPU Gems 2* ch. 2). The GPU holds L
  toroidally updated levels of N² heights centered on the camera, each level
  at double the spacing of the one before. A node at LOD k samples level k,
  or a coarser level if k isn't resident. Far Cry 5 (GDC 2018) uses the same
  split: quadtree selection over streamed height data.
- **Splatting: height-based blending** (Mishkinis, *Advanced Terrain
  Texture Splatting*, 2013). Each texel stores its top-4 layer indices and
  weights, sampled from texture arrays. Triplanar only where the slope
  needs it. Macro variation and distance-dependent UV scale fight tiling.
  Beyond the splat range, a baked macro-albedo pyramid makes far terrain a
  single fetch.
- **Upsampling: clamped Catmull-Rom** (interpolating bicubic, overshoot
  clamped to the 4×4 neighborhood's min/max, as in TAA resolves). It passes
  through the source samples and adds no ridges. Refinement steps (detail,
  erosion) stack on top, and a constraint step keeps placed objects
  grounded.

**Reuse check (2026-10-11).** The CPU core is our own code, about 2,000
lines. Nothing on crates.io fits:
- `fast_image_resize` 6.1 (MIT/Apache) has Catmull-Rom convolution and
  float crops. It has no neighborhood clamp, it resamples one contiguous
  image (our windows stitch many source tiles), and its per-CPU SIMD paths
  put bit-exact bake determinism across machines at risk. The separable
  pass we need is about 100 lines.
- `oxigeo-algorithms` 0.2 (Apache-2.0) has unclamped bicubic geospatial
  resampling.
- `martini` 0.2 builds RTIN meshes, which CDLOD doesn't use.
- `bevy_terrain` (UDLOD over chunked clipmaps) is Bevy-bound, and its last
  push was in April 2025. It's a reference for `sf_terrain_bevy`, not for
  this core.

## Data model

**Canonical tiles** (bake products, bake.md), aligned to the
world-coordinates grid:

| Level k | Tile edge | Spacing | Samples |
|---|---|---|---|
| 0 | 256 m | 0.5 m | 513² (shared borders) |
| k | 256·2^k m | 0.5·2^k m | 513² |

Level k is level k−1 sampled at even indices, so coarse lattices nest
exactly inside fine ones (needed for crack-free morphing). The pyramid goes
up until at most 2×2 tiles cover the worldspace. Not one: the grid corner
at −128 m is a tile border at every level (tiles −1 and 0 never share a
parent), so a world around the origin keeps up to four quadtree roots.

Per tile:
- **heights**: u16 with a per-tile base and step (step ≤ 2 cm). A tile whose
  range doesn't fit (more than 1.3 km) falls back to f32. The border ring
  (2,048 samples, 8 KiB) is stored as f32 in both forms, so neighbors decode
  bit-identical shared edges whatever their steps.
- **min/max** per 16×16 block, for CDLOD node bounds and culling.
- **layers** at 1 m (257²): 4 slot indices (u8, into a per-tile palette of
  global `TerrainLayer` ids) plus 3 weights, packed in two RGBA8 textures.
  Weights sum to 255, heaviest first. Coarser levels keep the dominant
  layers: each sample accumulates the 3×3 child samples around it with
  (1, 2, 1) tent weights (in integers) and keeps the top 4.
- **tint** (optional, RGB8 at 2 m): macro color the adapter supplies, for
  example source vertex colors.
- **holes** (optional): 1 bit per 0.5 m quad.

**`TerrainLayer`** (`sf_records` kind; adapters map their texture records
to it, mods patch it):
`{ albedo_height: VfsPath, normal: Option<VfsPath>, arm: Option<VfsPath>,
tiling_m: f32, triplanar: bool, displacement_m: f32, surface: RecordRef }`.
`surface` points at a surface type: footstep sounds, the deformation
material (snow, mud, ash, sand, none), and the grass rule (M6).
The bake resamples every layer into fixed-size **texture arrays**, full mips
(as built T6, textures.md §9): albedo + height BC7 sRGB, normal X/Y BC5
(Z rebuilt in the shader), AO + roughness BC5 (two independent channels:
BC5 keeps them apart where BC7 would share endpoints; one more fetch per
projection, 3 instead of 2). Edge: the host's maximum (adapter-set; Morrowind uses 2048²)
but never past the largest source, rounded up to a power of two. At load
the game drops top levels for the preset's texture cap (Low 512, Medium
1024, High 2048, Ultra none) and a 1 GiB budget for the three arrays
(`sf_terrain::LayerCap`; one eighth of the 8 GB target GPU, until per-layer
residency streams layers by use). Missing maps get conservative defaults
(`LAYER_DEFAULTS`) until PBR generation (M7). Needs BC texture
compression (every desktop GPU); without it the terrain logs an error
and draws flat default layers.

**The height stack:**

| Layer | Lifetime | Storage | Read by |
|---|---|---|---|
| 1. Base | per mod set | baked tiles (immutable) | everyone |
| 2. Persistent edits (M10) | per save | sparse 32 m bricks of f32 deltas at 0.5 m, in the save overlay | everyone |
| 3. Transient deformation (M6) | seconds | GPU ring-buffer render target around the camera | rendering, grass |
| 4. Detail displacement (M2) | static | none: computed in the vertex shader from the layers' height channels | rendering, grass |

**Detail displacement** is how terrain gets finer than the 0.5 m bake for
free. Near the camera, CDLOD adds levels below LOD 0, down to LOD -5
(0.25 m at 24 m, 0.125 m at 12 m, 6.25 cm at 6 m, 3.1 cm at 3 m, 1.6 cm at
1.5 m: `cdlod::MIN_LOD`, a capacity floor). wgpu has no tessellation shaders, so
the denser patches are the standard substitute. Their heights are a bicubic
filter of the base, plus the splat layers' height maps blended by the same
height blend the material uses. Rocks, cobbles, and ruts appear in
geometry, not only in normals. Amplitude is per layer (`TerrainLayer`), tunable
up to 0.5 m. Feet, collision and every CPU consumer follow the base ground, as
they ignore transient deformation: above ~8 cm feet visibly sink into or float
over stones.

*Triangle size (2026-12-15, owner TR-REL1 run 1: "the grid around the camera is
not fine enough").* The industry rule is a constant on-screen triangle size:
NVIDIA's tessellation guidance targets edges of about 4 px (PN-patches, 2011,
p. 9) and calls triangles under 8 px inefficient (GDC 2010 "Tessellation
Performance", slide 19). CDLOD gives it by construction: each LOD's band is
`[range(l-1), range(l)]` with spacing / range = 1/96, so its triangles span
`focal/96 .. focal/48` px (10.7-21 px at 1440p, 70 deg vertical FOV). The
old floor (LOD -2) stopped the bands at 12 m: inside it triangles grew to
~25 px at 5 m and ~64 px at 2 m. Now the bands continue to the camera: the
selection is by 3D distance, so LOD -5 only appears under a camera within
1.5 m of the ground, LOD -4 within 3 m. `terrain.detail.triangle_px`
(default 8, NVIDIA's figure) picks each frame's finest LOD from the camera's
clearance over its LOD 0 node's highest ground, the viewport height and the
FOV (`cdlod::finest_detail_lod`; the gate re-selects when it changes): the
coarsest LOD whose spacing at that clearance spans at most the target. A
target under the band size changes nothing (every level its range reaches is
drawn); one above it stops early and leaves larger triangles under the camera.
Triangles finer than the bands need a larger `lod0_range` or 64-quad patches,
a global 4x vertex cost (not done). Cost, flat ground: 544 patches / 416k
vertices with the old floor; +66 / +54k (13 %) for a standing camera (1.7 m),
+105 / +90k at 1 m (`cdlod` `measure_detail_level_cost`). Shadow views draw the
same patches without detail.

The detail weight is 1 on LOD -5..-2 (`DETAIL_FULL_LOD`) and fades across
LOD -1's morph, as before. The layer height maps' mip follows the morph
(spacing x (1 + k)), so a fully morphed edge vertex reads what its coarser
neighbour reads and detail seams stay closed at any amplitude. Strugar's
crack-free condition with the selection gate's stale camera gets worse with
finer LODs (slack against a 1.5 m range), so the gate's quantum scales with the
selection's finest LOD below LOD -2 (`CdlodSettings::gate_quantum`: 0.5 m at
LOD -2, 0.125 m at -4, 6 cm at -5): the slack's share of every range stays the
measured one and the morph-start floors (0.777 flat, 0.82 at 30 deg) hold
unchanged. Walking close over the ground re-selects every few frames
(terrain select ~0.28 ms main, perf ledger 2026-11-16); standing still skips.

CPU consumers read **base + edits**. Rendering reads all four. When edits
change, `TerrainChanged { worldspace, rect, revision }` fires, and physics
chunks, navmesh tiles, grass masks, the shoreline field, and GPU clipmap
regions rebuild that rect. Per-tile revision counters let caches check
staleness.

**Refinement chain** (bake): `upsample → [detail] → [erosion, M7] →
constrain`. Each step is a versioned function over a height grid plus
context (source surface, footprint mask, layers). Adding erosion is a new
step version, not a format change. Every refinement step counts against
the bake budget (bake.md: the whole first bake in ≤ 2 min), so erosion runs
as GPU compute. **constrain**: under the footprints of
`GROUNDED` placements (from `world.index`), the height blends back to the
source's own reference surface over 1.5 m, so objects authored on the old
surface stay grounded.

### Layer shading (2026-12-14)

How a layer is sampled at run time is a record, not part of the bake: kind `sf.terrain.layer_shading`, one record per
layer, id = the layer's record id (case ignored), `anti_tiling: hex | none`, default `hex` (`sf_terrain/src/shading.rs`).
`hex` is Mikkelsen 2022 hex tiling (up to 3 taps per projection), `none` one plain tap. Canonical: anti-tiling chosen per
terrain layer, as Unity's terrain layer types (Hex 9 samples per layer down to Simple 3;
`research/terrain-relief-industry-2026-12-14.md`). The flag rides in the layer flag word of the parameter buffer (bit 1), so
saving the file changes the ground on the next frame and no re-bake is needed. Live switches: `terrain.hex_tiling` (off = no
layer is hex) and `terrain.hex_tiling.sides` (off = side projections of triplanar layers and of the cliff rock sample plain;
the top projection keeps its layer's kind). One more needs: a line in the game's layer shading file.

**Ground relief amplitude (2026-12-14).** The same record carries `displacement_m: Some(<m>)` (optional). A layer's
amplitude, from the next frame and without a re-bake, is resolved by `sf_terrain_bevy::layer_displacement_m`: the record's
value, else the adapter's baked `TerrainLayer::displacement_m` when it declares one above 0 (the synthetic example's
0.08 / 0.05 / 0.03), else the tunable `terrain.detail.displacement_m` (default 0.05 m, range 0..0.5, Guess); `terrain.detail.enabled` (default **off**, owner 2026-12-15: opt-in until its GPU cost is benchmarked) off makes every amplitude 0 and caps the finest level at LOD -2 (12.5 cm, the pre-relief floor), so off costs what the terrain cost before. The baked field stays in the product as the adapter's
default (0 = none declared; Morrowind declares none, so its values are base-mod data). The resolved value is what the shader
reads (`P_LAYERS` slot, `common.wesl layer_displacement`) and the max over layers sets the finest nodes' bound margin
(`node_margins`), re-selected on any settings or shading change so a raised amplitude never culls ground.

**Height into the layers (bake).** `TerrainLayer::height: Option<String>` names a file whose height (R after
`LayerSource::decode(.., LayerFile::Height)`) replaces the albedo's alpha, bilinear-resampled to the albedo's size
(`LayerImage::with_height`); the layer table's mean and p90 height and the array's alpha both use it. No file: the albedo's
own alpha (255 = flat). Heights are not recentred at bake: the shader displaces by `(h - layer mean height) * amplitude`,
so the pack's neutral level is the layer's own mean. Both bake steps were bumped (`terrain.layer_table` 5, `terrain.layers` 5).
The height blend of the material reads the same channel, so a layer with a baked height also blends by it.

## Interfaces

```rust
/// Adapter side (Bevy-free). sf_terrain depends on sf_world (for
/// `WorldspaceId`, `Fingerprint`), not the reverse: adapters hand their
/// `TerrainSource` to the terrain bake directly, not through `WorldSource`.
pub trait TerrainSource: Send + Sync {
    fn tiles(&self, ws: &WorldspaceId, out: &mut dyn FnMut(SourceTileInfo));
    fn read(&self, ws: &WorldspaceId, tile: SourceTileId) -> Option<SourceTile>;
}
/// Bounds let the bake planner map canonical tiles to source tiles without reading them.
pub struct SourceTileInfo { pub id: SourceTileId, pub fingerprint: Fingerprint, pub min: WorldPos, pub max: WorldPos }
pub struct SourceTile {
    pub origin: WorldPos,             // sample (0, 0)
    pub spacing: f32,                 // meters
    pub size: UVec2,
    pub heights: Vec<f32>,            // meters; row-major, x fastest, rows step +Z
    pub surface: Triangulation,       // Bilinear | Fixed(Diagonal) | Alternating(Diagonal)
    pub layers: Option<SourceLayers>, // texels naming TerrainLayer records, on their own grid
    pub tint: Option<SourceTint>,
}

/// Runtime CPU queries (`sf_terrain`): physics, AI, foliage, water. One
/// instance per worldspace (the Bevy side keeps a map by `WorldspaceId`),
/// so hot queries skip a lookup. It owns that worldspace's `HeightEdits`.
impl TerrainHeights {
    pub fn height(&self, p: WorldPos) -> Option<f32>; // None = not resident
    pub fn normal(&self, p: WorldPos) -> Option<Vec3>;
    pub fn raycast(&self, ray: WorldRay, max: f32) -> Option<TerrainHit>; // two-sided
    pub fn sample_rect(&self, rect: WorldRect, spacing: f32, out: &mut [f32]) -> usize; // NaN + count when not resident
}
```

**Core functions** (`sf_terrain`, pure, one tile at a time; bake steps
wrap them): `SourceMosaic::new` (stitch source tiles onto one lattice),
`upsample`, `FootprintMask` + `constrain`, `downsample`, `BlockBounds`,
`EncodedHeights`, `resample_layers` / `downsample_layers`,
`resample_tint` / `downsample_tint`. Canonical tiles split quads along the
(i, j)→(i+1, j+1) diagonal (`CANONICAL_DIAGONAL`); CPU queries use it, and
colliders and the render patch must too.

Implementation rules that keep seams and caches exact:
- Every result is a function of **global sample indices** (level-0 sample
  `g` sits at `g · 0.5 − 128` m) and the inputs, computed with one formula,
  never of which tile computes it. Shared edges are bitwise equal, and
  results don't depend on thread count.
- A worldspace's source tiles share one lattice. Its phase is canonicalized
  (rounded to 0.1 mm; `WorldPos` f32 offsets carry µm noise), so a mosaic
  of any subset of the tiles (what one bake step reads) gives the same
  bits as the whole set. Where tiles overlap (shared borders), a fixed
  order decides.
- Sources finer than 0.5 m are downsampled with the same kernel stretched
  by the ratio and normalized (the usual resize prefilter), not point-sampled.
- Edit bricks own 64² samples each (no shared border), so every sample has
  exactly one delta; the delta is added before interpolation.

CPU residency: level-0 tiles within R1 (streaming.md) plus every coarse
level (small). Requests go through the streaming scheduler's budgets.

**Rendering (`sf_terrain_bevy`):**
- **Height clipmap**: 10 levels × 512², R32Float (10 MiB), from 0.5 m to
  256 m spacing. Strips are updated toroidally when the camera moves, under
  the upload budget. Normals are a matching `Rg8Snorm` clipmap (central differences one sample apart,
  filtered by the sampler).
- **Shading level (WG-LOD, 2026-11-22)**: normals, the crevice curvature and the cliff rock weight read the
  finest height level resident around the main camera, never the mesh LOD (UE Landscape and Far Cry 5 shade
  from the full height data whatever the mesh). `common.wesl` `shade_levels`: level k covers `cover`
  level-k texels of Chebyshev distance from the camera (the 256-texel half window less the 16-sample snap,
  the curvature taps' reach and 2 texels: 234, so ±117·2^k m), and cross-fades into k+1 over its outer
  `terrain.shade.blend_texels` (48, Losasso & Hoppe 2004's n/10 transition region), a function of the point
  and the camera only; the window-edge fade stays as a guard for a lagging window. Texels are 4.5-9 output
  px at 1440p/70° (the coupled path: 10.7-21 px), so no level finer than the window is wanted. Curvature is
  `s/4`·∇²h at the fixed `terrain.cliff.curvature_scale_m` (2 m), from four filtered normal taps (the
  gradient's divergence), so one feature reads alike on every level. `terrain.shade.decoupled off` = the
  old coupling (level floor(lod), morph-blended), an A/B. Cost: the curvature's 20 height loads become 4
  filtered taps (8 in the blend band); the normal stays 1 tap (2 in the band).
  A matching **layer clipmap** covers the splat range (~2 km). Beyond it,
  the macro-albedo pyramid takes over.
- **CDLOD**: a 32×32-quad patch (16 m at LOD 0), ranges double per LOD, and
  morphing covers the last 30% of each LOD's band (15% of its range; `terrain.cdlod.morph_start` 0.85, live).
  Strugar's crack-free floor: a LOD-l node reaches into range(l), so its far edge lies up to its 3D diagonal
  beyond, where l+1 must not morph yet: start(l+1) ≥ range(l) + size·√2·√(1+slope²) + 2·gate slack
  (`CdlodSettings::crack_free_morph_start`). Measured (`measure_morph_start_floor`, 2026-11-22): 0.78 on
  level ground, 0.82 at 30°, 0.875 at 45° (0.85 leaves k 0.04 there; at 60° the 3D selection itself
  leaves k ≈ 0.98 whatever the start). So 0.85 stays the default (Strugar's demo: 0.83); a morph over
  half the range needs lod0_range ≥ ~110 m or 16-quad patches (≈ 4-5× the vertices or nodes), not a
  smaller start. Selection runs on the CPU over
  the min/max pyramid (a few hundred nodes, ≤ 0.2 ms) into an instance
  buffer, with one draw for the main view. Shadow views select separately.
  GPU-driven selection comes later, if profiles ask for it.
- **Precision**: node origins are relative to the floating origin, and
  texturing uses the `WorldOrigin` phase (world-coordinates.md).
- **Material**: a custom `Material` with prepass support. It builds Bevy's
  `PbrInput` and calls Bevy's PBR lighting, so shadows, clustered lights,
  fog, and atmosphere match objects. It includes the surface-state WGSL hook
  from day one (a no-op until M6; §10 decision). Terrain draws in the depth
  prepass, where it's the main occluder for `OcclusionCulling`.
- **Far shadows** (weather/distant-shadows.md "Distant shadows", as built 2026-10-12): past the sun's cascades
  (504 m in the app, derived from the far-field handoff) the material sets Bevy's
  `PbrInput::directional_shadow_factor` to the terrain's own shadow: a horizon march over the height
  clipmap toward the shadowed light out to 700 m view distance (`shaders/far_shadow.wesl`), then the
  CPU shadow-height map `FarShadowMap` (`far_map.rs`, `sf_terrain::shadow`; 384² × 24 m, also read by
  far-field proxies and impostors). The cascade end is a dithered transition (`P_FAR`, `P_DETAIL.w` =
  highest resident height). Off: `TerrainDebug::no_far_shadows`.
- **Solari**: CDLOD's shader-morphed geometry can't enter the ray-tracing
  acceleration structure. The bake produces static **RT proxy meshes** per
  tile (2 m spacing near, coarser far) as `RaytracingMesh3d`, resident by
  ring.
- **Colliders**: heightfield per 64 m chunk (129² at 0.5 m) inside R0,
  built from base + edits on the task pool and rebuilt on `TerrainChanged`.

**Water (the parts of `bevy-aqua` that affect terrain).** Terrain exports
three things:
1. CPU `TerrainHeights`, for depth under a point (wading, buoyancy).
2. The height clipmap as bindable GPU textures, plus the origin phase.
3. Heights as a bake input for the shoreline distance field, which belongs
   to `sf_water`; `TerrainChanged` invalidates it.

`bevy-aqua` 0.1.3 (Bevy 0.19) takes one global `BedHeightMap` image (normalized
height plus origin, size, and range). That suits a small static world, not
a streamed one. If we adopt it, `sf_water` copies a camera-centered,
non-toroidal window out of the clipmap whenever the camera moves a step (a
cheap GPU copy), or we patch aqua to sample the clipmap. Its queries are GPU
readback (about one frame of latency, 256 probes per frame). That doesn't
affect terrain, but it is not the CPU water query we decided on (§10).

## Object-terrain blending (redo, owner go 2026-12-15; built, on by default; look TR-BL1 passed 2026-12-15)

Every exterior static blends into the ground where it meets it (houses, walls, ruins, rocks, cliffs, trunks, roots); not
groundcover (its own shader), not characters. Optional, live, cheap. Research: `research/terrain-blending-2026-12-14.md`
"Plan" and its `-industry-` / `-code-` siblings.

**First attempt (2026-10-12, removed 2026-10-20, DECISIONS):** a `StandardMaterial` extension that lerped the macro albedo
only, one non-batched material per part. Owner saw a darkened base (TB-1..3 rejected); +10-13 ms render thread on the
Balmora walk. Both faults are designed out below: the full ground material (layers, normal, roughness, AO) and one shared
pipeline with no extra material or batch.

**Industry comparison** (sources in the research docs):

| Family | Who | Real ground shown | Needs TAA | Here |
|---|---|---|---|---|
| (a) mesh resolves the ground material under it, lerps PBR inputs before lighting | UE RVT blend (Blend Material Attributes), bad3p/TerrainBlending (MIT), Spartan | yes | no | **chosen**: our clipmaps already hold heights and layer weights, no virtual texture |
| (b) depth/height band, terrain shows through | Community Shaders `DepthBlend.hlsl` (deferred G-buffer alpha), CryEngine soft depth | yes (CS) / edge only | yes for dither | later, optional edge only |
| (c) screen-space seam softener | WickedEngine, meshblend | no, mirrors colour | yes | no |
| (d) decal / triplanar terrain material on the mesh | HDRP projection decals | yes | no | needs a decal pass |
| (e) mesh merged into terrain | CryEngine "Integrate into Terrain" | n/a | no | authoring cost |

**Reuse check.** No Bevy crate or repo does mesh-terrain blending (research doc §3). Design ported from bad3p/TerrainBlending
(MIT; height band, ground resolve, lerp before lighting); Spartan read for the fillet idea only (read-only licence, no code).

### Design

- **Where:** the vendored `bevy_pbr` `render/pbr.wesl` fragment, after `apply_decals` and before surface weather and lighting,
  behind the shader def `TERRAIN_BLEND`: `sf_terrain_bevy::blend::apply_terrain_blend_standard(&pbr_input)`. Same shape as the
  surface-weather patch "SW" (`vendor/bevy_pbr/src/render/surface_weather.rs`): a vendored patch "TB" owns the binding
  plumbing, `sf_terrain_bevy` owns the WESL and the resources. Forward main pass only (no prepass, no deferred G-buffer).
- **Bindings once per view:** render-world component `bevy_pbr::TerrainBlendView(TerrainBlendBindings)` on the camera's
  view entity sets `MeshPipelineViewLayoutKey::TERRAIN_BLEND` (and `MeshPipelineKey::TERRAIN_BLEND`, def `TERRAIN_BLEND`);
  the mesh view bind group (group 0) then holds the terrain material's own resources at the **same binding numbers as
  `common.wesl` (100-110, 113)**: params, height, layer id, layer weight, macro + sampler, albedo-height + layer sampler,
  normal array, normal clipmap + sampler, AO-roughness. `common.wesl` declares each binding twice, `@if(TERRAIN_BLEND)`
  group 0 and `@else` the material group, so the static path calls the terrain's own functions. The terrain material's
  `specialize` strips `TERRAIN_BLEND` from its own pipelines (they keep reading group 3). Fed from the active
  `TerrainState` handles by an extract system, as `sf_surface_bevy::render::extract_view` does for SW.
- **Per static: an instance flag, no material change.** `MeshFlags::TERRAIN_BLEND` (bit 26, free) set from a marker
  component `bevy_pbr::TerrainBlendReceiver` (entity path) and, for the static scene's GPU batches, per geometry range:
  `GpuBatchedMeshRange` gains `flags`, copied into the reserved `GpuBatchGeometryRange::flags` that
  `materialize.wesl` already ORs into each instance. The shader reads `pbr_input.flags`. Materials, pipeline keys, bins and
  batches are identical with the switch on or off; the view key changes once for every mesh of the view.
- **Shader:** world height `d = y_abs - H(xz)` from the height clipmap (`height_level` + `height_bilinear`, 1-4 loads);
  skip when the flag is clear, the material is unlit or blended, the clipmap window misses xz, or past `max_distance_m`.
  Only when `d < max(band, normal_band)`: `shade_levels`, `shade_normal` and `terrain_surface` (the terrain's own function,
  so the colour cannot ring), then lerp base colour, roughness, AO (into `diffuse_occlusion`) and `N` by
  `w = 1 - smoothstep(0, band, d + noise)`, world-anchored value noise of amplitude `noise` m on the edge. The normal bends
  toward the ground normal over `normal_band` (Spartan's fillet). Derivatives are taken from the static's `wpos` in
  uniform control flow before any branch.
- **No streaks on walls (built 2026-12-15):** `terrain_surface` takes the drawn mesh's geometric normal `n_proj`. Under
  `TERRAIN_BLEND` every layer and the cliff rock go through the terrain's `sample_layer_triplanar`, projection weights from
  `n_proj` (exponent 6, axes under 0.01 dropped), detail bent around the ground normal. The terrain's own pipelines keep their
  top-down path, unchanged. Cost, texture samples per layer in band pixels only, by hex cells hit per projection: a
  face along one axis (flat top, axis-aligned wall) 1 projection x 3 textures x 1-3 cells, as before; a diagonal face 2-3
  projections. Sides are one plain tap unless `terrain.hex_tiling.sides`.
- **Thin objects (built 2026-12-15, `sf_world::terrain_blend`):** a model whose own height (its bounds' Y extent, unscaled, all parts) is
  under `terrain.blend.min_height_m` (Guess, meters) does not blend unless a rule says `blend: true`; a rule wins both ways.
  Default 0.5 m, measured on the last bake (`mw_bake` `terrain_blend_real_install`): 78 models / 6,514 placed statics stay
  out (ice layers, scum, barnacles, logs, planks), 1,081 / 112,542 blend; the smallest common rock is in the 0.5-0.75 m band.
- **Texture limit (guard not built, see "Not built"):** the app asks for the adapter's own limits (`bevy_render` `renderer/mod.rs`, priority
  Functionality). wgpu checks the pipeline layout's non-array entries per stage, not what the linked shader uses. Linked
  sampled textures (weather on): Low 41, High 47, Ultra 49, of which blending adds 8 (and 3 samplers; Metal allows 16). On an
  adapter whose limit the whole layout passes, the view must not get `TerrainBlendView`.
- **Flags (built):** static scene: `sf_scene_bevy` `map_ranges`, the model's height joined over its parts
  (`chains::join_model_heights`); entity path: `sf_world_bevy` `spawn_levels`. Both redo what is loaded when
  `sf_world_bevy::TerrainBlend` (rules + minimum height) changes.
- **Known limit:** precombined buckets (`--off scene`) never blend: several models are one mesh there.

### As built (2026-12-15) and not built

Built as designed above: the vendored patch "TB" (`vendor/patches/superfargoth-terrain-blend.diff`, README row "TB"), `blend.wesl`
and its bindings, the `terrain.blend.*` tunables (7, bound in the game's quality presets), the rules record and flags (static scene
and entity path, redone live when rules or minimum height change), the warm-up's view look, the test scene `terrain-blend` with a
panel (switch on `terrain.blend.enabled`, sliders band, normal band, noise, minimum height, distance) and check TR-BL1.
Proven: flags on the real bake's statics (`mw_exterior_bevy` `terrain_blend_reach_tests`, ignored, needs the bake); the scene's camera
(eye 1.7 m over the baked ground, the wall 6.9 m away, tree and rocks in view with the ground under their bases in sight, nothing
large between); a real render app on a GPU with a window-less device (`sf_terrain_bevy` `tests_blend_gpu.rs`: view component and key
bit follow the switch, same bind groups, slabs and batch groups with it on and off, every pipeline compiles, no wgpu error);
the shader links and validates per preset def (`sf_surface_bevy` `shader_tests`); the warm-up plans the blend bit while the switch
is on, none while off, and re-registers on a toggle (`mw_exterior_bevy` `catalog_warm::tests`; specimens resolved before a toggle are
not re-planned: the other state compiles once on its first draw).

**Not built, and limits:**

- **Limit guard for weak cards.** Blending adds 8 sampled textures and 3 samplers to the forward layout. wgpu checks the layout per
  stage, so on an adapter whose limit the whole layout does not pass, the view must not get `TerrainBlendView`; the check is not
  written. The development GPU reports 524288 textures and samplers a stage, so it cannot matter there.
- **Merged precombine buckets do not blend** (`--off scene`): several models are one mesh there, the flag is per range and the
  model's height is not defined.
- **Minimum height is the model's own, unrotated height** (the bounds' Y extent in model space). A model that is modelled lying and
  placed standing (or the reverse) is judged by the wrong side; the game's data names one such pole (under
  0.5 m) that never blends however it is placed. A rule line (`blend: true`) overrides, as it does for any model.
- **GPU cost is not measured** (no bench yet; the design's estimate is 1 height tap per flagged fragment in range and the ground's
  surface cost in band pixels only). The first attempt cost 10-13 ms render thread; this one has no extra material or batch.
- **The shader has not run on a device with weather on, the sky and the presets' defs together** (only linked and validated
  per def set, and rendered in the headless GPU test without weather).
- **Look:** TR-BL1 passed (owner 2026-12-15: "the blending works great. well done"), with weather, sky and time of day running.

### Tunables and data

`terrain.blend.enabled` (Live; player switch `TERRAIN_BLEND`, a row in the options menu; off removes the view component: stock pipelines, the A/B arm; on/off recompiles the view's
mesh pipelines once), `terrain.blend.band_m` (Guess 0.3, 0..2), `terrain.blend.normal_band_m` (Guess 0.6, 0..3),
`terrain.blend.noise_m` (Guess 0.08, 0..0.5), `terrain.blend.max_distance_m` (Guess 80, 0..500). All but `enabled` ride in a
new params slot `P_BLEND` (no recompile). Opt-out as data: record kind `sf.terrain.blend_rule` (base mod file
`records/terrain_blend.ron`): rules `{ model: "<glob>", blend: bool, order: i32 }` over the model path, lowest `order` then id first, first match wins;
without one the minimum height decides for `PlacementClass::Static`, off for every other class. Framework names no game ID; the game's file says which
models stay out. One more needs: a line in that file.

### Verification

Shader: `pbr.wesl` with and without `TERRAIN_BLEND`, per preset def set, links and validates (wesl + naga, as
`sf_surface_bevy` `shader_tests.rs`); bindings in `blend.wesl`/`common.wesl` equal the patch's constants. Headless: the
same scene's pipeline keys, material bind groups and batch sets are equal with the switch on and off; an override of each
tunable changes `P_BLEND`; a rule file line clears the flag on its model. Look: `TR-BL1` (test level: wall, rock, tree, cliff
sunk into two layers on a slope, kit panel on/off + band). Cost: 1 height tap per flagged fragment within range; the
terrain's surface cost (~30-48 taps) only in band pixels; render thread ~0. Bench after the owner's look.

## Verification

- Unit tests (`sf_terrain`):
  - upsampling passes through source samples (≤ 1 mm) and never leaves the
    4×4 neighborhood's range;
  - neighboring tiles' shared edges are bitwise equal at every level;
  - coarse samples equal fine samples at even indices;
  - under `GROUNDED` footprints the height matches the source reference
    surface within 1 cm;
  - stack composition order.
- Bake determinism: same inputs give the same tile hashes (bake.md).
- Visual: an LOD-colored view and a wireframe fly-over checked for cracks
  and popping. Screenshots from fixed cameras (summit, coast, valley) in
  raster and Solari.
- Perf (`sf_diag`, 1440p, RTX 3070-class): terrain GPU ≤ 1.5 ms including
  shadows and detail displacement; CPU selection ≤ 0.2 ms; clipmap updates ≤ 2 MiB/frame at 60 m/s.

First real content (2026-10-11, the first content pack's exterior, 1,540
source tiles at 1.83 m; RTX 4060 Laptop, 720p): cold bake 7.8 s for 376
level-0 and 179 pyramid tiles plus macro and RT proxies. At pivots of
placements under `constrain`, the baked surface matches the source's own
triangulated surface to 0.4 mm median, 3.2 cm p99; elsewhere the upsample
deviates 2.7 mm median, 9.4 cm p99. Runtime in a town: 511 patches,
selection 0.24 ms median (over the 0.2 ms target), whole update 0.27 ms;
at 60 m/s uploads stay ≤ 1.2 MB/frame, but one frame's update took 16.8 ms
(a burst of clipmap level moves right after a floating-origin shift; not
investigated yet). LOD colors and wireframe show no cracks. The splat
boundary sits where neighboring texels' weights cross, because the
fragment's height blend only mixes layers within `blend_depth`; an
adapter's `blend_radius` sets how wide the weight ramp is (the first
content pack uses ¾ texel).

## Decisions made (2026-10-11, owner's priorities: speed, visuals, bake once)

- **Base spacing stays 0.5 m.** Baking at 0.25 m would quadruple disk use
  and bake time and add no information: an upsample is only smooth
  interpolation. Detail displacement (above) puts the real near-camera
  detail in geometry at zero bake cost. Erosion (M7) may justify a finer
  base later, if it fits the bake budget.
- **Clipmap storage: R32Float.** 10 MiB of VRAM buys no quantization and
  simpler shaders.
- **Solari RT proxies: yes.** They are sized by a VRAM budget per quality
  preset; the near ring gets 2 m spacing, coarser rings less.
- **Layer map: 1 m.** Height-blended splatting and detail displacement
  carry the fine detail. Mods that need finer masks get a source path when
  one asks for it.

## Industry comparison

J9 (industry-audit.md), 2026-10-12, docs research only (`.sessions/j9rest.md`).
"Unverified" marks claims from memory of talks or docs that weren't re-read this session.

| Technique | Industry | Ours | Verdict |
|---|---|---|---|
| Geometry LOD | UE4/5 Landscape: per-component quadtree LOD with screen-size ranges, morphing between LODs (unverified detail); UE 5.2+ optional **Nanite landscape** (baked Nanite mesh, mainly for virtual shadow maps; must be rebuilt after sculpting). Unity: quadtree patches by "pixel error". Far Cry 5: GPU compute LOD selection, culling and stitching. OpenMW: quadtree chunks with LOD factor. Bethesda: near cells full-res, distant terrain as pre-generated LOD meshes per 4/8/16/32-cell block (unverified) | CDLOD over a geometry-clipmap height stack, CPU selection | **match** (CDLOD/clipmap is the standard family). Differ: CPU selection instead of FC5-style GPU; deferred until selection > budget (now 0.24 ms vs 0.2 target). Nanite landscape is n/a (Bevy meshlets rejected, far-field.md) |
| Displacement below the base spacing | UE4 hardware tessellation, removed in UE5 and replaced by Nanite tessellation/displacement (5.3+, experimental-to-beta, unverified status); FC5 "displacement geometry"; Witcher 3 tessellated terrain (unverified) | denser CDLOD patches within 64 m + layer height maps (wgpu has no tessellation) | **match** in effect. Parallax occlusion past 64 m: not used (normal maps only); acceptable at that distance |
| Distant texturing | Unity terrain "basemap" (precomposited low-res albedo past a distance); OpenMW "composite map" (distant chunks' layers pre-rendered); Far Cry 4 adaptive virtual texture (Chen 2015); UE runtime virtual texture (RVT) caching the layer blend | splat to ~2 km, baked macro-albedo pyramid beyond | **match** basemap/composite map; RVT caching is audit row 25 (P2, M7). Note: distant normals come from the normal clipmap of the finest height level resident around the camera (WG-LOD, 2026-11-22; was the mesh LOD's level), so lighting detail drops with clipmap level, never with mesh LOD. Open: the cliff rock weight is a function of the filtered normal, so coarse levels show less rock (slopes smooth out); a prefiltered slope moment per level (Toksvig / LEAN-style) is the standard fix, not built |
| Splat blending | height-based blending (Mishkinis 2013) in UE (`Height Blend` layers), Unity HDRP/URP terrain (height-based blend option), most AAA; triplanar on steep slopes | height blend, top-4 layers per texel, triplanar per layer | **match** |
| Anti-tiling | macro variation and distance UV scale (universal); **stochastic / hex tiling** (Heitz & Neyret 2018 by-example noise; Mikkelsen 2022 "Practical Real-Time Hex-Tiling", Unity Labs; UE material-node ports) | macro variation + distance UV scale + tint | **GAP (P2)**: hex tiling is cheap (3 taps per layer, or only on the nearest layers) and kills the grid pattern on large uniform layers. Open question 1 |
| **Object-terrain blending** | UE RVT "blend with meshes", CryEngine 5 terrain layer blending, Skyrim SE terrain-blending mods | ground shading on flagged statics in a height band (patch TB) | **match** (redo 2026-12-15, owner look passed; the first attempt was removed 2026-10-20) |
| Holes | UE landscape visibility mask, Unity terrain holes, Bethesda/OpenMW none (caves are meshes) | 1 bit per 0.5 m quad | **match** |
| Self-shadowing far away | UE distance field shadows / far shadows (unverified for landscape), Bethesda LOD shadows | horizon march + CPU shadow-height map (weather/distant-shadows.md) | **match** |
| Horizon/terrain occlusion of objects | common in terrain engines | none | gap already listed (audit row 16, P2) |
| Height editing at runtime | UE Landscape edit layers (editor), Ghost of Tsushima/Horizon deformation as transient render targets | height stack with edits (M10) + transient ring buffer (M6) | **match** (design) |

**Sources** (checked 2026-10-12):
- UE, Using Nanite with Landscapes: https://dev.epicgames.com/documentation/en-us/unreal-engine/using-nanite-with-landscapes-in-unreal-engine
- UE, Runtime Virtual Texturing quick start (landscape + mesh blending): https://dev.epicgames.com/documentation/en-us/unreal-engine/runtimevirtual-texturing-quick-start-in-unreal-engine
- UE, Virtual texturing: https://dev.epicgames.com/documentation/unreal-engine/virtual-texturing-in-unreal-engine
- CryEngine 5, Terrain Layer Blending into Objects (object shader blends terrain layers; per-object flag; the fetch returned only navigation, details unverified): https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/36340007
- UE RVT mesh blend in practice (World Height RVT, lerp by height above the landscape): MythicLemon "MF_RVTBlend" article; unrealcode.net "Nanite Landscape Materials" (forum-level sources)
- Moore, "Terrain Rendering in Far Cry 5", GDC 2018 (abstract: GPU LOD selection, culling, stitching; cliffs and displacement geometry): https://gdcvault.com/play/1025480/Terrain-Rendering-in-Far-Cry
- Mikkelsen, "Practical Real-Time Hex-Tiling", JCGT 11(3), 2022: https://jcgt.org/published/0011/03/05/paper.pdf
- OpenMW terrain settings (distant terrain, composite map): https://openmw.readthedocs.io/en/openmw-0.46.0/reference/modding/settings/terrain.html
- Already cited above: Strugar 2009, Losasso & Hoppe 2004, Mishkinis 2013; Chen 2015 in industry-audit.md.

## Open questions

None at the design level. Tuning numbers (CDLOD ranges, displacement
amplitude, RT proxy budget) are calibrated against the perf gates.

From J9 (2026-10-12, industry comparison above):
1. **Hex tiling (P2).** Mikkelsen 2022 hex tiling on the 1–2 nearest
   layers of each texel (or on layers flagged `anti_tile` in `TerrainLayer`),
   with the usual mip-safe gradients. Cost: 3 fetches per affected layer.
   Decide with a screenshot pair on a large uniform layer and a GPU A/B.
2. **Object-terrain blending:** redone 2026-12-15 (see "Object-terrain blending (redo...)").

## Ground shapes (2026-12-17, built headless, not baked or seen)

`sf.terrain.ground_shape` records (`sf_terrain/src/ground_shapes.rs`) cut beds into the base ground or raise dykes: a course of points (x east, y north, level, width), `side_slope`, `bowl_m`,
`max_change_m`. `terrain.tile` applies them after `constrain`; only tiles in reach get the extra key `ground_shapes`. Switch: `terrain.ground_shapes` (bake lifetime, from `sf.tunable` records).
- **Levels are absolute, the change bounded:** water needs a bed that only falls; on land a mod raised, the bed goes at most `max_change_m` deep. All raises first, then all lowers, so order never matters.
- **No height stamps here:** a stamp holds final heights (puts the old ground back under a mod) and cannot be edited by hand. The type lives in `sf_terrain`, which `sf_worldgen` already uses.
- `EncodedHeights::encode_spanning` keeps the uncut tile's step, so unchanged samples keep their bits.
