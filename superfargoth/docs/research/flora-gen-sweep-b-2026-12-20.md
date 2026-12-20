# Flora generation sweep B: industry bar, wind data, techniques, strange flora (2026-12-20)

Scope: industry tools, academic methods, Blender/Houdini open tools, non-tree flora. The GitHub tree-generator sweep (ez-tree, telperion, ...) is sweep A. Every claim cites a page read in this run; "U" = unverified. Clones are in `C:\Users\leogloglo\AppData\Local\Temp\claude\s\650848768793\scratchpad\flora-b\` (mtree, infinigen).

## 1. The bar

**SpeedTree Modeler v10 (Games pipeline)**
- Generators are node-based; wind is authored per generator (Wind:Apply picks the independently moving branch level) plus a Fan (wind source) object. [wind-games](https://docs.unity.com/en-us/speedtree-modeler/10/wind-games)
- Games wind has three levels: shared (whole model), branch (one or two levels), ripple (leaves/fronds move along vertex normals, noise driven). A Wind Wizard sets starting values. Same page.
- Export: UE4 `.st`/`.st9` (one draw call), Unity (one draw call), Runtime SDK, plus FBX/OBJ/USD/XML. Options: LOD grouping, smooth LOD, billboard LOD (N faces, optional top-down), texture atlas, vertex blends, vertex colour, bones (FBX/XML only), lightmap UVs, material variations baked. [games-export-options](https://docs.unity.com/en-us/speedtree-modeler/10/games-export-options)
- Billboard is the last LOD, fades in as the 3D tree fades out. [games-export-options](https://docs.unity.com/en-us/speedtree-modeler/10/games-export-options), [level-of-detail](https://docs.unity3d.com/speedtree-runtime-sdk/manual/level-of-detail.html) (U: only seen in search snippet).
- Seasons and collision export: not found in the v10 pages read. U.
- Runtime wind options are toggles: Global, Branch1, Branch2, Ripple, Shimmer, plus a per-instance independence factor (0 = identical, 1 = unsynchronised). [wind-shader-configuration](https://docs.unity.com/en-us/speedtree-runtime-sdk/10/wind-shader-configuration)

**UE 5.7/5.8 Procedural Vegetation Editor (experimental, plugin off by default)**
- PCG-based graph; output is a Nanite asset (instancing, GPU skeletal animation, voxels at distance). [PVE docs](https://dev.epicgames.com/documentation/unreal-engine/procedural-vegetation-editor-in-unreal-engine?lang=en-US)
- Nodes: Grower ("pseudo-botanical simulator": phyllotaxy, phototropism, gravity, bifurcations, auxin), Seed Generator, Graft Distributor/Palette (smaller skeletons on hosts), Extract From Image/Mesh, Mesh Builder, Trunk Texture Setup, Foliage Palette/Distributor, Export (generates wind data). Grower presets are data assets; trunk profiles are JSON arrays. Same page.
- 5.7 assets do not open in 5.8; Object Interaction (avoid/trim around meshes) is new in 5.8. No seasons, no documented LOD chain or collision proxy. Same page.
- Nanite Foliage: assemblies (static or skeletal parts, up to 65k instances), voxel clusters (bricks of 4x4x4, max 128), skinning instead of WPO, no LOD meshes needed. Limits: only global wind direction, no player collision. [Nanite Foliage](https://dev.epicgames.com/documentation/unreal-engine/nanite-foliage)
- Dynamic Wind: per-bone independent springs, bones grouped into simulation groups (trunk flag, sway frequency, max bend angle, tip falloff, flutter, ...). Imported from PVE, USD (a Dynamic Wind schema on the skeleton) or JSON; needs source geometry and skin weights to compute mass and drag area. Field-level JSON schema not documented. [Dynamic Wind](https://dev.epicgames.com/documentation/unreal-engine/dynamic-wind-for-nanite-foliage-in-unreal-engine)

**Houdini**: SideFX Labs Tree Tools are described as free and open source (branch and leaf generators). [ArtStation](https://sidefxlabs.artstation.com/projects/PoLJlo), [repo](https://github.com/sideeffects/SideFXLabs). Licence text not read, and headless (hython) use not confirmed: U. Do not assume a licence from the "open source" wording.

**Shipped games (sourced talks only)**: Horizon Zero Dawn placement is GPU, data-driven, deterministic, ecotope-based, 500+ asset types ([GDC 2017 slides](https://www.guerrilla-games.com/media/News/Files/GDC2017_VanMuijden_GPUBasedProceduralPlacementInHorizonZeroDawn.pdf), via search summary). That is placement, not tree authoring. Ghost of Tsushima: one wind sim drives trees, grass, cloth ([PlayStation blog](https://blog.playstation.com/?p=345372)); the talks are paywalled/unread ([GDC Vault](https://gdcvault.com/play/1027350/Blowing-from-the-West-Simulating)). RDR2 and Witcher 4: nothing sourced found. U. Unity's tree system: not researched. U.

## 2. Wind data

| Format | Per-vertex / per-asset data | Source |
|---|---|---|
| GPU Gems 3 ch.6 (hierarchical sway) | list of branch indices per vertex (own branch up to root), matching branch weights, optional parent blend ratio stored offline | [ch.6](https://developer.nvidia.com/gpugems/gpugems3/part-i-geometry/chapter-6-gpu-generated-procedural-wind-animations-trees) |
| Crysis (GPU Gems 3 ch.16) | vertex colour: R = leaf edge stiffness, G = per-leaf phase, B = leaf/branch stiffness, A = baked AO; main bend uses height; detail bend uses normal | [ch.16](https://developer.nvidia.com/gpugems/gpugems3/part-iii-rendering/chapter-16-vegetation-procedural-animation-and-shading-crysis) |
| Pivot Painter 2 (MTree export) | tex1: RGB pivot position, A hierarchy depth; tex2: RGB branch direction, A extent; UV2 = stem id lookup; optional leaf attachment and facing textures | [unreal.py:26-39](file:///C:/Users/leogloglo/AppData/Local/Temp/claude/s/650848768793/scratchpad/flora-b/mtree/python_classes/pivot_painter/formats/unreal.py), Epic page body not retrievable |
| SpeedTree | per-vertex wind weights and noise offsets, packed by SDK vertex packers; exact channel layout not in the pages read: U | [wind overview](https://docs.unity.com/en-us/speedtree-runtime-sdk/10/wind-overview.md) (search snippet) |
| UE Dynamic Wind / Nanite skinning | skeleton plus skin weights plus bone to simulation-group table; no wind vertex data | see section 1 |

What a generator must emit for hierarchical sway: (a) branch hierarchy id and depth per vertex; (b) pivot (branch base) and axis/extent per branch, so any shader can rotate around the pivot; (c) a per-vertex stiffness/weight (distance along branch, 0 at base to 1 at tip); (d) per-leaf/card phase and edge stiffness; (e) an independence/phase seed per instance (done at runtime); (f) optionally a bone skeleton with skin weights and group tags for skeletal wind. This matches all of the above and costs a few floats per vertex.

## 3. Techniques

| Technique | Forms covered | Open code and licence | Deterministic offline bake? |
|---|---|---|---|
| Weber-Penn 1995 | trees, conifers, shrubs | Blender Sapling (GPL) [docs](https://docs.blender.org/manual/en/3.0/addons/add_curve/sapling.html); Arbaro (GPLv2, so incompatible with GPLv3-or-later: idea only) [sf](https://sourceforge.net/p/arbaro); OpenAlea WP (CeCILL-C) [conda](https://anaconda.org/openalea3/openalea.weberpenn/manage) | Yes, pure parametric, seedable |
| Space colonization (Runions 2007) | crowns, roots, bushes, mangrove, corals/algae via attractors | Many small repos, licences mostly absent or unconfirmed; Infinigen has a working one at `src/infinigen/assets/objects/trees/tree.py:354` (BSD-3) | Yes, with a fixed seed |
| L-systems (L-Py) | any branching form, fungi, kelp fronds | L-Py, CeCILL (stated GPL-compatible) [lpy](https://github.com/fredboudon/lpy) | Yes |
| Palubicki 2009 self-organising | realistic competing crowns | no confirmed open code found: U | Yes if built |
| Stava 2014 inverse procedural | fit parameters to a mesh | no code found: U | n/a |
| Lee 2023 learned L-systems; TreesFormer 2026; Tree-D Fusion 2024; autoregressive trees 2025 | learned generation or reconstruction | papers only; no repo or licence seen [Lee23](https://www.cs.purdue.edu/cgvlab/www/resources/papers/Lee-ToG-2023-lsystem.pdf), [Tree-D](https://arxiv.org/abs/2407.10330v1), [AR trees](https://arxiv.org/html/2502.04762v1) | No: GPU models, weights; ideas only |
| Differential growth / reaction-diffusion / DLA | corals, brain coral, leather, kelp blades | Infinigen (BSD-3) `objects/corals/diff_growth.py`, `reaction_diffusion.py`, `laplacian.py` | Yes (Infinigen `FixedSeed`) |

DeepTree and "Rhizomorph" were not found in this sweep: U.

## 4. Open tools

| Tool | Licence and facts | Verdict |
|---|---|---|
| Modular Tree (GoodPie fork of MTree) | Addon GPL-3.0-or-later ([blender_manifest.toml:11](file:///C:/Users/leogloglo/AppData/Local/Temp/claude/s/650848768793/scratchpad/flora-b/mtree/blender_manifest.toml)), C++ core MIT (`m_tree/LICENSE.md`). Node graph; presets in `python_classes/presets/tree_presets.py`; Pivot Painter 2 export for Unreal (tested) and Unity (in progress), leaf cards via geo nodes. Core is a Bevy-free C++ lib with Python bindings (`m_tree/python_bindings`) | **Port idea and maybe link the MIT core**; Pivot Painter export is the reference wind layout. Headless not documented: U |
| Blender Sapling | GPL, bundled | Feed as offline tool or port Weber-Penn; headless U |
| Infinigen | BSD-3 ([LICENSE](file:///C:/Users/leogloglo/AppData/Local/Temp/claude/s/650848768793/scratchpad/flora-b/infinigen/LICENSE)). Needs Blender; asset factories seeded by `factory_seed`. Has `corals/`, `mushroom/`, `cactus/`, `monocot/kelp.py`, `underwater/seaweed.py`, `trees/tree.py`, `small_plants`, `tropic_plants`, `deformed_trees` | **Feed as offline tool for non-tree flora**, port parameters |
| proc-shrooms | Blender addon, licence not stated: U | Skip unless licence is found |
| SideFX Labs Trees | "free open source", licence unread | U, do not rely |
| Coralify, Grove, Mushroom Generator packs | paid or Gumroad | Ideas only |
| L-Py | CeCILL, Python | Feed as offline tool for L-systems if needed |

## 5. Strange flora

- Infinigen already generates all four showcase non-tree families with seeded factories: coral (11 factories: leather, table, cauliflower, brain, honeycomb, bush, twig, tube, fan, elkhorn, star; `objects/corals/generate.py:199-267`), mushroom (`objects/mushroom/generate.py:26`, cap + stem + growth), cactus (globular, columnar, prickly pear; `objects/cactus/generate.py:122-136`), kelp and seaweed (`monocot/kelp.py:27`, `underwater/seaweed.py:41`, differential growth). The paper describes differential growth for leather/table coral, dendritic crystal growth for cauliflower, Gray-Scott on an icosphere graph for brain coral, and a Bezier stem with wavy leaf meshes for kelp, all following one global current. [arXiv 2306.09310](https://arxiv.org/pdf/2306.09310)
- Underwater sway needs no new data format: same hierarchy weights as trees, driven by one current vector plus a slow wave. Marketplace kelp uses a wave modifier on stems and per-leaf twist [BlenderMarket](https://blendermarket.com/products/procedural-kelp-forest-environment) (vendor claim); Wētā uses vertex-varying weights for plant animation [paper](https://www.wetafx.co.nz/assets/Uploads/PDFs/plantsPaper.pdf) (snippet only).
- Generic cover: branching forms (mushroom trees, mangrove roots, ash shrubs, branching coral) = skeleton grower (space colonization or L-system) plus profile sweeps; blobs (caps, brain coral, cactus bodies) = SDF or differential growth meshes plus skinning to a short skeleton; fronds (kelp, fern) = a stem curve plus card or blade strips.

## 6. What this means for our tool

1. Core = a skeleton grower (L-system and space colonization, species as a text file of parameters and rules) plus a mesher, written in Rust (own code, deterministic from seed) with the MTree C++ core and Infinigen as references to port from, never as runtime dependencies.
2. Emit, per asset: mesh LOD chain (meshopt), octahedral impostor, alpha-card leaves, collision proxy (trunk capsules from the skeleton), and the wind layout of section 2. Prefer Pivot Painter 2-style (pivot, axis, extent, depth) plus stiffness and phase, since it is documented and tested in MTree. A bone skeleton export is optional.
3. Non-tree species run as other growers behind the same species file: mushroom (cap + stem profile), kelp/seaweed (frond strips on a stem), coral (differential growth or DLA mesh, offline only), cactus (columnar/globular profiles).
4. Infinigen is the one proven open source for all these forms; where Blender is acceptable offline, run it as a bake tool and import the result, with BSD-3 attribution.
5. Growth stages and seasons: neither SpeedTree docs read nor PVE docs show them; define them in our species format (age parameter in the grower, leaf colour/density curves).

## Open questions
- Does MTree run under `blender --background`? Not documented (`tests/blender/smoke.py` suggests scripted use): U.
- Palubicki and Stava reference code, SpeedTree vertex channel layout, SideFX Labs licence text, RDR2/Witcher 4 sources.
