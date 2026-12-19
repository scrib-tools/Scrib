# Swash vs ours: stones, rocks and flora (S7, S8), 2026-12-19

Owner 2026-12-19: compare both before porting, take the best. Swash = `D:/Gamedev/swash` at `3ff9796` (MIT); Swash map:
`swash-port-sand-2026-12-18.md` §6-7. Read only, no build. V = read this session; U = not checked.

## 1. Licences (V)

- Swash code: MIT, (c) 2026 Zicore (`LICENSE`). `CREDITS.md:3`: its code, shaders, sounds and icons are MIT.
- Rocks, shells, driftwood: Poly Haven scans, **CC0**, reshaped and baked in Blender (`CREDITS.md:7-17`). Pebbles,
  scallop/cockle/snail shells and `detail.ktx2` are procedural from Swash's own pipeline, so MIT (`CREDITS.md:19`).
- Flora: grown by TreeGen Studio, MIT (`CREDITS.md:25`; repo `samg-coder/ProcThreeTree` licence MIT per the GitHub
  API). Its leaf and bark maps are **painted in code** (`src/nature/texture.js` `paintNature`), not photographs. The
  photographs in its repo are only links to a plant site (`src/studies/broadleaf-photos.js`). `src/bark.js` U.
  Fern = Poly Haven `fern_02`, CC0 (`CREDITS.md:26`).
- So every shipped asset is MIT or CC0, which fits GPL-3.0-or-later. Each one needs a `THIRD_PARTY_NOTICES.md` entry
  (provenance rule), with the Poly Haven names from `CREDITS.md:13-17`.

## 2. Rock meshes and materials

**Swash.** 27 glbs of scanned rocks (`rocks/`), each with nodes `lod0, lod1, lod2, low, hull`. `low` is a closed
coarse mesh used for the solids map; `hull` has at most 64 points and is used for physics. The writer quantises
(position 14 bit, normal 10 bit, uv 14 bit) and meshopt-compresses with method `QUANTIZE`, which uses no filters
(`tools/assets/lib/glb.mjs:29-35`). Maps: albedo BC7 sRGB, **object-space** normal (BC7 unorm, no tangents,
`rock.wgsl:8`), surface (AO, roughness, height, crust), and a shared detail map. KTX2 files are Zstd-supercompressed.
The shader adds grain, a wet band, algae and a warm tint that pulls grey scans toward the sand
(`rock.wgsl:149-205`, `rockMaterial.ts:13,24-40`). `manifest.json` carries mass properties, scale ranges and the
mean albedo.

**Ours.** `sf_rockgen`: rocks built from a signed distance field and meshed with surface nets. Variants and the
LOD chain are baked, the collision is a convex hull from the lowest LOD (`rockgen.md:126-163`). The material is
world-space triplanar using our pack textures, with no UVs (`rockgen.md:206-218`). It is drawn by `RockSpawner`
through streamed placements (`rockgen.md:310-340`, `sf_rockgen_bevy/src/spawner.rs:66`).

**Which is better.** They do different jobs. Shipped engines use scanned assets for the near, hero rocks
(Megascans in UE, U) and procedural placement for volume. Our generator covers the 10x world (about 1.66 M rocks,
`rockgen.md:318`), which no hand-made library can. Swash's scans look better at arm's length on a beach. Its wet
and algae look belongs to the shore, and we have nothing like it. **Take both**: the Swash scans become a content
pack of beach rocks. Its wet band and algae become a shared WESL module that our `RockMaterial` can include later.

**Blockers in our pipeline (V):**
- The glTF crate refuses the files. `gltf-json 1.4.1` supports neither `KHR_mesh_quantization` nor
  `EXT_meshopt_compression` (`extensions/mod.rs:65-73`). Any unknown `extensionsRequired` fails validation
  (`root.rs:160-169`), and its own test pins `KHR_mesh_quantization` as `Unsupported` (`root.rs:489-500`).
  `bevy_gltf` has the same gap (`bake-mesh-cook.md:52-54`). The `meshopt` crate 0.6.2 is already in the tree and
  has `decode_vertex_buffer` and `decode_index_buffer` (`encoding.rs:27,78`). Decoding is therefore a small
  importer change in `sf_model/src/gltf_import.rs`. Every modder's gltfpack output needs it too, so it is engine
  work, not a Swash case.
- The texture cook skips supercompressed KTX2 (`sf_texture/src/rewrap.rs:335-336`) and texture arrays (`:344-345`).
  `ruzstd 0.9.1` is already in `Cargo.lock:8021`. Bevy has `zstd_rust` (`workspace-hack/Cargo.toml:35`), but every
  texture goes through our cook, so the cook should decode Zstd and rewrap the BC7 blocks without re-encoding them.
- Object-space normals need no new role. `Packed` (BC7 unorm, all channels alike, `textures.md:63-80`) stores them
  exactly as Swash does. The shader normalises them.

## 3. How rocks are placed

