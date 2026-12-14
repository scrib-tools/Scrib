# Terrain close-up relief and cheap anti-tiling: industry check (2026-12-14)

Research only. "Read" = opened in this run. "Snippet" = seen only as a search-result excerpt, not opened in full: treat as unconfirmed detail.
Dropped (no source found in this run): RDR2, Horizon ZD/FW, God of War, Ghost of Tsushima, Assassin's Creed, Snowdrop/Avatar, Skyrim/Fallout 4/Starfield (only a Fallout: New Vegas *mod* surfaced), Kingdom Come (CryEngine docs only, no game statement), Far Cry 5 (Advances 2018 deck read: no terrain content; GDC Vault abstract only, members-gated).

## 1. Close-up ground relief in shipped titles

| Title / system | Technique | Where / limits / cost | Source |
|---|---|---|---|
| Battlefield 3, NFS The Run (Frostbite 2), BF4 (Frostbite 3) | Terrain mesh from heightfield, 16x16 triangle-pair patches, constant projected triangle size. DX11: hull/domain tessellation, displacement **from the terrain heightfield itself**, factor from projected patch edge, "tries to maintain a constant screen-space triangle width". Fine detail (500-1000 samples/m) is shader splatting in the pixel shader, limited to 50-100 m | Real geometry for terrain, PC DX11 path. Detail layers are pixel-only | [Widmark GDC 2012 (read)](https://media.contentapi.ea.com/content/dam/eacom/frostbite/files/gdc12-terrain-in-battlefield3.pdf); [NVIDIA GDC14 names Frostbite 2/3 and H.A.W.X. 2 as tessellated terrain (read)](https://developer.nvidia.com/sites/default/files/akamai/gameworks/events/gdc14/GDC_14_From%20Terrain%20to%20Godrays%20-%20Better%20Use%20of%20DirectX11CantlayTatarinov.pdf) |
| Ghost Recon Wildlands | "Early in production we designed our terrain to handle foreground tessellation and displacement"; foreground uses up to 4 terrain textures per tile blended "with a random Tile"; foreground tess can be toggled on/off | Real geometry, terrain foreground. No triangle density or distance given | [80.lv article, Ubisoft tech env. director (read)](https://80.lv/articles/landscape-and-material-pipeline-of-ghost-recon-wildlands/); GDC 2017 talk abstract only ([vault](https://gdcvault.com/play/1024708/-Ghost-Recon-Wildlands-Terrain)) |
| The Witcher 3 | Terrain and water tessellation (DX11) per CDPR engine programmer; Gollent GDC 2014 deck has a terrain tessellation section | Snippet only (Scribd copy failed to open, certificate expired). Detail, density: unconfirmed | [search snippets: Scribd copy](https://es.scribd.com/document/369764097/Gollent-Marcin-Landscape-Creation-And), [GDC Vault](https://www.gdcvault.com/play/1020394/Landscape-Creation-and-Rendering-in) |
| Far Cry 5 | Abstract: GPU compute LOD, culling, stitching of height-field terrain; "procedurally generated cliffs and displacement geometry" | Abstract only; tessellation not stated | [GDC Vault (snippet)](https://gdcvault.com/play/1025480/Terrain-Rendering-in-Far-Cry) |
| UE5 Nanite landscape | Landscape material "can specify a displacement, which allows Nanite tessellation to work on the landscape"; needs up-to-date Nanite data (proxy rebuild) | Real geometry; engine feature, needs Nanite (not available to wgpu/Bevy). No density figure | [Epic docs (read)](https://dev.epicgames.com/documentation/en-us/unreal-engine/using-nanite-with-landscapes-in-unreal-engine) |
| Unity HDRP Layered Lit Tessellation | Vertex displacement from height maps, per-layer; tessellation fades between Start/End Fade Distance (metres) | Real geometry on meshes/terrain-as-mesh, DX11+ hardware tessellation. Fade-distance text from the general Tessellation page | [HDRP docs (snippet)](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@13.0/manual/Tessellation.html), [Layered Lit Tessellation](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.0/manual/layered-lit-tessellation-material.html) |
| Unity Shader Graph terrain (6.3) | "Layer Hex Parallax" / "Layer Parallax" types. Unity: parallax + hex "increases the texture sample count by a LOT"; for Parallax "we recommend against using this, or if you need to use it, only use it for one layer" | POM on terrain is a per-layer option with a stated warning | [Unity docs (read)](https://docs.unity3d.com/Packages/com.unity.shadergraph@17.3/manual/Shader-Graph-Sample-Terrain-Layers.html) |
| CryEngine (Kingdom Come uses it: unconfirmed here) | POM and tessellation+displacement are engine features; CE5 docs: POM "PC on High/Very High only", offset bump mapping elsewhere (consoles); CE3 terrain tutorial adds a displacement map with POM to a terrain layer | Engine docs, not a game statement. Snippets only (page bodies truncated on fetch) | [POM](https://cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/29450125), [terrain textures](https://www.cryengine.com/docs/static/engines/cryengine-3/categories/1114113/pages/15008665) |
| Fallout: New Vegas | Terrain POM exists only as a community mod | Not a shipped feature | [Nexus (snippet)](https://www.nexusmods.com/newvegas/mods/92708) |
| POM cost, general | Epic: POM "very expensive and generally shouldn't be used everywhere" | | [UDN (snippet)](https://udn.epicgames.com/Three/DevelopmentKitGemsParallaxOccludedMapping.html) |

**Result.** Sourced real-geometry terrain: Frostbite (BF3/BF4), Ghost Recon Wildlands, Witcher 3 (snippet), UE5 Nanite landscape, HDRP. Sourced terrain POM: only engine options (Unity per-layer, CryEngine PC-high); no shipped title confirmed. Matches the earlier pass: no shipped POM terrain found. None of the sources gives a metres-per-vertex figure for close-up displacement; only Frostbite gives a rule (constant screen-space triangle width).

## 2. Hex tiling: Mikkelsen reference vs ours

Reference read: [mmikk/hextile-demo](https://github.com/mmikk/hextile-demo) `hextiling.h` (cloned, 221 lines) and `hextiling_rws.h`; paper text read from [JCGT 11(3) 2022](https://jcgt.org/published/0011/03/05/paper.pdf). Ours: `superfargoth/crates/sf_terrain_bevy/src/shaders/surface.wesl`.

| Item | Reference | Ours | Cost effect |
|---|---|---|---|
| Hash | `hash()` hextiling.h:39-44: one 2x2 mat-mul + `sin` + frac, 2 outputs (offset). Rotation angle from integer arithmetic of the vertex id, `LoadRot2x2` :162-176 | `hex_hash3` surface.wesl:120-130: 3 rounds of u32 multiply/xorshift, 3 outputs (angle + offset) | Ours more integer ALU per tap; reference's is lighter but sin-based and precision-unsafe |
| Periodicity | None (RWS variant :1-8 of rws.h only keeps fractional precision) | `hex_wrap_vertex` :109-118, 2 `floor_div_i` per tap, plus `round(1024/tiling)` and `pq`/`pr` setup in `hex_grid` :145-152 per call | **Extra over reference**, per tap and per grid |
| Weights | `pow(w, 7)` times `Dw` (luminance or derivative falloff, `g_fallOffContrast` 0.6), normalise, optional `Gain3` when r != 0.5 (hextiling.h:93-99, 141-148) | `pow(w, contrast=7)`, normalise, prune < 0.002, normalise again (:176-181); no `Dw`, no gain | Ours fewer ops per pixel; pruning saves taps. Same exponent (lib.rs:341) |
| Taps | 3 per texture (colour, normal; roughness "same approach as colour") | 3 per texture x 3 arrays = up to 9 `textureSampleGrad` per projection (:216-224, 239-251) | Same as reference per texture. Unity quotes **9 samples/layer hex (CNM), 6 (CSNOH)** |
| Multiplier | One call per material | `sample_projection` per layer (up to 4) and, for triplanar layers, up to 3 projections (:288-289, :322-336): up to 27 taps/layer, 108 over 4 layers | **Main multiplier; no reference equivalent** |
| Normals | Rotate derivative back per tap, blend derivatives | Rotate xy back (:243-247), blend, normalise | Comparable. Reference paper: rotation only possible without histogram preservation |
| Hashes per layer | Shared for all textures of a call | `hex_hash3` per tap includes `layer_id`, so per layer re-hashed; `hex_grid` per layer because `tiling_m` differs | A shared grid is possible only for layers with equal tiling |

Paper advice (read): alpha=7, beta=0.6 "good choices in general"; for r "a conservative choice is in the range [0.65, 0.75]"; ramp off (r=0.5) for normal maps; roughness sampled like colour. No timing numbers in the paper. Heitz and Neyret: 3 fetches per pixel (snippet, [summary](https://rivten.github.io/posts/2018-07-07-tldr-noise-histogram)). Unity ships hex as one of several layer types: Simple 3 samples, Rotation 7, Procedural 6, Hex 9 (CNM); "Hex ... is the most effective method for removing terrain tiling artifacts" but "costs a bit more" ([Unity docs, read](https://docs.unity3d.com/Packages/com.unity.shadergraph@17.3/manual/Shader-Graph-Sample-Terrain-Layers.html)). Unreal ports (Hextile for Unreal, MIT) exist; no cost figure found.

## 3. Standard routes (ranked by how common in sourced titles)

**(a) Centimetre relief without tessellation shaders**
1. Dense near geometry from heightfield data plus layer heights (Frostbite BF3 sources displacement from the terrain heightfield; Wildlands, Witcher 3, Nanite, HDRP displace real vertices). Our CDLOD 0.25/0.125 m rings within 64 m (terrain.md "Detail displacement") are the compute-free equivalent: same family, no sourced game gives a finer figure. Frostbite's rule to adopt as a check: constant screen-space triangle width.
2. Normal map + offset bump (CryEngine OBM, the console fallback): cheap; this is what we have past 64 m.
3. POM: engine option only (CryEngine PC high; Unity per layer with an explicit warning). No shipped title sourced.

**(b) Cheap anti-tiling** (derived from the diff and Unity's layer menu, not a shipped-title measurement)
1. Per-layer choice: hex only on layers that need it (large uniform ones), a 2-tap rotate/procedural break-up on others (Unity ships exactly this menu at 5-7 vs 6-9 samples).
2. Plain (non-hex) side projections on triplanar layers: removes up to 2/3 of taps on cliffs. Hoist per-layer `hex_grid` setup and the hash/wrap out of the per-pixel path (hash per vertex id is pure arithmetic; a small lookup table or cheaper hash replaces `hex_hash3` + wrap).
3. Macro variation + distance UV scale (universal, our spec table) and fade hex off with distance where taps agree after mip selection.

## Open questions
- Witcher 3 and Far Cry 5 terrain tessellation details are unconfirmed (slides not opened).
- No triangle density in metres for any shipped terrain; no GPU ms figure for hex tiling beyond Unity's sample counts.
- Measure which of the 108 taps/pixel worst case actually occurs on the walk (not done here).
