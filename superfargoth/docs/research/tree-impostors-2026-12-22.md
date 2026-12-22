# Tree impostors from CPU-filled slots: code study and design (2026-12-22)

Made before the near trees were built; nothing here was run, figures marked "est." are arithmetic. **S1 is built**
(`sf_bigworld_bevy` `near.rs`, `tiles.rs`, `upload.rs`, `view.rs`); S2 and S3 too (`impostor.rs`, `blocks.rs`, `far_trees.rs`; S3 keeps only active clusters in the pool, spec "As built"). Since then: `TreeTiles<T>` holds the
tiles for any tier, `SlotUploads` writes batches only (S2 adds a storage buffer target), `rank(seed)` does not exist yet,
`MainPassHeights` is in `view.rs`.

Paths under superfargoth/: V=vendor/bevy_pbr/src, L=crates/sf_lod_bevy/src, B=crates/sf_bigworld_bevy, C=crates/sf_bigworld/src. "Est." = my arithmetic.

## Two findings that change the plan
1. **T1 must reach `end_px`, not `switch_px`.** Terrain takes over by `keep(d,start,end)`, start=3 px, end=1.5 px (B/src/canopy.rs:112, C/canopy_math.rs:7). High, 8 m crown: 2.2 km -> 4.4 km. At 400/ha: 0.61 M trees to 2.2 km, but **2.4 M resident / 1.4 M kept** to 4.4 km (est.). `Bands::fades` and `ring_radii` (C/bands.rs, C/ring.rs:169) end T1 at 3 px: do not use them for the far side.
2. **One 64 B slot per T1 tree does not hold.** 2.4 M slots = 155 MB + ~144 B/slot materialize tail (spec figure), ~5 ms bookkeeping (1.3 + 0.8 ns/slot, ledger), and slots are render-space, so each origin shift (GRID_CELL 256 m, sf_coords/src/lib.rs:23; ~every 4 s at 60 m/s) rewrites all of it in ONE frame (sf_scene_bevy/src/shift.rs, "Not spread over frames"). => **T1: one slot per cluster of 128 cards; trees are 16 B `PackedInstance` in a storage buffer.**

## Answers
**1. Slots.** `GpuMeshInstance` 64 B: 3 rows world_from_local, is_active @48, tag @52, pad (V/gpu_instance_batch/mod.rs, struct `GpuMeshInstance`). No previous transform: `previous_input_index = MAX` (V/render/mesh.rs:715), so previous = current + `view.origin_rebase` (V/render/mesh_preprocess.wesl:276-288): statics get zero motion for free, moving slots get none. Bounds: per mesh, or per range, from `Mesh::get_aabb`, then transformed by the slot matrix (materialize.wesl:63-91). Spawn: `GpuBatchedMesh3d{mesh,max_capacity,ranges:vec![]}` + `MeshMaterial3d<M>`, never `Mesh3d`/`NoCpuCulling` (both warn). Growing copies the old contents into a new buffer (`resize`). Inactive slot = materialize + one early return per view (mesh_preprocess.wesl:213). Layers: `RenderLayers` on the batch entity. Shadows: `NotShadowCaster` honoured (`add_gpu_batched_meshes_to_light_visibility`).
 **Copy groundcover**: `render.rs:24-85` (byte runs, waits for the reservation, order kept) + `pool.rs` `SlotPool` (block allocator). forest_ceiling fills once; sf_scene's is per slot and table-bound.
**2. Material.** `ImpostorMaterial` cannot be used: radius/yaw/layer come from the vertex attribute `ATTRIBUTE_IMPOSTOR` (L/materials.rs:106-110, impostor_common.wesl:27-32,112-113,151), and one material holds one far-field set. New `TreeImpostorMaterial`. Shader access: `mesh_functions::get_world_from_local(instance_index)`, `get_tag(instance_index)` (V/render/mesh_functions.wesl:164).
 Reusable pure code in L/shaders/impostor_common.wesl: rotate_y, octa_encode/decode, frame_dir, frame_basis, frame_uv (47-106), frame choice (126-150), sample/blend (163-189). The last two read module bindings (`params`, atlases), so split the pure part into `octa.wesl` first. Selection: octa grid cell -> 3 corners of its triangle, barycentric weights, flat per card; blend is alpha-weighted.
 Prepass: `@invariant` position, no `frag_depth`; motion = impostor_prepass.wesl:85-92 verbatim. Main: `depth_equal_main_pass(descriptor, key.mesh_key)` in `specialize` (L/depth_equal.rs), no discard under `DEPTH_EQUAL_MAIN`.
**3. Capture.** `sf_lod::impostor::capture(&CaptureMesh, center, radius, &ImpostorSettings, shade)` (sf_lod/src/impostor.rs:84): CPU raster, two RGBA8 images with full mips (sRGB albedo+coverage; model normal+depth). Default 8x8 frames of 32 px, 2x2 supersampling. Cost not measured: print it in an ignored test. Arrays: `atlas_array` (L/runtime.rs:627, private; 15 lines): mips of each layer concatenated, `D2Array` view, `Rgba8UnormSrgb` / `Rgba8Unorm`.
 **Use 16 frames x 64 px = 1024**: frames stay texel-aligned to mip 6; 80 px only to mip 4, then neighbours bleed. Set `lod_max_clamp` 5. 11 MB per species. One `AsyncComputeTaskPool` task per species; spawn T1 when all are in.