**Swash.** `world/layout.ts`: 19 boulders placed by hand, 6 near stones, up to 44 `loose()` stones from a seeded
random generator along a shore curve, small groups at the boulders' feet, and one heavy stone (`:36-134`). Each
`Placement` has `size, yaw, tilt, sink, fixed`. `Scenery.placeScenery` sinks each rock so that the `sink` share of
its height sits below the lowest ground under its hull (`Scenery.ts:49-100`). It reads the sand height back from
the GPU.

**Ours.** A level's `placed` entries are content records the host resolves. They hold only `id, at, yaw`
(`sf_level/src/lib.rs:341-349`) and go into the streamed placements (`mw_exterior_bevy/src/level.rs:287-288`).
`Land.rocks` are height bumps, not meshes (`land.rs:72-81`). Worldgen places rocks with `RockPlacement`, which
carries the size and a sink share (`rockgen.md:316-320`).

**Better.** Swash's layout is TypeScript code, which our rules forbid for content. Our level data has no scale,
tilt, sink or loose-scatter. **Neat way in:** add generic optional `scale`, `tilt`, `sink` and `fixed` fields to
`Placed`, plus a level `scatter:` block (count, seed, size bands, a band along the shore line, groups around named
placements). The hand-placed rocks become `placed:` lines in `beach-lab.ron`. The sink rule runs on the CPU against
`Land::ground`, the bed the shore already uses (`shore-sim.md:249`), so it is deterministic and can be tested
headless.

## 4. Rocks as solids in the shore water

**Swash.** `SolidMap` rasterises every body's `low` mesh from above: tops of resting bodies and negated bottoms of
moving ones. A second map holds the fixed bodies, baked once (`SolidMap.ts:15-27,44`). Water forces:
`physics/waterForces.ts` handles buoyancy by clipping the hull polyhedron, drag with front and back coefficients,
skin friction, a log profile near the bed, and wetting (`wetting.ts:15-24`).

**Ours.** `sf_shore::SolidMap::raster` ports the static half but walks only `level.objects` greybox primitives
(`sf_shore/src/solids.rs:76-98`). The river solver has its own mesh solids (`sf_water/src/solids.rs:59-63`, a
winding-number test). Buoyancy is UE-style spherical pontoons for boats (`sf_water/src/buoyancy.rs:1-9`). Physics
cooks the shape with authored collision first (`sf_physics/src/cook.rs:1-19`, `fit_authored` `:229`, chosen by the
rules in `steps.rs:126-127`).

**Better.** For rocks that tumble in the surf, Swash's polyhedral buoyancy and near-bed drag are the right model:
pontoons are built for hulls. Our body cook is better than reading `manifest.json` for mass, because it already
computes mass and inertia from the hull. **Neat way in:** one list of world-space solid meshes (level objects plus
the `low` mesh of each placed model) feeds both rasters. A body rule names the authored hull node (`hull`). The
water forces are ported into `sf_shore` as a second force model next to the pontoons, not as a replacement.

## 5. Flora: meshes, format, wind

**Swash.** `tools/assets/flora.mjs` grows 7 kinds with TreeGen (palms, tamanu, sea hibiscus, sea grape, screw pine,
creeper) plus the fern, each with 4 LODs (`:61-67`). It writes one `flora.bin.zst` (6 words per vertex: packed
position, sway weight, normal, uv, tint, and per-leaf wind values: weight, phase, flexibility, span;
`flora.wgsl:5-14`). The leaf maps are one BC7 array with a layer per plant, and the mips keep the covered share
(`flora.mjs:14-21`). The wind is hierarchical: the whole plant sways, gusts cross the wood, and each leaf flutters
(`plant.wgsl:10-16`). Its renderer is its own instanced pipeline with a dithered LOD fade and an octahedral impostor
as the last level (`Flora.ts:3-5,70`).

**Ours.** Groundcover covers ground plants only. Trees are excluded (`groundcover.md:29-31`). Mesh species are drawn
through `GpuBatchedMesh3d` with wind in an `ExtendedMaterial` (`groundcover.md:110-120`). Trees are statics, and the
far field uses `sf_lod` octahedral impostors (`big-world-rendering.md:27-29`). **No tree sways in the wind.**
`sf_wind` is read only by groundcover, surface and weather (grep). `sf_wind/src/lib.rs:1-5` promises trees but has
no tree consumer.

**Better.** Swash's per-vertex wind data is the standard approach (SpeedTree, UE Pivot Painter, U), and we lack it.
Our LOD, impostor and batching paths already exist. Porting `Flora.ts`/`Impostors.ts` would duplicate them as a
second renderer. **Neat way in:** keep `flora.bin.zst` and `manifest.json` as shipped content. A new importer turns
them into `sf_model` models; a file-format reader is allowed in Rust. The leaf layers go through the cook (after
array split). Port the `plant.wgsl` wind as a WESL module in `sf_wind_bevy`, used by an `ExtendedMaterial` on
models that carry wind data.

## 6. Flora placement

**Swash.** Flora exists only in the lagoon scene (`lagoon.ts:13-14,155`). The beach scene has none (0 hits in
`beach.ts`). `lagoonFlora.ts:1-29` throws darts kind by kind, tallest first. Each kind has a gap, a layer
(canopy or ground), a function of how much it likes a spot by depth into the wood and distance from the water, a
lean toward the water, and a scale. That is a light form of competition. Its fields are baked from the scene
(`types.ts:65-68,91-98`).

