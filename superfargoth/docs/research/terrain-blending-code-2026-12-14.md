# Mesh-to-terrain blending: readable implementations (2026-12-14)

Companion to `terrain-blending-2026-12-14.md` (Community Shaders @ dd2677f, not redone). Clones in the session scratchpad
(`.../scratchpad/r/`), shallow, read this run. "Read" = I opened the cited lines; "snippet" = only a search/web summary.

## Table

| Project | Licence | Engine | Technique (one line) | Key file:line | Last commit | Portable? |
|---|---|---|---|---|---|---|
| [bad3p/TerrainBlending](https://github.com/bad3p/TerrainBlending) | MIT (LICENSE) | Unity built-in RP, 2019 | Object shader samples the terrain heightmap, normal map, splat control and 4 layers at its own world XZ, shades "the terrain" with the same BRDF, then `lerp(terrainColor, objectColor, smoothstep(start,end, posY - terrainY))` | `Assets/TerrainBlending/Shaders/TerrainBlendedStandard.shader:123-135` (UV, height, normal lookups), `:305-327` (splat mix), `:346-350` (deltaHeight), `:422` (final lerp) | 2019-12-23 (dead) | **Yes, as the design** (code is Unity CG; ~120 lines of logic). Lerp is on lit colour, we would lerp PBR inputs instead. |
| [turanszkij/WickedEngine](https://github.com/turanszkij/WickedEngine) | MIT (`LICENSE.txt`) | Own engine, C++/HLSL, DX12/Vulkan | Screen-space: primitive-ID buffer -> edge map (`mesh_blend_prepareCS`) -> jump-flood expand (`mesh_blend_expandCS`, steps 64..1, `wiRenderer.cpp:18725`) -> resolve pass mirrors colour across the seam, depth-distance weighted | `WickedEngine/shaders/mesh_blend_prepareCS.hlsl:74-99`, `mesh_blendPS.hlsl:26-61` | 2026-12-14 (active) | Possible, heavy: needs an ID target, 3 passes, TAA/DLSS ordering. Seam-only (no ground material continuation). |
| [realdegrees/meshblend](https://github.com/realdegrees/meshblend) | MIT (LICENSE) | Unity 6 URP 17.3, Render Graph | Wicked's JFA seam search plus ground-group priority: rock fades into ground, ground keeps its colour; band width from surface angle; world-anchored ragged edge; SSAO fix | `Packages/com.realdegrees.meshblend/Runtime/Shaders/MeshBlend.shader:5-21` (pass design), README "How it works" l.101-119 | 2026-11-19 (active) | Same as Wicked, plus the ideas (priority, angle-scaled band). Credits Wicked, MIT. |
| [Firerabbit "Terrain Mesh Blending with Dithering"](https://godotshaders.com/shader/terrain-mesh-blending-with-dithering/) | MIT (page) | Godot 3 | Rock samples a heightmap; below-ground-ish fragments get `DEPTH += 0.01` where a 4x4 Bayer value beats the blend factor, so the rock dithers into the ground | whole shader (35 lines), `fragment()` | unknown | No. Writes `DEPTH` in the fragment (kills early-z, conflicts with our depth prepass), no colour blend, author lists shadow artifacts. |
| Firerabbit "Mesh Blending with Alpha" ([page](https://godotshaders.com/?p=4228)) | MIT (page) | Godot 3 | Alpha-fade near the scene depth texture (soft particles); reads `DEPTH_TEXTURE` with `UV` not `SCREEN_UV`, so it looks buggy | page code | unknown | No: transparent pass. |
| [Kmitt91/mesh_terrain_blending](https://github.com/Kmitt91/mesh_terrain_blending) (+ Godot 4.3 port by waffleawt) | MIT shaders (meshes personal-use only) | Godot 3.3/4 | Not terrain-aware: mixes two triplanar texture sets by a world-space plane distance `dot(p, n)` and a mask | `object_terrain_blending/shader/basic_blending.gdshader:56-68` | 2021-10-01 | No: no terrain lookup. |
| [edelweiss-games/unity_terrain_mesh_blending](https://github.com/edelweiss-games/unity_terrain_mesh_blending) | MIT | Unity | Renders a heightmap+normal of the terrain near the player, averages mesh normals with it (README only; `.cs` not read) | `TerrainHeightMap.shader:41-46` | 2020-04-22 (dead) | Normal-only; idea at best. |
| [sotal1234/good-meshblend](https://github.com/sotal1234/good-meshblend) | MIT + Unity Companion Licence parts (`LICENSE.md`) | Unity 6 URP | "Live Terrain Blend": terrain layers onto receiver meshes, BVH surface transfer (README only) | n/a (not read) | 2026-11-26 | Mixed licence: ideas only. |
| [Spartan Engine](https://github.com/PanosK92/SpartanEngine) | **Spartan Licence 2.0: royalty above $1M revenue, source-available** (`license.md:1-70`) | Own engine, HLSL | In the prop's G-buffer shader: heightfield sample (triangle-exact) -> ground Y and normal -> weight from `groundY - posY` with noise and sharpness -> resolve the terrain layer material at the *ground* point with a top-down UV slid along the face -> lerp albedo/roughness/metal/AO, and bend the normal to the ground normal with a wider "fillet" weight | `data/shaders/common_terrain.hlsl:1645-1783` (ground, weights), `:1784-1883` (evaluate), `data/shaders/g_buffer.hlsl:2040-2090` (use) | 2026-12-14 (active) | **Not usable as code** (not GPL-compatible). Source public: read for ideas only. Same design as bad3p, better in detail. |
| [kurtkuehnert/bevy_terrain](https://github.com/kurtkuehnert/bevy_terrain) | MIT/Apache | Bevy | Only LOD blend (`Blend`, `compute_blend`, `src/shaders/render/fragment.wgsl:3-43`); no object blend found by grep of `blend` | n/a | 2024-07-17 | No object blend exists. |
| plumesplat 0.1.1 (docs.rs) | crate licence unchecked | Bevy | 4-layer vertex splat with height blend, `blending.wgsl`; layer-to-layer only | docs.rs source | n/a | No object blend (snippet). |
| Terrain3D, HTerrain | MIT | Godot | No object-blend feature found in docs/search (snippet, source not read) | n/a | n/a | Unconfirmed. |
| CRYENGINE "Terrain Layer Blending into Objects" | CRYENGINE licence (not OSS-compatible) | CryEngine 5 | Docs: soft depth test with "Soft Depth Test Distance Ratio/Range", flag `FOB_ALLOW_TERRAIN_LAYER_BLEND`, cvar `e_TerrainBlendingDebug` (search snippet; page body was truncated, not read) | n/a | n/a | Concept only; same family as Community Shaders. |
| alandtse/open-shaders | fork of CS | Skyrim | Same TerrainBlending depth technique (search snippet) | n/a | n/a | Already covered. |

Not found: any Bevy/WGSL implementation, any UE open sample (UE's RVT blend is source-available under the EULA, not read).

## Best to adapt

1. **In-material height-delta blend (bad3p design, Spartan's refinements as ideas).** Fits us best: no extra pass, no depth change,
   prepass/TAA/DLSS unaffected, works on batched bindless statics.
   Port: a `MaterialExtension` fragment hook on the static StandardMaterial path. After building the `PbrInput`, before lighting:
   sample the clipmap height at `world.xz` (pick the level by distance as the terrain does), `d = world.y - h`,
   `w = smoothstep(0, band, band - d)` shaped by one tunable pair (band, sharpness), plus a world-anchored noise term.
   Resolve ground albedo/normal/roughness from the clipmap layer weights + macro albedo (reuse the terrain's own function,
   as Spartan insists, otherwise a ring shows), lerp `base_color`, `perceptual_roughness`, `metallic`, AO, and bend `N` towards the
   ground normal with a wider weight. Needs: clipmap textures in a bind group visible to the static material, a per-material
   `blend_band` field (data), a shared WGSL import of the terrain shading. Risk: cost (terrain layer fetches on every prop pixel in the band; gate by
   `d < band` branch), prepass material variant must not diverge (colour only, so fine).
2. **Screen-space JFA seam blend (Wicked MIT, realdegrees MIT).** Fallback if the in-material path cannot see prop-to-prop or
   prop-to-skirt seams, or for buildings with ground meshes. Port: ID target in the main pass (or visibility from the prepass),
   3 compute passes, a resolve after opaques and before TAA. Cost is resolution-bound. Only seam softening, no ground continuation,
   and mirrored pixels interact with TAA history. Larger job than 1; do 1 first.
3. Community Shaders' dual-depth approach is already documented; the Godot dither-depth shader is not recommended.

## Open questions

- Does our static material path already have per-fragment access to the clipmap height/weights (bind group, view-dependent level)?
- Normal fillet and the layer resolve on a facade: top-down UV smears (Spartan notes this at `common_terrain.hlsl:1822-1830`); do we want triplanar for ground resolve?
- Spartan's licence is royalty-based: confirm the owner treats it as read-only reference.
- Not read: edelweiss `.cs`, good-meshblend shaders, CryEngine article body, Terrain3D/HTerrain sources.