**4. Fade.** Slots carry range index 0xffff = none (`flags = u16::MAX` in extract), so no `VisibilityRange` per slot; `visibility_range_dither` compiles only under its def (V/render/pbr_functions.wesl:83): copy its 4x4 map (62-67) and test (96-100). `tag` is free. Fade needs no CPU level: compute from distance in the vertex stage.
 **T0 has no dither (recommended first):** T1 dithers in UNDER the mesh over [m(1-b), m], m = mesh_end_m x scale; the mesh is cut at m on the CPU. No hole (as the far field's lead bands), T0 stays plain opaque `StandardMaterial`. Price: a possible small pop at 80 px.
 If the owner sees it: `ExtendedMaterial<StandardMaterial, TreeFade>` with fragment + prepass_fragment. Trap: an Opaque depth-only prepass has NO fragment stage (V/prepass/mod.rs:647-652), so the prepass would keep depth the main pass discards = holes. It then needs `AlphaMode::Mask` (MAY_DISCARD) + `depth_equal_main_pass` in the extension's `specialize`.
**5. Update strategy** (High, 400/ha, 60 m/s; est.)
 | | GPU memory | bookkeeping | writes/s | origin shift (one frame) |
 |---|---|---|---|---|
 | (a) CPU compacts bands, 1.4 M slots | 90 MB + 200 | ~3 ms | tens of MB | 90 MB |
 | (b) all trees as slots, shader collapses | 155 + 350 | ~5 ms | 1.4 MB | 155 MB |
 | **(c) clusters** | 41 MB + ~5 | ~0.05 ms | 0.4 MB | 1.4 MB |
 (c): ~1,020 tiles x ~2,620 trees x 16 B; 21 clusters per tile. ~8.4 tiles/s enter.
 **Trees of a tile are sorted by rank**, so its first `ceil(keep(nearest distance) x count / 128)` clusters are active and the rest `is_active=0`: far thinning removes vertices too, for one 64 B write when the number changes. Shader does the exact per-tree `rank < keep(d)`. Cost: cluster bounds = whole tile (256 m), coarse frustum culling only near the camera.
 **T0**: one batch per species, list rebuilt from the near tiles' decoded trees when the camera moved > 1 m, the origin moved or the view scale changed: ~10 k tests, <= 2 k slots, one 125 KB run (<= 7.5 MB/s), then zero the shrunk tail.
 Precision: x,z 4 mm, y range/65535 (packed). Slot translation = tile centre - `TerrainOrigin` in f64, then f32. Previous frame: Q1.
 Vertex load est. 350 k cards in view x 2 passes. ms unknown: needs the real GPU. Relief: raise `aggregate.end_px`.
**6. Hooks.** Copy `update` in B/src/canopy.rs:323-380: `TerrainCamera` query, `TerrainOrigin.0.offset(at.translation()).to_f64()`, `MainPassHeights` (192-203, DLSS height; make it `pub(crate)`), `ViewScale::new`. Order: PostUpdate, after `TransformSystems::Propagate` and `TerrainSystems::Origin`. start/end = `CanopySettings::change_over_m(forest.crown_m(), view)`: the SAME two numbers as slot S_CROWN (B/src/slots.rs), mean crown, not per species or scale. Distance = 3D from the camera, as canopy.wesl:74.
 `CanopyForest` has source + `CanopySpecies{dims,albedo,rho}`, no mesh. Enough for a stand-in: derive trunk + crown from dims, crown colour = albedo, so T0, T1 and T2 agree. Real meshes later as an optional field.
 `LevelTiles` (mw_exterior_bevy/src/level/terrain.rs:45) has ground only, no trees; no `CanopyForest` is inserted in the game. A level needs a forest block in its .ron -> `CanopyForest`.
**7. Traps**
 - GL, or missing indirect features -> `PreprocessingOnly`: batches draw nothing, one warning (`prepare_gpu_batched_mesh_reservations`). Also any camera with `NoIndirectDrawing`.
 - `specialize` sets `vertex.buffers` for prepass too; a missing attribute = no pipeline. The mesh must keep `POSITION` (bounds).
 - With depth-equal, a missing or late prepass pipeline = invisible (L/depth_equal.rs head).
 - `load_shader_library!` for impostor_common runs only in `FarFieldPlugin::build` (L/lib.rs:235): importing without that plugin fails.
 - Bounds must include crown and height: unpadded tile boxes make edge trees vanish.
 - `vertex_index` includes the allocator's base: put the card number in an attribute.
 - `ShaderBuffer` changed through `Assets` re-uploads all of it: write partially with `RenderQueue` into `GpuShaderBuffer`. (COPY_DST by default, vendor/bevy_render/src/storage.rs:103).
 - Freed blocks: write inactive slots before the block is reused.
 - `Hemi` atlas clamps views from below to the horizon.
 - Alpha averages in high mips, cutoff 0.5 thins far crowns: cutoff is a tunable.
 - Lamps: add `NotLampShadowCaster` (sf_world_bevy/src/casters.rs:46) to T0.
**8. Tests on a device.** B/src/tests_gpu.rs:55-96: DefaultPlugins without window/winit/pipelining, `synchronous_pipeline_compilation`, `RenderErrorHandler` panics, Rgba16Float target 128², `Readback`; settle loop 104-136; pipeline scan by def 144-154. `probe_albedo` is terrain-only: give the T1 material an `unlit` debug flag, set `StandardMaterial::unlit` for T0. First assert `GpuPreprocessingSupport::is_culling_supported()`; sf_terrain_bevy/src/tests_blend_gpu.rs already draws a batch this way. That lavapipe passes was not checked.

## Slice plan
Dependencies: `sf_lod` (Bevy-free), `sf_lod_bevy`, `bevy_pbr`, `bevy_mesh`, `bevy_light`, `bevy_material`, `bevy_reflect`, `bytemuck`. No cycle: only mw_exterior_bevy and mw_devtools_bevy depend on sf_lod_bevy, nothing on sf_bigworld_bevy. Price: sf_world_bevy + sf_model_bevy join this crate's build path (the game links them anyway). Lighter: `sf_lod` only, duplicating ~85 lines; I prefer reuse. Then hakari + `bevy_variants.sh`.

**S1: T0.** C/`stand_in.rs`: `struct StandInMesh{positions,normals,colors,indices}`, `fn stand_in(&CanopySpecies)->StandInMesh` (8-side trunk + ~80-tri ellipsoid). C/`rank.rs`: `fn rank(seed:u16)->f32` in (0,1) (mixed hash, not raw seed). B/`near.rs`: `NearTreesPlugin`, `NearTreesSettings{mesh,impostor,..}`, tunables `bigworld.mesh.enabled`, `bigworld.impostor.enabled` = false (despawn when off); `NearTiles` (Ring + tasks -> `Arc<Vec<Instance>>`); `fn mesh_slots(tiles,eye,origin,bands,out:&mut [Vec<GpuMeshInstance>])`. B/`upload.rs`: groundcover's `Write{target,offset,bytes}`, target = batch or storage buffer.
 Tests: slot set = brute force after a random flight; origin shift keeps world positions; off = no entity; GPU: trunk and crown pixels where expected.
**S2: capture + material, one fixed block.** L: split `octa.wesl`, add `ImpostorShaderPlugin`, make `atlas_array` pub. B/`impostor.rs`: `fn capture_species(&CanopySpecies,&ImpostorSettings)->ImpostorAtlas`; `TreeImpostorMaterial{params,species(storage),albedo,normal_depth,trees:Handle<ShaderBuffer>,depth_equal}`; `fn cluster_mesh()->Mesh` (128 cards; POSITION = cube corners ±1 for bounds, UV_0 = corner, UV_1.x = card).
 ```
 vertex: tag = block<<8 | cluster; i = tag.block*BLOCK + 1 + cluster*128 + card
   header = trees[block*BLOCK] (y_min, y_range relative to the box centre, count)
   centre = slot translation; p = centre + unpack(trees[i]); d = distance(camera, p)
   if index>=count || rank>=canopy_keep(d,start,end) || d<m*(1-b) -> all corners at one point
   level = -round(16*(1-saturate((d-m*(1-b))/(m*b)))); card + frames as impostor_vertex
 prepass fragment: dither(level); alpha<cutoff discard; normal, motion
 main fragment: (unless DEPTH_EQUAL_MAIN: same tests); PbrInput as impostor.wesl:74-96
 ```
 Tests: twin of unpack/rank/keep/octa on a device; naga over all defs; GPU: mean albedo = species albedo within ~8 %, coverage against T0 at the same place; pipelines have `DEPTH_EQUAL_MAIN`.
**S3: T1 tiles.** B/`far_trees.rs`: `fn pack_block(key,tile_m,&mut Vec<Instance>)->Vec<[u32;4]>` (sort by rank, header), `fn clusters_active(count,keep)->u32`, block pool (`impostor.max_tiles`, overflow counted, farthest dropped), nearest first, `upload.tiles_per_frame`. Batch: `NotShadowCaster`.
 Tests: after a random flight every tree with `rank < keep(d)` lies in an active cluster (brute force); kept share = `keep` within noise; bytes per frame bounded; GPU: a T0/T1/T2 strip with no hole at both change-overs.
Later: trimmed hull (4-8 corners per species in `params`), T0 shadow LOD, opaque T1 shadow proxy, `TreeFade`.
**Before S3: correct the spec** ("T1 to ~2.2 km", slot memory, `impostor.max_instances`).
