# Terrain parallax occlusion mapping (POM): research, 2026-12-14

Question: how do shipped engines and tools do parallax or displacement on height-blended multi-layer terrain, and what
fits our shader at a bounded cost. Research only; nothing built or measured. "Unconfirmed" = no source opened this run.

## Our terrain today (read this run)

- `surface.wesl:504-536`: within `detail.x` m, pass 1 reads each layer's height (`layer_height`, `surface.wesl:263-284`:
  up to 3 hex taps of `albedo_height_array.a`, up to 4 layers = up to 12 taps), blends by height (`:521-523`), pass 2
  runs `sample_layer` only for surviving layers (3 arrays x up to 3 hex taps = 9 taps per layer, more on steep slopes).
  Rough near-camera total: ~30 taps (2 survivors) to ~48 (4 survivors), my arithmetic from the code.
- UV is planar world XZ divided by `layer_tiling(id)` (`surface.wesl:266`); the terrain has no mesh tangents. The frame
  is world X / world Z / `n_geo` (`terrain.wesl:130-148`). All fetches are `textureSampleGrad` with explicit derivatives.
- Geometry already has a detail displacement: CDLOD adds 0.25 m and 0.125 m levels within ~64 m, heights from the layers'
  height channels, amplitude per layer `displacement_m`, default 0.05 m (`terrain.md:127-136`, `params.rs:110,127`,
  `common.wesl:315`). A POM pass overlaps this near the camera: it must use its own depth field, not double-apply.
- The output `height` (`surface.wesl:458-596`) feeds puddle fill; the snow raise tilts the lighting normal only
  (`terrain.wesl:139-146`).
- The vendored Bevy POM (`vendor/bevy_pbr/src/render/parallax_mapping.wesl:40-148`): `parallaxed_uv(depth_scale,
  max_layer_count, max_steps, uv, Vt, slot)`. It is steep parallax + either relief binary search or one-tap POM
  interpolation, depth convention 1 = deep, layers from 1..max by view steepness (min 25% / 4), grazing fade
  `smoothstep(0.05,0.25,|Vt.z|)`, `1/max(|Vt.z|,0.35)` clamp, offset centred on 0.5. It is NOT reusable as a call: it
  reads one bound `depth_map_texture` through `sample_depth_map` (`:11-36`) and needs tangent-space `Vt`. The algorithm
  copies cleanly into a terrain version whose height callback is "one hex tap of one array layer" (WGSL has no function
  pointers, so it is a copy, not an import). It samples with `textureSampleLevel` because DX12/FXC rejects gradient
  instructions in variable loops (`:12-21`); `textureSampleGrad` with our derivatives is the terrain equivalent.

## What others do (sources opened this run)

