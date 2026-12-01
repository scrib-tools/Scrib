# Interaction (c): real fragments of a broken object (`sf_fracture`, IN49; bug BG-138)

Spec written 2026-12-01 (research pass IN49-S, owner request: "what's the classic way of doing this? precompute and bake
cell fracture objects, or runtime break, or...?"). It extends `interaction-destruction.md` "Debris" and "Scope" tier 2
(pre-fractured chunks) and replaces the adapter's box cut (`interaction-adapter.md` "Host fills" 3) as the default look.
Wiki: `docs/wiki/engine/interaction.md`. Ledger: `docs/ledger/interaction.md` (no line tried fragments before IN49).

## Problem and answer in two sentences

A broken pot bursts into flat boxes cut from its bounds (`mw_interaction::shell_pieces`, `Cuboid` meshes,
`mw_interaction_bevy/src/debris.rs:273`). The pieces should be the object's own mesh and texture, broken: **one
generic fracture step, run in the setup bake per breakable model (cached in the bake store, never during play), that cuts
the model into Voronoi shards with capped inside faces and one convex hull each; the runtime only places them.**

## Industry comparison (sourced)

How shipped engines and tools make a prop break into real pieces. "When" = authoring, bake or runtime.

| Who | When the fracture runs | Interior faces | Pieces, collision, cost | Source |
|---|---|---|---|---|
| **Unreal Chaos** (Geometry Collection) | Authoring: Fracture Mode applies Uniform / Cluster / Radial (Voronoi sites), Planar, Slice, Brick, Mesh, Custom to a static mesh; each application adds a hierarchy level; pieces are "bones" of one asset. Runtime only breaks connections (strain on a connection graph) and releases clusters. | A material ID for new internal faces (`InternalMaterialID`, default 0) on the Dataflow fracture nodes. | Collision per piece is an implicit shape (box, sphere, capsule, level set, convex); pieces removed by sleep timers and shrunk (already used by our fade, destruction spec [2]). | [fracturing guide](https://dev.epicgames.com/documentation/unreal-engine/fracturing-geometry-collections-user-guide), [destruction overview](https://dev.epicgames.com/documentation/unreal-engine/destruction-overview), [UniformFracture node](https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/GeometryCollectionNodes/FUniformFractureDataflowNode) (internal ID: search summary), [collision types](https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/Chaos/EImplicitTypeEnum) |
| **NVIDIA Blast / APEX Destruction** | Authoring: `FractureTool` fractures an input mesh by Voronoi, slicing or image cutout into a chunk hierarchy (root depth 0, a child per fracture); a runtime "support graph" of bonds decides which chunks split off as actors (island detection). | An interior material (set before or after the fracture, inherited by descendants) and an interior UV scale; the SDK adds UV-fitting helpers for interior faces. | Collision hulls come from `ConvexMeshBuilder` (authoring). Runtime work is only graph islands. | [Omniverse Blast](https://docs.omniverse.nvidia.com/extensions/latest/ext_blast.html), [API intro](https://docs.nvidia.com/gameworks/content/gameworkslibrary/blast/1.1/api_docs/files/pageintroduction.html), [ExtAuthoring](https://docs.nvidia.com/gameworks/content/gameworkslibrary/blast/1.1/api_docs/files/pageextauthoring.html) (all via search summaries; the pages 403 for fetch) |
| **Unity: OpenFracture** (MIT) | Both: recursive plane slicing (random plane through the mesh), editor pre-fracture "for optimal performance" or runtime (async, single thread). | Cut outline filled by constrained Delaunay; written to a second submesh with its own material, UV scale and offset; outer UVs kept along cut edges. Needs closed, non-self-intersecting meshes. | Fragment count is the tuning lever. | [OpenFracture](https://github.com/unitycoder/OpenFracture) (read) |
| **Unity: RayFire** | Both: pre-shatter in edit mode or demolish at runtime; types Voronoi, Splinters, Slabs, Radial, Slices, tetrahedral; the 3ds Max version has Material ID and Mapping Size for inner faces. | Inner material with mapping size. | Hundreds of fragments on hi-poly objects, runtime work spread over frames (vendor claims). | [cgchannel](https://www.cgchannel.com/2019/07/rayfire-studios-releases-rayfire-for-unity/), [RayFire 1.64](https://cgpress.org/archives/rayfire_1_64.html) (search summaries) |
| **Houdini RBD** | Authoring: pre-fracture in SOPs (RBD Material Fracture, Voronoi Fracture) with glue constraints; runtime "Make Breakable" exists too. | Outside / inside primitive groups; UVs of the inside are a known trouble spot (forum threads): Boolean Fracture can copy cutting-surface attributes and UVs; a game-art trick moves interior UVs to a strip of the texture. | Pre-fracture "gives full artistic control over the look". | [overview](https://www.sidefx.com/docs/houdini/destruction/overview.html) (read), [forum](https://www.sidefx.com/forum/topic/90654/), [interior-UV write-up](https://davidlindberg8.artstation.com/blog/category/5) (search summaries) |
| **Blender Cell Fracture** | Authoring, to bake pieces into an asset: point sources (own vertices, particles, random), a noise option; uniform points on a regular shape give uniform cells. | Inner material via boolean intersection (add-on docs are a stub; behaviour from the wiki and a bug report). | Pieces are plain objects. | [manual stub](https://docs.blender.org/manual/en/4.1/addons/object/cell_fracture.html), [bug T98622](https://developer.blender.org/T98622), [wiki](https://wiki.blender.org/index.php/User:Scorpion81) (search summaries) |
| **Smash Hit** (runtime) | Runtime: on impact, plane-splits the object around the hit point (five slightly randomised planes), repeatable on pieces; convex-only so every piece stays a convex collision shape; vertex normals tracked across splits. | Not described. | Every object is a compound of convex shapes; at most three solver passes per step. | [Cracking destruction](https://blog.voxagon.se/2014/05/13/cracking-destruction.html) (read) |
| **Red Faction Guerrilla** | Authoring: "pre-broken meshes" under a stress-based collapse model (secondary source only). | n/a | n/a | [wiki](https://www.redfactionwiki.com/wiki/GeoMod_2.0) (search summary) |
| **Bethesda (Oblivion/Skyrim/FO)** | Authoring: a destructible has stages by health, one model per stage (`DMDL`), debris form and count; the pieces are authored meshes with physics in the NIF (what the Destructible Skyrim mods ship). | n/a | n/a | [CK](https://ck.uesp.net/wiki/Destructible_Objects) (403 for fetch; search summary), [DEST fields](https://en.uesp.net/wiki/Skyrim_Mod:Mod_File_Format/DEST_Field), [Nexus mod](https://www.nexusmods.com/skyrimspecialedition/mods/28291) |

Not found in a primary source in this run, so dropped: Havok Destruction internals, Teardown's body splitting, any
engine's pooling numbers. General evidence: pre-fracturing is "the common method for fracture simulation in games"
(Muller et al., SIGGRAPH 2013, [PDF](https://discmaster.textfiles.com/file/16678/SIGGRAPH%202013%20-%20Disc%203.iso/content/papers/115-0151.pdf),
search snippet); Voronoi generation time grows linearly with the seed count
([thesis](https://entertain.univie.ac.at/~hlavacs/theses/2026_Bachelor_Thesis_Liu_Andy.pdf), search snippet).

**What the industry agrees on.** (1) The shipped norm for props is **fracture once, offline** (authoring or a bake), then
the runtime only releases and simulates pieces; runtime fracture is used where the cut must follow the hit (Smash Hit)
or by asset-store tools, and costs more. (2) The fracture is **Voronoi** (cells around seeded sites; Uniform / Cluster /
Radial are site distributions) or planes. (3) **Interior faces are a second material slot** with its own UV scale; the
outside keeps the source UVs and material. (4) Pieces carry **convex hulls** built at authoring. (5) Pieces are limited by
count, sleep and fade, never by physics alone.

## Reuse check (CONTRIBUTING rule 2, in order)

**Bevy 0.20** (`~/.cargo/registry/src/bevy_mesh-0.20.1/src/mesh.rs`, read): `Mesh` offers attribute access (`attribute`,
`insert_attribute`, `insert_indices`, `triangles`), `merge`, `duplicate_vertices`, `compute_*_normals`, `transformed_by`,
`compressed_mesh`. It has **no mesh split, clip or boolean API** (grep for `split` / `clip_plane` / `slice` finds
none). Bevy does not fracture; the host only turns finished geometry into `Mesh`es (`sf_model_bevy`
`submesh_to_mesh`, `loader.rs:252`). No Bevy patch is involved (`superfargoth/vendor/` has none for this).

**Crates** (versions and dates read from crates.io on 2026-12-01):

| Candidate | Version / last release | Licence | Bevy / fit | Verdict |
|---|---|---|---|---|
| `parry3d` | 0.31.1 (our physics stack, workspace `Cargo.toml:140`) | Apache-2.0 | `TriMesh::split` caps a closed mesh with a constrained Delaunay triangulation (`query/split/split_trimesh.rs`, read) but a `TriMesh` holds positions and indices only: UVs, normals and materials are lost. `transformation::try_convex_hull` and V-HACD are what `sf_physics::cook` uses already. | Use for **hulls**, not for the cut. |
| `spade` | 2.15.1 (workspace `Cargo.toml:165`, already a dependency of parry) | MIT OR Apache-2.0 | Constrained Delaunay for cap polygons, the technique OpenFracture and parry use. | **Use** (cap triangulation). |
| `meshopt` | 0.6.2 (workspace) | MIT | Encodes fragment submeshes with the existing `CookedSubmesh::encode`. | **Use** (format reuse). |
| `bevy_carnage` | 0.8.13, 2026-11-02, 3 stars, README says AI-written | MIT OR Apache-2.0 | Bevy 0.20, but "deterministic runtime gore" for characters: plane-cuts a convex proxy you supply, bond graph, blood effects. | Reject: wrong domain, no UV or material plan for caps, immature. |
| `bevy_shatter` | 0.1.0 | not read | Bevy 0.16, glass only (2D cells extruded). | Reject: old Bevy, flat shards. |
| `voronoid` | 0.0.2, 2026-05-19, 59 downloads | MIT OR Apache-2.0 | Grid-based 3D Voronoi, WASM oriented. | Reject: immature; a Voronoi cell is the intersection of the bisector half-spaces, which we need anyway for the clip. |
| `voroxx` | 1.0.0, 2026-01-02 | "non-standard" on crates.io | Voro++ binding (C++). | Reject: licence unclear, C++ build. |
| `csgrs` | 0.20.1, 2025-07-24 | MIT | BSP CSG on polygons, parry-based; attributes are not a first-class concern. | Reject for now: heavy, stale, we need only plane clips. |
| `solidmesh` + `manifold-rust`, `hypermesh` | not verified for maintenance | not read | Mesh booleans that keep solids closed. | Fallback to evaluate if our own clip fails on real content (IN49c census). |

No maintained crate cuts an attributed mesh (UV, normal, tangent, material) into capped Voronoi shards with a documented
licence and a Bevy 0.20 fit. **Own code, small and generic**: plane clip with attribute interpolation + cap
triangulation with `spade` + site sampling + `fit_render` hulls. The OpenFracture and parry sources are the reference
(Apache-2.0 / MIT, read as design, nothing copied).

## Recommendation

**Bake-time fracture, with the runtime only spawning (not hybrid, not runtime).** Reasons:

1. **The rule.** CONTRIBUTING allows baking as a one-time setup step "under a few minutes" and forbids baking in play
   (`bake.md` "What bakes when" 4: "Never during play. No background bake"; the navmesh is the only exception). A
   "bake on first need, off the frame" variant is exactly what that rule rules out, so it is not offered.
2. **The cost is tiny.** The set is **per base, in model space** (the existing `mw_debris:<base>` design, one cut per
   model whatever instance breaks first), so it is one product per breakable model: ~100-300 models for Morrowind. With
   10 shards, 9 bisector planes each and a few thousand triangles, clipping is milliseconds per model, a few seconds in the
   whole bake (the `mesh.cook` budget line shows ~4 ms for a 2,000-triangle model with a longer chain,
   `bake-mesh-cook.md`). It rides in the "Models + collision" phase (20 s target) with no new phase.
3. **Same answer as the industry** (Chaos, Blast, Houdini, Muller 2013): fracture is authoring/bake work; runtime
   fracture (Smash Hit, RayFire) buys hit-dependent cuts that a pot does not need (the hit only sets launch direction,
   already seeded).
4. **Determinism and net.** The product is a pure function of (mesh bytes, params, version); the break stays
   `break_seed`-driven (launch jitter) and the shard set is the same on every client for the same inputs. Debris is
   cosmetic, so the step is class **P** (`bake.md` co-op: P products may differ), though the code is written
   deterministic anyway (no thread-count-dependent reductions).
5. **Content is data.** The step reads any model's `mesh.cook` product, so HD mesh packs and other games just work. A pack
   may also ship an authored fragment file: `Step::override_path` (`sf_bake` `lib.rs:106`: "authored beats derived").
   Hand authoring is optional, never required.
6. **Frame cost is flat.** Meshes and hulls are shared per (set, piece) and decoded once; the live cost is bodies
   (`awake_max` 48) and draws, bounded below.

## Design

### Data flow

```
setup bake (once per profile, Models + collision phase)
  breakable records (BreakablesTable: id, model, class)  --adapter-->  fracture.cook(subject = model path)
     reads mesh.cook LOD0 (tracked input)  -->  sites -> Voronoi cells -> clip + cap -> hull + mass per shard
     product: FragmentSet bytes in the bake store (content-addressed, LZ4)

runtime (every client, on Destroyed; unchanged shell)
  mw_interaction_bevy capture: DebrisSets lacks mw_debris:<base>?
     FragmentLoader(model path) -> FragmentSet -> DebrisPieceDef { ShapeRef::Body(hull), local = centroid, mass }
     + per piece: Mesh handles (outer submeshes + one inside submesh) and materials in DebrisLooks
  shell spawn (sf_interaction_bevy debris.rs, unchanged): bodies, launch from splitmix64(seed ^ rank), cap, fade
  dress: Mesh3d + MeshMaterial3d children per submesh under the piece entity (Transform stays the shell's)
```

### The cut (`sf_fracture`, Bevy-free)

- **Input** the cooked LOD0 geometry of the model (`CookedModel`, `sf_model/src/cooked.rs`: `Vertex { position, normal,
  uv, color }`, tangents optional, `Material` list). Vertices are welded by position (not by UV) to find closed
  surfaces; LOD0 only (fragments are viewed within `debris_lod_m`, 25 m).
- **Sites**: `n = clamp(round(area / piece_m^2), min_pieces, pieces_max)` sites sampled on the surface by
  farthest-point sampling from a seeded start (`splitmix64(fnv(model path) ^ SALT)`), then pushed inward along the
  normal by a seeded fraction of the local wall thickness estimate and jittered (`jitter`). Surface sites make shard-like
  pieces of hollow ware (pots, urns) and plank-like chunks of solid props; Blender's note that uniform points give
  uniform cells is why the jitter exists.
- **Cells and clip**: cell *i* = the intersection of the bisector half-spaces of site *i* against every other site
  (n <= 24: brute force, no Voronoi library). Each cell clips the mesh with Sutherland-Hodgman per plane; every vertex
  attribute (normal, UV, tangent, colour) is interpolated at the cut; open borders are kept as they are.
- **Caps**: per cell plane, the clipped mesh's cut segments are chained into loops and triangulated with `spade`
  (constrained Delaunay, even-odd nesting so a hollow pot's wall ring caps as a ring, not a disc). Cap vertices get the
  plane normal, planar UVs scaled by `cap_uv_m`, and go in a separate **inside** submesh. A loop that does not close
  (open source mesh) is left uncapped and counted; the fragment's material is then `double_sided`.
- **Hull and mass**: `sf_physics::cook::fit_render` (`cook.rs:238`) on the shard's triangles with a single-hull setting
  and `max_hull_vertices` points gives a `BodyShape` (primitive or hull ladder, thin shards padded to `min_extent`);
  mass = shard volume (divergence theorem on the capped solid) x the material density the adapter already declares
  (`mw.interact.material.<m>.density_kg_m3`).
- **Piece frame**: vertices stored relative to the shard centroid; `DebrisPieceDef.local.translation` = the centroid in model
  space (the shell places `object * local`, `debris.rs:230`).

### Product format and cache

- **Step** `fracture.cook` (`sf_bake::Step`, like `sf_controller/src/steps.rs`: subject = model path, same subject as
  `mesh.cook`). `plan` names the `mesh.cook` product and the parameters (count rule, jitter, cap scale, hull points,
  material density); the adapter supplies them per subject through a closure (the `BodyLoader` pattern,
  `sf_physics_bevy/src/stream.rs:55-70`).
- **Key** (the bake's own): content of the mesh product, the parameter bytes, step `VERSION`, `KEY_FORMAT`
  (`cooked.rs`). A mod that replaces the mesh re-fractures that model only; a parameter change says "requires a rebake"
  (`bake.md`). Never keyed on the break seed: one shard set per base.
- **Format** `FragmentSet { version, fragments: Vec<{ centroid, volume, mass, hull: BodyShape bytes (existing
  `to_bytes`), submeshes: Vec<CookedSubmesh> (existing meshopt `encode`), outer material index per submesh }>, inside:
  { tint source material } }`. Reuses `CookedSubmesh` so there is no new codec. Typical size: tens of KB per model.
- **Location**: the profile's bake store with the rest (`sf_bake` `Store`, manifest per profile, `gc` by cap).
- **Runtime read**: `FragmentLoader = Arc<dyn Fn(&str) -> Option<Arc<FragmentSet>>>`, the `BodyLoader` pattern; first
  break of a base decodes and builds meshes (one `submesh_to_mesh` per submesh; a measurement test prints ms).
  **Missing or failed product -> today's boxes** (`shell_pieces`), logged once per base, never a stall or a bake.

### Materials, interior faces

- **Outside**: each shard submesh keeps its source material, so the object's own texture, normal map and tint show
  (the model's materials come from the same path as the live model; IN49d proves a two-material model keeps both).
- **Inside**: a clone of the dominant outer material (largest cut-away area) with `base_color` multiplied by the class's
  `inside_tint` and the cap's planar UVs, so a clay pot shows darker clay, a crate raw wood. A live switch falls back to
  the flat `mw.interact.material.<m>.debris_rgb` colour that exists today (also the look when the texture is missing).
  Textures that are whole-object atlases may show their pattern on the cap; that is exactly what the owner checks in
  the test scene (Houdini and Blast treat the same problem as a UV-scale / strip choice).
- Alpha-tested or blended source materials (Morrowind glass) keep their mode on the outside; the inside is opaque.

### Shell mapping, cap and LOD

- `DebrisSets` / `DebrisPieceDef` stay **as built** (`sf_interaction_bevy/src/debris.rs:42-60`): one set per
  `mw_debris:<base>` record, one def per shard, `shape: ShapeRef::Body(Arc<BodyShape>)` (a variant `ShapeRef` already has,
  `sf_physics/src/shape.rs:177`) instead of `ShapeRef::Box`. The framework shell needs no change; the game's
  `capture` and `dress` change (they read `ShapeRef::Box` today, `mw_interaction_bevy/src/debris.rs:266`).
- Count: fragments per break <= `mw.interact.debris.pieces_max` (8 today; the shell's `awake_max` 48 trims the oldest
  first, `debris_lod_m` 25 m gives no bodies beyond it). Draws: one per outer submesh plus one inside per live shard,
  batched by shared mesh and material handle: at most ~100 short-lived draws at the cap, typically 2 per shard.
  Physics: one convex body each, hull points <= `hull_points_max`, in the layer `DEBRIS` like the boxes.
- Scale != 1: pieces spawn at scale 1 as today (97 % of placements are at 1.00; the existing log line stays).
- **Classic preset**: no destructible defs, nothing runs (`interaction-destruction.md` "Host stage hook"), so no change.
- **Co-op**: the set is a function of the model's bytes and params; spawn order, rank and launch use the unchanged
  `break_seed` stream; if two clients' sets differed (different mod bytes) only cosmetic debris differs, and the join
  handshake's mod comparison already catches the content.

### Tunables (`tunables.md`; all `mw.interact.fragment.*` are adapter values of generic shell parameters; declared, listed in `CATALOG`, bound)

| Name | Unit, range | Default | Source | Note |
|---|---|---|---|---|
| `mw.interact.fragment.enabled` | switch | on | Guess | off = boxes; the A/B arm in the test scene |
| `mw.interact.fragment.min_pieces` | count 2-12 | 4 | Guess | floor of the count rule (piece_m, pieces_max stay as they are) |
| `mw.interact.fragment.jitter` | fraction 0-1 | 0.5 | Guess (Blender cell fracture noise) | site jitter |
| `mw.interact.fragment.cap_uv_m` | m 0.05-2 | 0.3 | Guess (Blast interior UV scale) | texture repeat on caps; bake param |
| `mw.interact.fragment.hull_points_max` | count 6-32 | 16 | Guess (matches `FitSettings.max_hull_vertices` practice) | bake param |
| `mw.interact.material.<m>.inside_tint` (rgb x 4 classes) | rgb | wood 0.7, clay 0.55, glass 0.9, cloth 0.8 | Guess | multiplies the cap material |
| `mw.interact.fragment.inside_textured` | switch | on | Guess | off = flat `debris_rgb` inside; live toggle |

`piece_m` (0.25 m), `pieces_max` (8), `gap_m` and the material walls and densities exist and keep their meaning
(`gap_m`/`wall_m` become box-fallback only). Bake params change only through the setup/options rebake path.

## Check against the code (done 2026-12-01)

Read and confirmed: `sf_interaction_bevy/src/debris.rs` (`DebrisPieceDef { shape, local, mass }`, `DebrisSets`, `spawn`
places `object.translation + rotation * local`, `launch(seed, rank, ..)`, cap by `debris_awake_max`);
`mw_interaction_bevy/src/debris.rs` (`capture` cuts once per `mw_debris:<base>`, `dress` takes only `ShapeRef::Box`,
cuboid mesh at line 273); `shell_pieces` (`mw_interaction/src/debris.rs:122`); `ShapeRef::Body` exists
(`sf_physics/src/shape.rs:177`) and `BodyShape::to_bytes/from_bytes/mass` and `fit_render` exist (`cook.rs:181-238`);
the step trait and `override_path` (`sf_bake/src/lib.rs:93-113`); `CookedSubmesh::encode/decode`;
`parry3d` 0.31.1 / `spade` 2.15 / `meshopt` 0.6.2 in the workspace.

Differences from the existing docs:
- The destruction spec says glass uses "baked shard sets" and tier 2 "pre-fractured chunks later": both are what this spec
  generates; `Stage.chunks` is `Option<RecordId>` in code (`sf_interaction/src/def.rs:312`), not the illustrative
  `ChunkSetRef`, and no shell code reads it. The shell reads `stage.debris` records only, so the fragment set rides the
  existing `mw_debris:<base>` record and `Stage.chunks` stays for authored chunk sets.
- "Runtime fracture crates are rejected" stands (confirmed above); the spec's remark that tier 1 needs none predates the
  owner's BG-138 request.
- The adapter spec's capture takes bounds and the first opaque material from the `LiveRoot` subtree; the fragment path
  takes geometry from the bake product and materials per submesh (IN49d must prove the live material mapping; this
  spec did not trace `mw_assets` material creation further).
- Not verified: whether Morrowind pots are closed after position welding; that is the first measured question (IN49c).
  Open meshes degrade to uncapped double-sided shards, never to a failure.

## Build rows

Each row: one deliverable and its exact headless test; the look is the owner's (test scene, IN49f).

- **IN49a, `sf_fracture` core** (new Bevy-free crate in `superfargoth/crates/`, hakari final-excludes; claims the crate
  only): attribute-interpolating plane clip, seeded sites, bisector cells, `spade` caps, inside submesh, shard volumes.
  Tests (exact): shard volumes sum to the source volume (1e-4 rel.) for a box, a cylinder and a hollow pot-like ring;
  same input twice gives identical bytes; a clipped UV/normal equals the exact interpolation at a known cut; an open mesh
  reports `uncapped` and yields no NaN; every shard is inside its cell's planes.
- **IN49b, `fracture.cook` step and format** (`sf_fracture` `step.rs`, `format.rs`; reuses `CookedSubmesh`, `fit_render`,
  `BodyShape`): product `FragmentSet`, `override_path`. Tests: round trip bytes; second bake run is a cache hit; changing
  a parameter or the source mesh changes the key and nothing else; a failing model reports `Failed` and the others
  still bake; hull of every shard decodes and has positive mass.
- **IN49c, adapter list and census** (`mw_bake/src/fracture.rs`, registered in `model_baker`, `lib.rs:157`): records from
  `BreakablesTable` with their model, class, count rule. Tests over the real record db (skipped if no install): every
  breakable record with a model yields a product or a named refusal (reachability proof), plus an
  `#[ignore = "measurement: ..."]` test printing closed/open/uncapped counts and bake ms. Decides whether the
  `solidmesh` fallback is ever needed.
- **IN49d, runtime sets and meshes** (`mw_interaction_bevy/src/debris.rs`, `FragmentLoader` resource; shell untouched):
  `capture` builds `DebrisPieceDef` from the product, `dress` spawns outer + inside submesh children; no product ->
  boxes. Tests: a pot with a product spawns N pieces with `ShapeRef::Body` and meshes whose triangle counts sum to the
  product's; a two-material model keeps both outer materials; without a product the existing box tests pass unchanged;
  same seed, same launches; `fragment.enabled = false` gives boxes.
- **IN49e, tunables** (`mw_interaction/src/tunables.rs`, `CATALOG`, `DebrisSettings` binding): the table above, each
  declared with unit, range, source and registered by the plugin. Test: an override of `inside_textured` and of
  `enabled` changes the spawned material and the piece shapes (headless, "declared is not enough").
- **IN49f, test scene `level-fragments`** (`bevyrrowind/levels/level-fragments.ron`, `scenes.ron`; entries in
  `visual-checks/interaction.md` and the index): a minimal synthetic level with a pot, an urn, a crate and a barrel on a
  plane, fixed light and hour; keys: break the focused one (dev source), reset, `fragment.enabled` toggle (boxes vs
  fragments), `inside_textured` toggle; one line of keys and the live arm. Test: the break key damages the focused
  placement and spawns pieces (reachability), status "awaiting owner" with 2-4 yes/no questions (do the shards look like
  parts of the object; is the inside acceptable; do they rest without jitter).
- **IN49g, cost measurement and ledger** (`#[ignore = "measurement"]` in `mw_interaction_bevy`): decode + mesh build ms
  at first break, bodies and draws at `awake_max`, the physics step with 48 hull pieces; one `docs/ledger/interaction.md`
  line and the wiki page update. Not a bench marathon: one headless run.


Owner additions 2026-12-01 (in the plan, not for now: built with IN49 when the owner gives the go):
- **IN49h, solidify open meshes before the cut** (`sf_fracture` `solidify.rs`, called by `fracture.cook` before the sites):
  a mesh that is not closed (the IN49c census counts them) gets an inner shell offset along its normals by a per-material
  wall thickness (tunable `mw.interact.fragment.wall_mm.<material>`, Guess) and its border rims filled, so the cut caps a
  real wall edge. Robust over speed (it runs offline): edges with more than two faces are the known failure of the
  simple algorithm (Blender manual, Solidify modifier, docs.blender.org/manual/en/5.2/modeling/modifiers/generate/
  solidify.html: "does not work on geometry where edges have more than two adjacent faces"; its Complex mode exists for
  them); a mesh solidify cannot close keeps today's double-sided uncapped shards. Test: an open hemisphere bowl comes
  out closed (every edge two faces), volume = shell area x thickness within 2 %, deterministic bytes.
- **IN49i, runtime fallback on worker threads** (owner 2026-12-01: "the runtime break could be a good fallback if there
  are no bake"): a breakable that streams in with no product (no bake run yet, a mod added after the bake) is cut by
  the same `sf_fracture` code on a worker thread ahead of need and written to the same cache, under the same exception as
  missing navmesh tiles (CONTRIBUTING "Design constraints", owner 2026-11-26): off the frame, cached to disk, never at
  the moment of a break. A break before the job is done gets today's boxes. Not parry's `TriMesh::split`: it keeps
  positions only, no UVs or normals (`parry3d-0.31.1/src/query/split/split_trimesh.rs:76`, read 2026-12-01). Test:
  headless, a cell with an unbaked breakable fills the cache within N ticks with no frame-thread work; an earlier break
  spawns boxes; the product equals the bake's bytes.

Parked (not in scope, owner's go needed): several fracture variants per base chosen by `break_seed` (needs the shell to
pick one set from a list), a coarse/fine piece hierarchy by distance, hit-dependent cuts, scaling pieces with the
placement's scale, fracturing meshes that are not static cooked models (skinned, animated).

## Owner questions

None that change what the player sees or can do: shard count, inside look and UVs are tunables and a live toggle in the
test scene, decided by the industry practice above and checked by the owner in IN49f.