**Ours.** `worldgen-scatter.md:35-41` specifies the canonical technique: a marked cluster process with competition
where the bigger crown wins, then lower layers by the light left. Groundcover species already have a distance-to-water
range (`groundcover.md:74-86`).

**Better.** Ours is better founded at world scale, but Swash's "likes" functions are TypeScript closures. **Neat way
in:** kinds become records. Each kind's preferences become data curves over the shore distance and the wood depth.
Placement runs through the worldgen-scatter competition pass if it is built (WG-E2 status U). If not, port the dart
thrower generically into the level scatter of §3. The creeper and the fern become groundcover mesh species.

## 7. Plan for a builder (each slice: one deliverable, its named tests, the owner's look where visible)

| Slice | Files | Done when |
|---|---|---|
| S7a glTF meshopt + quantisation | `sf_model/src/gltf_import.rs` | Before validation, remove only the two extensions it decodes from `extensionsRequired`. Decode the views with `meshopt` (no filters; a filtered file gets a clear error). Dequantise normalised ints. Test: a cube encoded in the test round-trips within the quantisation step. Optional test on `pebbles.glb` when the Swash path exists. Importer `version` bumped. |
| S7b KTX2 Zstd + arrays in the cook | `sf_texture/src/rewrap.rs` | Zstd levels decoded with `ruzstd`. A layer is chosen by data and rewrapped without re-encoding. Test: a Zstd BC7 KTX2 made in the test rewraps to the same blocks. |
| S7c Rock content pack | new mod folder (assets as-is, `CREDITS` copy), records with model, maps (albedo = Color, normal and surface = Packed), grain class, tint, scale range; body rule for the `hull` node, `LodPolicy::Drop` for `lod1/lod2/low/hull` render nodes | Every rock bakes (`mesh.cook`, `texture.cook`, `body.cook`). Test over the records: all 27 resolve. "One more needs: a file". |
| S7d Placement | `sf_level` `Placed` (+`scale`, `tilt`, `sink`, `fixed`) and a `scatter:` block; `beach-lab.ron` gets Swash's `BIG`/`NEAR`/`HEAVY` as data | Headless: the sink share of each rock's `low` mesh lies under `Land::ground` (within tolerance); the same seed gives the same stones. |
| S7e Solids from placed models | `sf_shore/src/solids.rs` takes world meshes; same list for `sf_water::Solid` | Test: a box-shaped placed model rasterises the same as the matching `Object::Box`. |
| S7f Rock look | port `rock.wgsl` (verbatim maths, our bindings) as an `ExtendedMaterial` in `sf_shore_bevy`; wet band and algae as a shared WESL module | Shader compile test; scene entry in `visual-checks/water.md`; owner look. |
| S7g Moving stones | `sf_shore` forces port of `waterForces.ts` + `wetting.ts` (Bevy-free), dynamic bodies, moving-body pass of `SolidMap` | Headless: granite sinks, driftwood floats, drag matches `0.5·rho·Cd·A·u|u|`. Sand prints wait for S4. |
| S8a Flora importer | new `ModelImporter` for `flora.bin.zst` + `manifest.json`; wind data as a custom vertex attribute (whether `MeshData` can carry one: U, check first) | Test: vertex count and bounds per plant match the manifest. |
| S8b Foliage wind | `sf_wind_bevy` WESL port of `plant.wgsl` `flora_wind`, CPU twin; material extension, motion vectors at t and t-dt as groundcover | Shader and twin test; owner look. |
| S8c Flora placement | kinds as records, curves as data; worldgen-scatter competition or a generic level dart thrower | Headless: gaps held, same seed gives the same plants. |
| S8d Flora LODs | TreeGen's 4 levels as `Keep` LODs, `VisibilityRange` fade, `sf_lod` impostor; creeper and fern as groundcover mesh species | Draws in the level; owner look. |

Copied verbatim: the maths of `rock.wgsl`, `plant.wgsl` wind, `waterForces.ts`, `wetting.ts`, the `loose()` size
law and the sink rule. Adapted: placement (code to data), importers (into `sf_model`/`sf_texture`), solids (one mesh
list). Not ported: `Flora.ts`/`Impostors.ts` renderers, `RockLibrary.ts` and `bc7.ts` (we have BC7 hardware and the
cook), and the mass data in `manifest.json` (`body.cook` computes it).

## 8. Owner decisions (player terms)

1. Beach rocks: Swash's scanned stones near the water, our generated rocks for cliffs and the wider world? (Recommended: both.)
2. Loose stones that the surf rolls and drags: yes, or only stones that never move? (Rolling costs a physics pass and a solids pass per frame.)
3. Swash's plants make a tropical lagoon (coconut palms, sea grape, screw pine). Its beach scene has no plants. Do you want that wooded shore on our test beach, or a second test place?
4. Should the dark wet band and the algae below the tide line show on every rock by any water, or only on the shore pack?
