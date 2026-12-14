# Mesh-to-terrain blending: how shipped games and the Skyrim mod do it (2026-12-14)

## 1. Nexus mod 147616

- nexusmods.com returns HTTP 403 to fetches. Search result (owner session, 2026-12-14): a Skyrim SE terrain blending shader
  that smooths hard seams such as a desert edge meeting grass or a cliff meeting the ground, no configuration, settings
  edited in `DepthBlend.hlsl`, clashes with snow-masking mods where snow crosses intersecting terrain meshes
  (<https://nexusmods.com/skyrimspecialedition/mods/147616>). `DepthBlend.hlsl` is Community Shaders' Terrain Blending
  file (below), so 147616 builds on that technique; its own changes were not read.
- The Skyrim feature that does mesh-into-terrain blending is **Community Shaders "Terrain Blending"** (Nexus 157076 per its ini).
  Source read: <https://github.com/doodlum/skyrim-community-shaders> @ dd2677f (cloned this run):
  `src/Features/TerrainBlending.cpp`, `features/Terrain Blending/Shaders/TerrainBlending/DepthBlend.hlsl`,
  `package/Shaders/Lighting.hlsl`. Whether 147616 is this feature or a derivative: unknown.

### How Community Shaders does it (code facts)

1. **Two depth buffers.** In the depth prepass hook (`Main_RenderDepth::thunk`, TerrainBlending.cpp:255-299) the game renders its
   prepass; terrain draw calls within 1024 units of the eye (cpp:309-315) are run **twice** (cpp:323-325). One run goes
   into a private `terrainDepth` DSV (cpp:153), the other into the main depth with a vertex shader that adds `+10.0` to clip z
   (`TerrainShaderHacks` cpp:148-152; `Utility.hlsl` `OFFSET_DEPTH`). So the main depth keeps terrain pushed back and objects
   that sink into the ground still win the depth test.
2. **Compute merge.** `DepthBlend.hlsl:8` is `min(MainDepth, TerrainDepth)` written to R32F and R16 textures (the "blended depth"
   later passes read). One full-screen dispatch (cpp:200-216).
3. **Terrain redrawn as a blend layer.** Terrain passes are deferred into a list (cpp:329-333), then replayed in
   `RenderTerrainBlendingPasses` (cpp:348-416) with alpha blending ON and a depth state of LESS_EQUAL with write
   (cpp:122-127, 385-391), then objects flagged with an unused shader flag (cpp:336) are drawn with test-equal.
4. **The blend itself is in the object's own pixel shader**, `Lighting.hlsl:944-957`:
   `blendFactorTerrain = saturate((linear(terrainDepth) - linear(pixelDepth)) / 10.0)`, forced to 1 where
   `input.Position.z == depthSampled`. The terrain-depth texture is bound at t55 (cpp:371,
   `TerrainBlending.hlsli:5`). The factor is written to the **alpha of every G-buffer target** (`Lighting.hlsl:2895-2900`,
   deferred path only), so the hardware alpha blend lerps the object's albedo, normal, specular, reflectance with the terrain's
   G-buffer already in those targets. Band = 10 world units of view-ray depth difference. No noise or dither in this feature.
5. Side effect: it forces `bEnableLandFade` off (cpp:139-141). Cost: no number published in the repo or snippets. Unconfirmed.

Why it reads as blending: the terrain's real lit G-buffer (albedo, normal, roughness) shows through the object's lower band,
and the object's silhouette at the contact line is dissolved by alpha rather than cut by a depth intersection.

## 2. Other techniques

| Technique | Pass | Needs | Cost | Why it reads as blending |
|---|---|---|---|---|
| CS Terrain Blending (above) | prepass (2 terrain depths + CS min) then alpha-blended re-draw into G-buffer | deferred G-buffer, re-draw of terrain + flagged meshes | not published | terrain G-buffer lerped under object, depth-gap band |
| Godot "Terrain Mesh Blending with Dithering" | object fragment shader, writes `DEPTH` | heightmap texture of terrain, world XZ lookup | not published | mesh dissolves into terrain by dithered depth push (4x4 matrix); **no terrain colour sampled**, so it hides the seam only, mesh keeps its own albedo. Source: <https://godotshaders.com/shader/terrain-mesh-blending-with-dithering/> |
| UE RVT mesh blend | RVT written from landscape (+ meshes as decals); mesh material samples RVT | RVT volume, per-mesh material change, World Height/normal outputs | Epic: YCoCg base colour +25 % memory plus sample/decode cost; no per-mesh number. <https://dev.epicgames.com/documentation/en-us/unreal-engine/runtime-virtual-texturing-in-unreal-engine> | mesh samples terrain colour and fades by height above terrain. The Epic page does not itself describe mesh-samples-RVT; that part is from our own 2026-10 attempt, not re-verified. |
| DICE Battlefront | not read | not read | not published | Search snippet: slides have a "terrain/asset blending" section and terrain radiosity projected on assets; method unconfirmed. <https://ea.com/frostbite/news/photogrammetry-and-star-wars-battlefront> (slides not opened) |
| CryEngine Terrain Object Blending / Layer Blending into Objects | not read | pages truncated by fetch | not published | unconfirmed. <https://www.cryengine.com/docs/static/engines/cryengine-5/categories/23756816/pages/29799251> |
| Unity BotW depth blend, MicroSplat Mesh Terrains | not read (403 / no internals found) | | | unconfirmed |
| Far Cry 5, Horizon/Decima, Tsushima, Nanite mesh terrain blend | no source found this run | | | unconfirmed, dropped |

## 3. Bevy / wgpu

No crate or repo for mesh-terrain blending found (searched web; crates found were plain terrain plugins: `bevy_mesh_terrain`,
`bevy_terrain`, no blending mention). Full GitHub code search not run: unconfirmed that none exists.

## Recommendation (forward+, prepass, batched statics)

1. **CS-style depth-band alpha blend over the terrain's own colour, adapted to forward** (best match for "reads as blending").
   Needs a terrain depth texture (terrain drawn into its own depth, once, in or beside the prepass; the terrain is already a
   separate draw) and a way for objects to know terrain colour at the pixel. In forward, sample the existing macro-albedo/layer
   clipmap at the fragment's world XZ instead of a G-buffer, only for a flagged "ground-contact" static set and only where
   `viewDepth(terrain) - viewDepth(pixel)` < band. Drivers: one extra terrain depth target (full-res R32F), per-fragment clipmap
   taps in the contact band only, alpha-to-coverage or dither instead of true blending (batched statics stay opaque).
   Risk: extra material variant for statics (the thing that cost 10-13 ms before; must stay one shared bindless material
   variant, switched by a flag, not per part); view-ray depth band is camera-angle dependent.
2. **Height-above-terrain band in the object material, with dithered depth/discard plus terrain-colour fade** (Godot shader
   family, using our height clipmap rather than a heightmap texture). Drivers: one height tap + one albedo tap per fragment
   in the band, no extra pass. Risk: needs the same material variant as (1); without colour fade it is only a dithered seam, which
   is probably what the owner read as "darkened base" when we tinted only.
3. **Geometry-side: skirt/ground-contact decal meshes** (not researched in this run; no source): a terrain-textured flange
   mesh baked per static, no per-frame cost. Listed as an option only.

## Open questions

- Identity and technique of Nexus 147616 (needs a logged-in browser or its file list).
- Cost numbers for CS Terrain Blending (its profiler pass `TerrainBlending::DepthBlend` exists, cpp:213).
- DICE and CryEngine method text (open the slides / CryEngine page past offset 100000).
- Does the 10-unit view-ray band hold for steep cliffs; CS flags meshes by a per-mesh bit (cpp:336), which we would map to a record field.

## Plan (owner session, 2026-12-14, after the industry and code passes; awaiting the owner's go, not a spec yet)

Sources: this file (Community Shaders), `terrain-blending-industry-2026-12-14.md` (engines), `terrain-blending-code-2026-12-14.md`
(open code). Shipped AAA teams publish nothing on it (Battlefront, FC5, RDR2 decks opened: nothing). What is documented:

| Family | Who | Shows the real ground? | Needs TAA | Fits us |
|---|---|---|---|---|
| (a) mesh resolves the ground material under it, lerps all PBR inputs before lighting | UE RVT (Blend Material Attributes: colour, normal, roughness, height), bad3p/TerrainBlending (MIT), Spartan (read-only licence) | yes, lit like the mesh, same light as the terrain | no | yes: our clipmaps hold heights and layer weights, no virtual texture needed |
| (b) depth / height band, dither or blend so the terrain behind shows through | Community Shaders (deferred G-buffer blend), CryEngine 5 soft depth test, UE distance field + pixel depth offset | yes (CS) / edge only (dither) | yes for dither | yes, but noisy without TAA (Low preset) |
| (c) screen-space seam softener (jump flood) | WickedEngine, meshblend (MIT) | no, mirrors colours across the seam | interacts with TAA | heavy, seams only |
| (d)/(f) decal or triplanar terrain material on the mesh | Unity HDRP material-projection decal, Activision volume decals | yes if the same material | no | needs a decal pass |
| (e) mesh merged into the terrain mesh | CryEngine "Integrate into Terrain" | n/a | no | authoring + vertex budget |

**Our 2026-10 attempt was family (a) done halfway:** only the coarse macro albedo, no layers, normal or roughness, so it read as
a dark rim (Spartan's notes warn of exactly this ring); and one material per part (10-13 ms). The fix is family (a) done fully.

**Recommendation: (a) full, plus an optional (b) edge.**
- **What blends:** every exterior static where it meets the ground (houses, walls, ruins, rocks, cliffs, tree trunks, roots);
  out: groundcover, characters. Opt-out per kind of object as data.
- **How:** in the static's shader, after the material inputs and before lighting: height above terrain `d = y - H(xz)` from the
  height clipmap (1 tap). Only when `d < band`: resolve the ground the terrain's own way (layer weights + the splat layers with
  the terrain's height blend, terrain normal, roughness; one shared WESL import from `sf_terrain_bevy`, the same function the
  terrain uses, so no ring) and lerp colour, normal, roughness, AO by a smoothstep weight with world-anchored noise on the
  edge. Normal bent toward the ground over a wider band (Spartan's fillet). Vertical faces sample the ground triplanar.
- **Optional edge (b):** a dithered fade of the last centimetres where TAA/DLSS is on, to hide the geometric seam line.
- **Batching kept:** one shader path for all statics in the vendored `bevy_pbr` (shader def), clipmaps bound once per view,
  per-static flag/band in bindless material data. No new material, no new batch.
- **Cost drivers (estimate, measured later):** 1 height tap per static fragment near the camera; ~30-48 taps (the terrain's
  own surface cost) only in band pixels, a few % of the screen. Render thread ~0.
- **Live switches:** `terrain.blend.enabled` (A/B arm, per preset), `terrain.blend.band_m` (Guess 0.3), `terrain.blend.normal_band_m`,
  `terrain.blend.noise`, `terrain.blend.edge_dither` (on only with TAA/DLSS), `terrain.blend.max_distance_m` (Guess 80).

**Slices (one building agent):** 1 spec section in `terrain.md` replacing "Object-terrain blending (removed)", with this comparison;
2 core shader path + bindings + switches + headless tests (switch changes the key/uniform; batch count unchanged); 3 test scene
(wall, rock, tree, cliff sunk into two ground layers on a slope; panel on/off, band slider) + visual-check, owner look;
4 `perf ab` Balmora + West Gash.

**Left open:** Guerrilla (Decima) slides over the fetch limit, Wildlands/FC5 terrain talks members-only, CryEngine soft-depth
internals: none would change the family choice.
