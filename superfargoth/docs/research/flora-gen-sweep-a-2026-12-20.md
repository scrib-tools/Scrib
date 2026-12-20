# Flora mesh generators: GitHub sweep A (2026-12-20)

Scope: the owner's three repos read in code, plus a GitHub-wide sweep of code projects. Industry, papers, Blender add-ons: sweep B.
Clones (shallow) in `C:\Users\leogloglo\AppData\Local\Temp\claude\s\650848768793\scratchpad\flora-a\`. Nothing was built or run: every
quality statement below is "read in source / docs", not "seen". Stars and push dates from `gh api repos/<r>` on 2026-12-20.
Paths are relative to each clone. U = unverified.

## Table

| Project | Technique | Lang | Licence | Last push | Stars | Species as data? | Wind data? | LOD / export | Verdict |
|---|---|---|---|---|---|---|---|---|---|
| [arbrume/arbrume](https://github.com/arbrume/arbrume) | Parametric + self-organising bud competition; plant graph, welded or tube junctions | Rust (+PyO3) | GPL-3.0-or-later | 2026-12-16 | 1 | Yes: TOML, 45 presets incl. kelp, coral, sponge, fern, palm | Yes: Habel per-vertex x0..x3 + branch id + flutter, branch table in glb extras | LOD chain by graph re-meshing, octahedral impostor, glb levels, CLI batch | **base** |
| [DanielKillenberger/telperion](https://github.com/DanielKillenberger/telperion) | Botanical year-by-year growth, 460 traits, one seeded point in species space | Rust (+Wasm, C FFI, UE plugin) | MIT | 2026-12-20 | 1 | Yes: `.values` path=value text, 11 presets (trees, palm) | Yes: physical limb ODE solver + skin joints with compliance/frequency/phase in glb extras | glb (skin, capsule colliders, EXT_mesh_gpu_instancing leaves); only detail caps, no LOD chain in export | **port idea** (wind, colliders, skin export) |
| [AdamJSturrock/AstrobotanyJS](https://github.com/AdamJSturrock/AstrobotanyJS) | Per-family JS builders + seeded genome JSON | JS (three.js) | MIT | 2026-12-20 | 26 | Half: genome is JSON, the 421 families are JS code | Baked quaternion wind clip + 4-bone skin weights, GPU shader motion | glb/fbx/obj/usdz, LOD bundle, colliders, node CLI | **port idea** (reef/kelp/coral/fungus forms) |
| [N1ades/botanica-studio](https://github.com/N1ades/botanica-studio) | Parametric + space colonisation, 156 presets | Rust | MIT | 2026-12-20 | 0 | Presets are Rust code; params serde-JSON | Yes: `Vertex.wind` [phase, sway, flutter, ao] packed into COLOR_0 | glb/fbx LOD group, octahedral 8x8 impostor, CLI + MCP | **port idea / skip** (6 commits, self-rated realism 2-3/10) |
| [HonorCodes/tree-crafter](https://github.com/HonorCodes/tree-crafter) | Parametric skeleton, welded collars, leaf-cluster prototypes | Rust baker + Godot plugin | MPL-2.0 | 2026-12-10 | 0 | Yes: JSON, but only 4 trees | Yes: sway weight/phase/flutter in COLOR_0, documented | 3 body LODs, shadow proxy, collision, instance buffers | **port idea** (clean data contract) |
| [SkyeShark/SeedThree](https://github.com/SkyeShark/SeedThree) | Weber-Penn + dichotomous L-system | JS (WebGPU) | MIT | 2026-12-02 | 135 | JS modules, 38 species with textures | In-shader per-instance wind (U for export) | LOD0-2 + multi-view impostor, glb from the browser | skip (browser-bound, species in code) |
| [FrogCosmonaut/cosmo_tree_gen](https://github.com/FrogCosmonaut/cosmo_tree_gen) | Branch-graph generator in Godot editor | GDScript | MIT | 2026-11-22 | 246 | `.tres` presets (4) | Shader wind (U) | glb + LODs + collisions + octahedral impostor, needs Godot | skip |
| [wojteksosnowski/usi-tree](https://github.com/wojteksosnowski/usi-tree) | Dendrological spec `.utree.json`, pipe model | TS | MIT | 2026-12-15 | 0 | Yes (JSON spec) | No (U) | typed arrays | skip (CAD/GIS aim) |
| [khrtz/foliage-lod](https://github.com/khrtz/foliage-lod) | Seeded tube + card tree, triangle budgets | Python (NumPy) | MIT | 2026-12-14 | 0 | No | Yes: 3 columns bend/flutter/phase (README) | 3 LODs by budget, OBJ only | skip (255 lines, toy) |
| [Elitoow/floraforge](https://github.com/Elitoow/floraforge) | Blender study | JS/Blender | MIT | 2026-12-16 | 0 | n/a | README says no wind, no LOD chain, no colliders | none | skip |
| [NeoCry/BevyTrees](https://github.com/NeoCry/BevyTrees) | none: repo holds only a LICENSE (Apache-2.0) | n/a | Apache-2.0 | 2026-10-27 | 10 | no | no | no | skip (empty) |
| [MaximeHerpin/modular_tree](https://github.com/MaximeHerpin/modular_tree) (Mtree) | Node-based tree library, Blender add-on | C++ | GPL-3.0 | 2024-09-03 | 1293 | node graph (U) | U | U | not read; sweep B (Blender) |
| [dgreenheck/ez-tree](https://github.com/dgreenheck/ez-tree), ze_tree | already known | JS / Rust | MIT / none | 2026-07-16 | 1854 | | | | already assessed |

Also surfaced, not read: [tommaso-r/awesome-trees-generation](https://github.com/tommaso-r/awesome-trees-generation) (CC0 curated list, useful index; read this run), Elykdez/Evergrove (TS space colonisation, MIT), brajesh31-dev/floramesh-js (JS, MIT), bourbonspoon/TreeWizard (Unity C#, MIT), EvoEngine (C++, licence NOASSERTION), KisaragiTomi/GPU-PCG (UE5, no licence). The GitHub topic pages `procedural-tree`, `plant-generation`, `procedural-plants` return no repos via the API; real hits come from free-text search sorted by updated.

## Named repos

### telperion (MIT) — verdict: port idea, possible reference for botanical growth; not a base for our species-as-text workflow today
- Licence: `LICENSE` is MIT, "Copyright (c) 2026 Daniel Killenberger"; `crates/telperion-core/Cargo.toml:5` `license = "MIT"`. Created 2026-09-04, 562 commits (API `commits` page count), one author, uses AI workflow files (`AGENTS.md`, `STRATEGY.md`).
- Core: Rust, ~36.8k lines in `crates/*/src`. Deterministic: `crates/telperion-core/src/rng.rs:1` "SplitMix32 ... identical on native and Wasm"; draws keyed to branch lineage so a fixed seed does not pop (`STRATEGY.md`, "Our approach").
- Species format: `crates/telperion-core/presets/*.values`, one `/path/to/trait = value` per line with comments (e.g. `date-palm.values:11-14` `/skeleton/bias/supernatural/enabled = true`). 11 presets, 2399 lines total: beech, birch, maple, oak, spruce, scots pine, willow, date palm, cherry plus two fantasy trees. Text, owner-editable, addable: meets the data bar. Forms beyond trees: README describes shrub clumps (`basitony`), rosette fronds, palms, compound leaves (`README.md` lines on basitony, rosetteFronds), but I found no fern, grass, kelp or fungus preset.
- Export: `crates/telperion-export/src/lib.rs:1-12`: glb with wood surface, leaves/flowers as `EXT_mesh_gpu_instancing`, optional skin with joints = scaffold limbs, capsule colliders as nodes with `extras.telperion.collider`. Each joint carries `extras.telperion.limb` {run, radius, compliance, frequency, phase, tip} (lib.rs:9-12; `rig.rs:99`). That is skeletal wind data, not SpeedTree-style vertex data, but a vertex-hierarchy bake could be derived from it.
- Wind: `crates/telperion-core/src/wind.rs:1-14` a physical solver: per-limb damped spring ODE, turbulent gusts, cantilever composition. Runtime Rust, could run in our engine as a crate (MIT is GPL-compatible).
- LOD: export has only `WoodDetail` (cap radial segments 12/6) and `FoliageDetail` (instance fraction 1/0.5/0.25) (`lib.rs:25-70`); a real LOD tier system lives in the renderer (`telperion-render/src/forest`), no mesh-decimated chain or impostor in the exporter. No impostor in the export crate (grep found "impostor" only in `telperion-render/src/forest/arena/cluster.rs`).
- CLI: `crates/telperion-export/src/main.rs:5-28` takes `<preset-id> <out.glb>` only (shipped preset at its own age and seed). Loading an arbitrary `.values` file needs library calls (U: via `presets::by_identity`; not checked for file loading).
- Risk: philosophy ("seeds identify specimens within a stated generator revision", `STRATEGY.md`) means output bytes may change between versions; we would pin a commit. Species are 460 numeric traits, so authoring a new species is tuning a very large space; the owner must like that.

### AstrobotanyJS (MIT) — verdict: port idea (forms for kelp/coral/fungi/alien), feed as offline tool only if we accept JS
- `LICENSE` MIT 2026 Adam Sturrock; `THIRD_PARTY.md:3-9` states `src/kin/*` derives from ProcThreeTree (MIT, SamG-Coder). Created 2026-12-17 (3 days old), 26 stars. `package.json` "0.1.0-dev"; README says "Early version. The API will change".
- Species: a genome is small JSON `{family, seed, height, form, stem, cover, tip, growth, skin, palette, hue, genes}` (`src/genome.js:1`), `resolve({seed})` fills the rest (`genome.js:30-38`). But the 421 families are JS code (`src/families/*.js`, ~16.6k lines) with tuple tables, e.g. `bio-atlas.js:123-129` `'rufflekelp', 'Wave Kelp', 'reef', ... { form: 'curtain', ribbons: 5, ribbonW: 0.28, ruffle: 1.05 ...}`. So a new family needs code; a new species within a family is data. Fails "species = text file" for new forms.
- Relevant forms: reef families (kelps, sea fans, staghorns, tube sponges, brain domes), 20+ mushrooms, `docs/EARTH.md` maps Earth taxa to alien analogues; kelp/coral/giant fungus morphologies are the owner's "Morrowind weirdness" fit. Quality unseen.
- Export: `src/three/export.js` has `exportGLB`(318), `exportLODBundle`(496; default 3 levels by screen share), `exportEngineKit`(536), FBX/OBJ/PLY/STL/USDZ. Skeleton rig and 4-bone weights `src/pipeline/rig.js:1-4`; baked looping wind clip; colliders `src/pipeline/colliders.js`. Headless node: `examples/grow-glb.mjs`. Wind is skeletal animation, not per-vertex hierarchy data.
- Determinism: seeded `Rng('species:'+seed)` (`genome.js:29`).
- Use: mine `src/families/bio-atlas.js`, `abyssal-atlas.js`, and `src/flora/*.js` for shape recipes (curtain ribbons, differential growth for brain coral and ruffled kelp); do not adopt as base.

### botanica-studio (MIT) — verdict: port idea at most; claims outrun evidence
- `LICENSE` MIT "Copyright (c) 2026 Nyades". Created 2026-12-19, 6 commits, 0 stars, ~49k lines Rust (`wc`). README says "Clean-room"; `scripts/sync_treeit_samples.py` and `presets` "Tree It texture library discovery" depend on third-party CC-BY samples (README lines 30, 81): provenance to check before reuse (U).
- Self-assessment: README's blind audit puts mean realism at 2.35-2.94 / 10 (README, section 2); take as an honest warning.
- Species: 156 presets as Rust code (`crates/tree-core/src/presets/*.rs`, 9k+ lines, `presets/mod.rs:1-30`); `params.rs` has serde types and `ParamValue::from_json` (`params.rs:2236`), CLI has project JSON load (`export.rs:1132`). So data is possible via project JSON; the shipped catalogue is code.
- Breadth is the point: palms, ferns, succulents, cacti, fungi, vines, grasses, 23 flower types (README section 1). None of it seen rendered.
- Wind: `crates/tree-core/src/mesh.rs:17-25` `Vertex{pos,normal,uv,color,wind:[phase, trunk sway, leaf flutter, ao]}`; written to COLOR_0 per profile in `export.rs:63-73`; glb attributes are only POSITION/NORMAL/TEXCOORD_0/COLOR_0/TEXCOORD_1 (`export.rs:1032-1039`). LOD group: `export.rs:188-209`, `tree-cli/src/main.rs:209,591`. Octahedral 8x8 impostor: `crates/tree-core/src/imposter.rs:1`. Branch collar welding: `mesh.rs:675-690`.
- Determinism: custom `rng` module and hash-seeded leaf shapes (`botanical_meshes.rs:280`); thread independence unverified.

## Top others

### Arbrume (GPL-3.0-or-later) — verdict: base
- Same licence as Scrib: `LICENSE` is GPLv3; `THIRD_PARTY.md:1-8` lists the one derived component (GPUEcosys, MIT) and notes licences are GPL-compatible. DCO sign-off, no AI trailers (`CLAUDE.md`, but the file itself is written for AI agents, so authorship is likely AI-assisted U). Created 2026-11-12, 86 commits, 1 star, ~98k lines across 15 crates (`crates/arbrume-*`).
- Species as data: `crates/arbrume-gen/species/*.toml`, 45 files: bull_kelp_like, kelp_like, sargassum, seagrass, waterweed, sea_fan, staghorn_coral, table_coral, tube_sponge, barrel_sponge, fern, palm, bamboo, ivy, vine, water lily, rosette herb, shrubs, 15+ trees. Example `bull_kelp_like.toml:9-45` (`[architecture]`, `[growth]`, `[geometry]`, `[foliage]`, `shape = "strap"`). `schema_version = 0`: schema may change. `arbrume gen --species my_species.toml` loads an external file (`README.md` quick start). Docs: `docs/species.md` (261 lines), `docs/underwater.md` (587 lines, cites botany sources read 2026-11-20).
- Determinism: `crates/arbrume-core/src/rng.rs:29` SplitMix64, counter-based, keyed by seed/node/stream; `CLAUDE.md` Layout: "Output depends only on (species, parameters, seed, version), never on thread count".
- Mesh: two junction tiers (`docs/junctions.md:1-14`): Tier A tubes with collar (default), Tier B stitched/welded closed surface. Wind: `docs/wind.md:1-50` Habel et al. 2009 hierarchical displacement, per vertex x0..x3 arc-length positions, branch id, flutter; branch table (pivot, tangent, length, radii, taper, mass, deflection shape) in mesh `extras` as `arbrume_wind` (wind.md:119); tested carriage options across Blender/three.js (wind.md "glTF carriage trial"). That is the closest match to the SpeedTree/PivotPainter bar found.
- LOD: `docs/lod.md:36-40` "Detail is removed from the graph, never by decimating a mesh"; budgets per level; `write_glb_levels` all levels in one glb; billboard clouds default; octahedral impostor in `crates/arbrume-lod/src/impostor.rs:1-4`. Growth stages: `--age`, `--growth-frames` (`docs/cli.md:15-21`). Seasons: not found as a feature (U). Collision proxy export: not found (grep of export and CLI); `arbrume_grow::Tubes` capsules exist for climbing (`docs/climbing.md:121`), could be reused.
- Risks: one author, 1 star, schema_version 0, never built or looked at by me; need an owner look on kelp/fern/palm output. Foliage textures: `crates/arbrume-texture` (U what ships).

### Tree Crafter (MPL-2.0) — verdict: port idea (data contract), file-level copyleft is GPL-3-compatible only through MPL section 3.3 (U legal check)
- `tree-baker/FORMAT.md:124-152` is a clean output contract: bark `COLOR_0` = (sway weight, sway phase, junction mask), leaf cards = parent limb's sway + flutter, clusters as `MultiMesh` buffers (16 floats per instance), `body_lod0/1/2.glb`, `canopy_shadow`, merged far crown. Species `species/*.json` (`meadow-oak.json:1-40`) is flat numeric JSON; only 4 species, all trees; created 2026-12-09, 0 stars. Determinism claimed ("same bytes"; `README.md`), sha256 in `tree-baker/src/sha256.rs`.

### Others
- SeedThree: nice references (38 real species, palm frond builder `docs/frond-builder.md`, coverage-preserving alpha mips `src/core/coverage-mips.js`), but needs browser WebGPU and bundled textures (licence of `assets/` not confirmed, U).
- foliage-lod: README shows the wind triple (bend, flutter, phase) and budgets; too small to adopt.
- Cosmo Tree Gen: 246 stars, requires Godot to run; GDScript; skip.

## What this means for our tool
1. Start from **Arbrume**: only candidate that is GPL-3 (we can fork and modify freely, no licence wall), already has species as TOML, kelp/coral/sponge/fern/palm/bamboo, a Habel wind table, graph-based LOD chains, octahedral impostor, CLI batch with a thread-independent seed. First step, before committing: owner builds `arbrume gen --species kelp_like.toml`, `fern_like`, `palm_like`, `oak_like --lods 3 --wind` and looks. Our bake then reads the glb levels and the wind extras; our own impostor capture can replace theirs.
2. Take from **Telperion** (MIT, allowed under GPL): the physical wind solver (`wind.rs`), capsule fitting (`colliders.rs`), and the skinned/instanced glb layout; use it as a quality reference for branching realism. Its 460-trait species space is richer but heavier to author than TOML.
3. Take from **Tree Crafter** the output contract idea (LOD, shadow proxy, merged far crown, wind in vertex colour) and from **Botanica** the breadth list (grasses, succulents, vines, fungi, flower types) as a to-do list, not as code.
4. Take from **AstrobotanyJS** forms and parameters for reef and fungal flora (curtain kelp, differential-growth ruffled kelp and brain coral, sea fans, giant mushrooms) as new `[foliage]`/architecture recipes for our fork; its JS code is not species-as-data.
5. Gaps no project covers: seasons (leaf colour / fall), explicit collision proxy in a GPL-3 pipeline, fungi as a first-class form, PivotPainter-style per-branch pivot textures. These stay on our slice.

## Open questions
- Does Arbrume build and look acceptable on Windows today (not run)? Its `docs/species.md` presets: how many are meshed and checked?
- Arbrume foliage cards: what leaf textures and alpha masks does it emit (`arbrume-texture`)? Unconfirmed.
- Telperion: can a custom `.values` file be loaded by a CLI or only by library call?
- MPL-2.0 plus GPL-3 for Tree Crafter code: confirm section 3.3 applies (no "Incompatible With Secondary Licenses" notice found in `LICENSE` boilerplate beyond the definition).
