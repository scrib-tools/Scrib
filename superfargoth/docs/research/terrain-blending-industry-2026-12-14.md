# Mesh-to-terrain blending in shipped games and engines: what is documented (2026-12-14)

Companion to `terrain-blending-2026-12-14.md` (Community Shaders and Godot are read there, not repeated). Every row below was opened
this run unless marked "snippet". Where nothing was found, it says so. Families: (a) mesh samples terrain material (VT/clipmap),
(b) screen-space/depth fade (dither, alpha, PDO), (c) baked geometry/vertex colour, (d) decals at the contact, (e) terrain
displaced or object merged into terrain, (f) triplanar/world-space shared material.

| Title | Family | How (pass, inputs) | Cost if published | Source |
|---|---|---|---|---|
| UE4/5 RVT mesh blend | (a) | Landscape (and meshes/splines/decals) write base colour, normal, roughness, World Height into an RVT; the mesh material reads it with a Virtual Texture Sample and blends (Blend Material Attributes, alpha from RVT height, parameters "Virtual Blend Height" and "Virtual falloff"). Epic: blending between primitives depends on sort order (no Z), store normals in world space. Mesh must sit inside the RVT volume. | Epic: YCoCg base colour +25 % memory plus sample/decode work; `stat virtualtexturing` gives ms but no figure published. No per-mesh number. | [Epic RVT doc](https://dev.epicgames.com/documentation/en-us/unreal-engine/runtime-virtual-texturing-in-unreal-engine); [community tutorial (Dowell)](https://andrewdowell.blogspot.com/2025/02/how-to-blend-assets-with-your-landscape.html) |
| UE4 distance-field + PDO dither ("Battlefront-style" community tool) | (b) | Mesh material uses mesh distance fields to find the ground, blends layers and dithers via Pixel Depth Offset. Soft edge only works with TAA. Author names an unnamed DICE/Frostbite game as inspiration; he did not publish its method. | Not published. Snippet only (Polycount, page not opened): distance-field nodes add 200+ instructions. | [Elliot Gray](https://elliot-gray-m2f9.squarespace.com/blog/ue4-terrain-blending); snippet: [Polycount](https://polycount.com/discussion/181140/unreal-4-terrain-blending-tool-inspired-by-star-wars-battlefront/p1) |
| CryEngine 5 "Terrain Layer Blending into Objects" | (b) | Terrain material gets Soft Depth Test (params Soft Depth Test Distance Ratio and Range); objects flagged FOB_ALLOW_TERRAIN_LAYER_BLEND (cvar `e_TerrainBlendingDebug` 0 = flagged only, 1 off, 2 all). Doc says "soft transition between terrain materials and objects (e.g. rocks or tree trunks)". Internals not documented. | Not published | [CryEngine docs](https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/36340007) |
| CryEngine 5 "Terrain Object Blending" | (e) | Entity with Mesh component set to "Integrate into Terrain" is copied into the terrain mesh at an early stage and becomes terrain (supports 3D terrain materials, overhangs). | Budget only: `e_TerrainIntegrateObjectsMaxVerticesNum` default 30000 vertices per terrain sector | [CryEngine docs](https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/29799251) |
| Unity HDRP Shader Graph sample "Material Projection" decal | (d)+(f) | Decal with triplanar projection of a material; Unity says it "can be used to apply terrain materials on to other objects like rocks so that they blend in better with the terrain". | Not published | [Unity Shader Graph sample doc](https://docs.unity3d.com/Packages/com.unity.shadergraph@14.0/manual/Shader-Graph-Sample-Production-Ready-Detail.html) |
| Activision "super terrain" (Advances 2023, Call of Duty) | (d), weak | Terrain, splined and volume decals; volume decals "work on any kind of geo, including terrain". The deck does not say they are used to blend meshes into ground. | Not published | [slides (text extracted this run)](https://advances.realtimerendering.com/s2023/Etienne%28ATVI%29-Large%20Scale%20Terrain%20Rendering%20with%20notes%20%28Advances%202023%29.pdf) |
| UE5 Nanite Landscape tessellation | (e) of terrain only | Landscape material displacement via Nanite tessellation; Epic docs say nothing about meshes blending into it. A Fab product ("Ground Blend") claims rock-to-ground blending; vendor claim only. | Not published | [Epic Nanite Landscape doc](https://dev.epicgames.com/documentation/unreal-engine/using-nanite-with-landscapes-in-unreal-engine) |
| Unity Book of the Dead | none confirmed | Terrain uses height-blended layers; rocks/debris were scattered with physics settling onto terrain. No mesh-terrain blend described. | n/a | [Unity blog](https://unity.com/en/blog/industry/book-of-the-dead-quixel-wind-scene-building-and-content-optimization-tricks) (search summary; page not opened) |

## Not found (do not cite as known)

- **DICE Battlefront 2015.** The slide deck text (SlideShare, 38 KB of text pulled this run) has no terrain/asset blending section: no
  "radiosity", "world space" or "blend into". A web-search summary claimed one ("terrain colour and normals applied to assets"); I could not
  reproduce it. Unconfirmed. The deck does cover texture-array detail shaders on assets.
- **Far Cry 5** (Advances 2018 deck text opened: no object-terrain blending; the terrain GDC talk itself is members-only), **Ghost Recon Wildlands**
  (GDC Vault listing only), **Horizon/Decima** (GPU placement PDF is over the 10 MB fetch limit; the 80.lv/search summaries do not mention blending),
  **Ghost of Tsushima**, **RDR2** (imgeself study opened: not covered), **Witcher 3/Cyberpunk** (only the GDC REDengine 3 landscape talk listing), **Assassin's Creed**,
  **UE Kite demo** (no Epic source for distance-field blends; only community threads), **Fortnite**: no source on mesh-terrain blending.

## Which family is most common?

Not established. No public source from a shipped AAA open-world team describes its mesh-to-ground blend (searches above returned nothing),
so a ranking would be a guess. What is documented is the *engine-level* offer: UE offers (a) RVT as the supported route and (b) PDO-dither
as the community route; CryEngine offers (b) a soft depth test plus (e) merge into the terrain mesh; Unity documents (d)+(f) a triplanar decal.
Plausible reasoning only: (a) wins in UE because RVT already exists for roads and landscape, (b) wins where there is no virtual texture.

## Fit for a forward renderer without virtual texturing

- (b) depth/height-band dither or soft test: no extra storage; our height clipmap supplies the ground height. Needs TAA/DLSS to look soft (Elliot Gray; our Low preset has none). Seen in CryEngine (soft depth) and the UE PDO route. Shows no terrain colour unless combined with (a).
- (a) works on a clipmap too (our macro-albedo clipmap is the same idea as an RVT) but is the route that looked "darkened base" for us; UE's version blends full material attributes, not only albedo.
- (f) triplanar world-space shared material and (d) a contact decal are the Unity-documented routes and need no terrain read; a forward decal pass needs depth.
- (e) merge into terrain (CryEngine) needs authoring and a vertex budget; it suits static ruins and cliffs, not per-frame cost.
- (c) baked skirts/vertex colour: not found documented in any opened source.

## Open questions

- Which family ships in Battlefront, Far Cry 5, Decima, RDR2: needs the DICE/Ubisoft slide PDFs read in full (the Guerrilla PDF could be downloaded with curl and run through `pdftotext`, as done for FC5 and Activision).
- CryEngine's Soft Depth Test internals (shader source, not docs).
- Any published ms for RVT mesh sampling.