| Engine / tool | Terrain technique | Multi-layer height | Limits | Source |
|---|---|---|---|---|
| UE landscape (material POM) | Per-material POM node; community only | Forum: per-layer POM then lerp (cost x layers); max-blend = 2 fetches/step (hard edges, drift); height-lerp = 4 fetches/step (invented in-between heights); weightmap per step is exact but slowest; weightmap sampled twice before loop and interpolated saved ~9% (512 maps) to ~20% (4K) with some drift; "no realistic way to blend more than two layers seamlessly without multipass". Test used 4-32 steps + 8 shadow steps. Landscape has no texture objects, so node blending is awkward | none stated | [UE forum "Blending POM"](https://forums.unrealengine.com/t/blending-pom/77568) |
| UE RVT + POM | A Fab landscape POM material states RVT is unsupported because parallax depends on the view | n/a | n/a | via search result for [Fab listing](https://www.fab.com/listings/81eca53c-a162-4377-ac1b-aa47aaaf4041) (listing text not opened: weak) |
| UE5 Nanite landscape displacement | Real tessellated displacement, along the normal only; bugs with scaled landscapes (UE-367789, still in 5.8); PDO causes holes in Nanite landscape | height from material | needs Nanite landscape build | [forum 5.8 report](https://forums.unrealengine.com/t/nanite-tessellation-pushes-displacement-in-the-wrong-direction-on-landscapes-with-z-scale-ue-367789-still-in-5-8/2845653), search result only |
| Unity HDRP TerrainLit | Height-based blend only (greatest-height layer, Mask Map blue); no parallax or tessellation documented on TerrainLit. Parallax needs Shader Graph | n/a | n/a | [HDRP Terrain Lit](https://docs.unity3d.com/Packages/com.unity.render-pipelines.high-definition@17.1/manual/terrain-lit-material-inspector-reference.html) (via search; not opened) |
| Unity Shader Graph terrain samples | "CSNOH Parallax Height" uses parallax with layer parallax per layer; hex parallax variant "extremely expensive", not for production | per-layer | none stated | [Unity sample terrain shaders](https://docs.unity3d.com/Packages/com.unity.shadergraph@17.3/manual/Shader-Graph-Sample-Terrain-Shaders.html) |
| Godot Terrain3D | No POM; heightmap drives vertices and normals only. 5-20 lookups/pixel by distance; height blend as final weight step | n/a | n/a | [Terrain3D shader design](https://terrain3d.readthedocs.io/en/stable/docs/shader_design.html) |
| Far Cry 4/5 | FC4: Adaptive Virtual Texture, 10 km world, 10 texels/cm. FC5: GPU LOD terrain, "displacement geometry" (abstract only) | n/a | no POM claim found | [FC4 AVT](https://gdcvault.com/play/1021760/contactUs), [FC5 terrain](https://gdcvault.com/play/1025480/Terrain-Rendering-in-Far-Cry) |
| RDR2, Horizon/Decima, Witcher 3, Ghost Recon Wildlands, MicroSplat parallax | Unconfirmed: no source opened; dropped. (FC5 Advances 2018 PDF too large to fetch.) | | | |

General POM cost controls (non-terrain, sourced):
- Lerping POM strength to zero at distance does not save GPU time because the instructions still run; compile the path
  out or branch it ([80.lv](https://80.lv/articles/how-to-create-rich-surface-details-like-crimson-desert-using-pom-silhouettes)).
  A per-pixel `if dist < fade` is coherent in screen space, so it skips the loop for whole warps (my reasoning).
- Same article: vary step count per pixel with dither/noise and let TAA resolve it; shadow-only POM for self-shadow;
  silhouettes handled by masking overshoot against UV bounds (needs clean UVs: not applicable to our world-planar UV).
- Unity's POM node: step count = linear search iterations; "LOD threshold" = mip at which the effect fades out
  ([Unity POM node](https://docs.unity3d.com/Packages/com.unity.shadergraph@17.0/manual/Parallax-Occlusion-Mapping-Node.html)).
- Grazing angles make the lookup swim; lerping sample count by view angle can make layers move in animation
  (via search snippets: PlayCanvas manual, Blender devtalk; not opened).
- UE RVT: texels generated on the GPU at runtime, cached in a physical pool, "ideal" for landscape materials and mesh
  blending; the page gives no page sizes or build cost ([UE virtual texturing](https://dev.epicgames.com/documentation/en-us/unreal-engine/virtual-texturing-in-unreal-engine)).

Not found anywhere: how any shipped engine combines POM with Mikkelsen hex tiling or triplanar. The design below is mine.

## Design problems specific to us

1. **Hex tiling**: each tap has its own rotation and offset (`hex_tap`). A march must live in one tap's frame. Marching the
   dominant hex vertex only gives a different offset where dominance switches (cell borders) = a visible seam. Mitigation:
   convert the tap-frame offset back to a world XZ offset (rotate by R(-theta), as the normals already are) and scale it by
   `smoothstep(0.5, 0.7, max hex weight)`, so it fades to zero where taps blend (features there are blended ghosts anyway).
2. **Triplanar / cliffs**: POM only on the top projection, scaled by `1 - steep`; cliffs keep normals + vertex displacement.
3. **Splat weights**: the layer map is 1 m (`terrain.md:331`) and the offset is centimetres, so weights come from the
   unoffset position; only the texture UV shifts. Then the existing two passes run once at the shifted `wpos`.
4. **Objects standing on ground**: UV-only POM does not change depth, so ground relief appears to sink/rise by up to half
   the depth scale against a mesh's feet. At the existing 5 cm detail amplitude (`params.rs:127`) that is ~2.5 cm; no
   pixel-depth-offset needed (UE PDO is reported to cause landscape holes under Nanite).
5. **Surface weather**: puddle fill reads `height`: use the shifted height. Snow cover should scale POM depth to 0 as
   the raise grows (snow smooths the ground); wet film needs nothing.
6. **Vertex displacement overlap**: within 64 m geometry already carries `displacement_m`. POM uses a separate per-layer
   `pom_depth_m` (content as data), meant for finer relief; document that the two add.

## Options, ranked by cost and risk

Extra texture reads per pixel, near the camera / beyond the fade distance. Baseline near ~30-48 taps (above). Beyond the
fade: 0 extra (branch skips the loop). All taps are dependent reads in a loop (latency-bound), so reads understate cost.

| # | Design | Extra reads near | Beyond fade | Risk |
|---|---|---|---|---|
| A | **Dominant-layer, dominant-hex-vertex march** on the albedo_height `.a` (one tap/step). Steps scale 4..8 by view steepness + 1 POM interpolation tap; dither step offset (TAA) | 5-9 | 0 | Low. Wrong at layer transitions (uses dominant layer's height; shading then blends). Hex seam fade needed |
| B | **Top-2 layers, fixed weights per pixel** (computed once, like the UE "interpolate weights before loop" trick): height = max(w0*h0, w1*h1)-style blend, 2 taps/step, 6-8 steps | 14-18 | 0 | Medium. Better transitions; ~2x A |
| C | **Per-step 4-layer height blend** (UE height-lerp: 4 fetches/step; with hex x3 = 12) | 30-100 | 0 | High. Exceeds the budget; Unity calls hex parallax "extremely expensive" |
| D | **Pre-blended height virtual texture**, march one cached texture (1 tap/step) | 5-9 + 1 fetch of the cache | 0 | High. Build cost unsourced. My arithmetic: 3 mm texels over a 64 m ring = ~21k texels per side, so it only works for a few metres; it also does not remove pass-1/pass-2 blend cost. Fab listing says RVT and POM conflict. Not recommended before the owner approves a terrain virtual-texture lane |

Cost estimate (unmeasured, my arithmetic): A adds ~7/36 of the near-terrain cost where active, up to ~0.5 ms of the 2.5 ms
terrain pass if the whole screen were within fade; with a 25-40 m fade much less. Must be measured by a `perf ab` arm.

**Recommendation: A**, behind a live switch, with a test scene (flat patch, two layers, a hex border, a slope, snow
slider). Move to B only if the owner rejects layer-transition accuracy.

## Tunables A would need (declare in the terrain catalog; unit, range)

`terrain.pom.enabled` (bool, A/B arm); `terrain.pom.fade_start_m` / `fade_end_m` (m; guess 20/35); `terrain.pom.steps_min`,
`steps_max` (count; guess 4/8); `terrain.pom.refine` (bool: POM interpolation tap); `terrain.pom.grazing_fade` (view
cosine, reuse 0.05-0.25); `terrain.pom.hex_fade` (hex weight 0.5-0.7); `terrain.pom.steep_cutoff` (n.y, reuse 0.8/0.6);
`terrain.pom.snow_fade` (raise m to full fade); `terrain.pom.dither` (bool). Per-layer record field `pom_depth_m`
(m, default 0 = off for that layer).

## Open questions

- Own measurement of terrain cost with the vertex displacement already on (is POM visible beside it?).
- Does TAA/DLSS resolve dithered step counts without shimmer on grass-covered ground?
- FC5, RDR2, Decima, Witcher 3 terrain technique: unconfirmed.
