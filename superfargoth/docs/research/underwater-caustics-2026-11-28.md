# Underwater caustics: research (U5-R, 2026-11-28)

Scope: ROADMAP 3.6 render half, slice U5 of `superfargoth/docs/specs/water-underwater.md` (caustics on receivers below
the water, seen from above through the surface and from below). Starting point: the 2026-11-17 research
(`underwater-2026-11-17.md` §Caustics, which recalled its key facts) and the spec's current plan (baked 32-frame 256²
atlas, "photon splatting; Guardado 2004", applied from depth). Marks: **(V)** read in the source this session,
**(U)** not read in full or recalled. Ms figures are estimates for 1707x960 internal (1440p + DLSS Quality) on the 4060
laptop, not measurements.

## Summary and recommendation

**Real-time caustics from our own live cascade, no bake, no atlas.** Each frame, refract the sun through the finest
FFT cascade present (4 m tile at 256² on High/Ultra, 16 m at 128² on Medium; Low off) onto a few horizontal planes
below the surface, and store the focusing as an area ratio (Wallace's technique, the per-triangle form of Guardado's
"texture space" variant and of the spec's photon splat). The result is a small tiling texture array (one layer per
depth plane) whose period is the cascade's, so the pattern follows the visible waves: calm water gives faint caustics,
a choppy sea strong ones, with no wind-to-strength tuning. Apply it as Crest 4 does, by multiplying the receiver's
colour by `1 + strength · (c − mean) · V_sun`, in two places that already hold the receiver: the **water material**
(the refracted snapshot sample, seen from above) and the **underwater post** (pixels whose ray starts underwater).
The longer cascades bend the lookup (the refracted offset of their slopes), which is physical and breaks the 4 m tiling.

Three changes to the spec follow (U5-S writes them):
1. The 2026-11-17 attribution is wrong: Guardado (GPU Gems 1 ch. 2) is **real-time backward ray tracing of the wave
   function per vertex or per pixel**, with a texture-space variant at a fixed resolution; it is not a baked photon
   atlas (V). The `water.caustics` bake step in `water.md` (header, crate table line 598) is dropped.
2. "Apply in the snapshot copy" (2026-11-17 plan (c)) does not fit: the snapshot (`water_snapshot.wesl`) is a
   fullscreen copy that knows no water level. The **water material** already reconstructs the refracted floor point
   and knows the surface above it (`water_material.wesl:367-396`), so the from-above apply goes there.
3. Sun visibility is Bevy's CSM only (`fetch_directional_shadow` in the water material; the CSM bound by our own post
   as `sf_atmos_bevy` binds it). Cloud shadow reaches the ground only as the sun's mean dimming
   (`docs/wiki/engine/shadows.md:26-27`, `SunLightOcclusion`), and `sf_water_bevy` does not depend on `sf_atmos_bevy`;
   the strength is scaled by the sun's direct share of the light instead (below).

## Reuse check (rule 0: Bevy, crates, then ours)

| Item | Finding | Verdict |
|---|---|---|
| Bevy 0.20 (vendored `bevy_pbr`, `bevy_solari`, `bevy_core_pipeline`; grep "caustic") | no hits (V). Solari's ReSTIR DI/GI has no refraction path, so no caustics either. | Nothing to adopt. |
| Bevy inputs a caustics pass can use | the water material is a Bevy material with `mesh_view_bindings`, so `bevy_pbr::shadows::fetch_directional_shadow(light_id, frag_position, normal, view_z, frag_coord)` is callable at any world point (`vendor/bevy_pbr/src/render/shadows.wesl:389`, V). Our own fullscreen passes bind Bevy's CSM through `ViewShadowBindings::directional_light_depth_texture_view` + `GpuLights` (`sf_atmos_bevy/src/render.rs:1006`, `sun_visibility.rs:608`, V). | Use both: no new Bevy patch. |
| Crates (crates.io "caustics", 2026-11-28) | `caustic` (gravitational dynamics), `irys-light` (a CPU path tracer), nothing for game water or Bevy (V). `bevy_water` (Neopallium): no caustics code (GitHub code search: 0 hits, V). | None fits. |
| Crest 4 (MIT, `wave-harmonic/crest` @ `ff0602f0`) | `OceanEmission.hlsl` `ApplyCaustics` (V): one static tiling caustics texture + a distortion normal map, two scrolled samples (scales 1 and 1.37), water height from the displaced cascade at the receiver, projection along the light with a `/4` "fudge" (`lightDir.xz · depth / (4 · lightDir.y)`), mip LOD `log2(viewZ) + |depth − focal| / depthOfField`, strength × screen-space shadow, `scene *= 1 + strength · (0.5 a + 0.5 b − average)`. Called on the refracted scene colour in the ocean surface shader and in the underwater effect (`UnderwaterEffectShared.hlsl`, only where depth ≠ 0). Defaults in `Ocean.mat` (V): strength 3.2, texture scale 5 m, focal depth 2 m, depth of field 0.33, distortion strength 0.075 at 10 m, texture average 0.07. | Reference for the apply (where and how it multiplies). Not ported (HLSL); if a function is ported, MIT needs a `THIRD_PARTY_NOTICES.md` entry. |
| Evan Wallace, WebGL Water (`evanw/webgl-water` @ `73eda8be`) | `renderer.js` caustics shader (V): each vertex of the water grid is refracted (`refract(-light, normal, 1/1.333)`) onto the floor plane, both the flat-water position and the waved one are projected, the fragment writes `oldArea / newArea` from screen-space derivatives (`length(dFdx) · length(dFdy)`), additively blended into a caustics texture the floor samples. The canonical real-time area-ratio form. | Technique adopted. **No licence file** (GitHub API: none, V): reference only, no code copied. |
| Martin Renou, "Real-time rendering of water caustics" (2020) | extends Wallace's area ratio to a caustics intensity texture rendered then sampled (search summary, U: not read in full). | Same family; nothing extra. |
| Abyssal Garden (MIT, `Noniv/abyssal-garden` @ `a596354e`) | `source/src/shaders.js` (V): a procedural caustics texture redrawn each frame from an iterated sin/cos pattern (`caus`, 5 iterations, `pow(…, 8)`); applied with three RGB-split samples at scale 3.3 m and a second sample at 6.9 m (`pow(a, 2.3) · 5 · (0.45 + 1.3 b)`, clamped at 4), projected along the sun (`p.xz − sun.xz · p.y / sun.y`), faded to a constant 0.33 between 35 and 100 m of view distance. | Look ideas: the slight RGB split (dispersion) and the far fade to the mean. Its pattern ignores its own waves. |
| Guardado, GPU Gems 1 ch. 2 (2004, fetched, V) | backward ray tracing from the floor: a vertical ray to the wave above, the wave normal by partial derivatives, refraction (Snell), the bent ray indexes a sun map; per vertex first, then per pixel in screen space or in **texture space at a fixed resolution**; also notes environment-mapping a sun disk by depth along the normal looks the same as Snell refraction and sharpens with depth. Cites Stam 1996 (animated caustic texture from wave theory) and Jensen-Golias 2001 (rays from the sun to each wave vertex, FFT waves). | Corrects our attribution (above). |
| UE5 Water plugin | no built-in caustics under the Water plugin's underwater post (forum threads, U); common UE practice is a light function or a material hook with a height mask (Packt cookbook, U). NVIDIA's RTX caustics branch (UE4) uses ray-traced photons, 0.5-2 ms on RTX (NVIDIA blog, U). | Shows the gap; RT caustics are far over our 0.05 ms budget. |
| GTA V, RDR2, Cyberpunk 2077, KCD2, Sea of Thieves | no source found that describes their caustics (Courrèges' GTA V study covers the water surface, not caustics; search 2026-11-28, U). | Industry gap: log in `industry-audit.md` as unverified. |
| OpenMW | no caustics in the vanilla renderer (recalled, U). | Nothing for the classic preset. |

## Options weighed

| Option | Follows the waves | Bake / asset | Cost (est.) | Look risk |
|---|---|---|---|---|
| A. Baked atlas, 32 × 256² frames (current spec) | no (its own loop) | bake step + ~2 MB | 1-2 fetches per receiver | repetition in time and space; strength tuned per wind |
| B. Crest 4: one static texture + distortion + two scrolls | no | one MIT texture asset | 3 fetches | tiling visible on flat beds; no response to sea state |
| C. Abyssal Garden: procedural pattern redrawn per frame | no | none | tiny pass + 4 fetches | same as B |
| **D. Area ratio from the live finest cascade (recommended)** | **yes** (period = the cascade's, moves with it) | none | one small raster per frame + 2 fetches per receiver | focusing quantised by depth plane; singular folds need a clamp |

D wins on the tie-breaker: it looks better (the pattern is the real surface's, so storm and calm differ without a
tunable per wind), costs no bake and no asset, and the cost is resolution-independent except the apply. The
2026-11-17 "real-time Jacobian" follow-up is this, in its integrated form: a point-sampled Jacobian `1/|det J|` aliases
at folds (a delta-like distribution sampled at points), while rasterising the refracted grid integrates each
triangle's area exactly (Wallace), so it needs no photon count and no noise filter.

## Technique (for U5-S to make exact)

- **Source surface.** The finest cascade present (`WaterQuality`: High/Ultra 4 × 256², the 4 m tile; Medium 3 × 128²,
  finest 16 m; Low 2 cascades, caustics off, `sf_water_bevy/src/lib.rs:155-175`, V). Its displacement + slopes are
  already in the cascade array the waterline pass samples (`texture_2d_array`, `render.rs` `waterline_layout`). The
  finest cascade updates every frame on High (only the 256 m and 64 m swell cascades alternate, `lib.rs:1240`).
- **Physics check of the planes.** A refracting surface of curvature radius R focuses at about `R · n/(n−1) ≈ 4 R`
  (n = 1.333). A short wave of wavelength λ and amplitude a has `R = 1/(a k²)`, `k = 2π/λ`: λ 0.3 m, a 3 mm → focus
  ≈ 3 m; λ 1 m, a 1 cm → ≈ 10 m; λ 4 m, a 10 cm → ≈ 16 m. So the 4 m cascade's waves focus inside the 0.3-12 m fade
  range and the 16 m cascade's mostly below it: one cascade is enough on High, and Medium's 16 m caustics are softer
  and larger (honest for a coarser sea).
- **Planes.** A few horizontal planes at fixed depths below the mean surface (e.g. 4 on High, 2 on Medium, geometric
  spacing over the fade range), one texture-array layer each. A receiver at depth d lerps the two planes around d
  (Crest instead blurs one focal plane by mip: cheaper, wrong focus away from 2 m). Depths, count and resolution are
  tunables (Guess, calibrated against this physics check).
- **Raster (Wallace).** Per plane, draw the cascade grid (one vertex per texel) with each vertex moved to where its
  refracted sun ray lands on the plane, the flat-water landing subtracted so the pattern stays anchored to the
  surface. Fragment output = flat triangle area / landed area, additively blended (R16Float target; additive blending
  of a float attachment is core WebGPU; no float atomics needed). Wrap: landings stay within about `d · |t|`
  (< 1.5 m at 12 m for our slopes) of their texel, so draw into a target with a margin and fold it back modulo the
  period in a resolve (or draw the few edge strips twice). Clamp the ratio (folds are singular) and keep the mean at
  1 exactly (energy conservation: the triangles cover the tile once).
- **Apply.** `colour *= 1 + strength · s_dir · V_csm · fade(d) · (c(p, d) − 1)`, c sampled at the receiver's xz
  (+ the refracted-sun offset `d · t_sun.xz / t_sun.y`, + the longer cascades' refracted slope offset, which moves and
  breaks the tile), with:
  - `fade(d)`: 0 above 0, rising over the first ~0.3 m (shallow water focuses little: dualheights tutorial, U), down
    toward the far depth (12 m) as absorption takes over; also toward the mean with view distance (Abyssal Garden's
    35-100 m) so distant beds do not shimmer.
  - `V_csm`: Bevy's CSM at the receiver. The water mesh is `NotShadowCaster` (`sf_water_bevy/src/lib.rs:951, 984`, V),
    so underwater receivers are not shadowed by the water itself; piers, hulls and cliffs do shadow them.
  - `s_dir`: the sun's direct share of the receiver's light, `E_sun cosθ / (E_sun cosθ + E_ambient)`. The multiply acts
    on the whole radiance, so without it overcast skies and night would keep full-strength caustics. The post already
    has both terms (`UnderwaterUniform::sun`, `::ambient`, `medium.rs:275-277`, V); the water material has Bevy's
    lights. This replaces the 2026-11-17 "× cloud shadow" (there is no per-point cloud map on the ground to match).
  - Optional slight RGB split (dispersion) as Abyssal Garden: three taps instead of one; a SPEC tunable, default off
    (cost) or on, decided by the owner's check.
- **Where.**
  - From above: `water_material.wesl`, on `behind` after the refraction (`:390`), at `scene_point(rpx, depth)`, with
    `d = in.world_position.y − floor.y`. The snapshot is opaque-only, no sky or fog (`render-order.md` step 3, V), so
    the multiply never brightens fog. (Nit for U5-V: `water_snapshot.wesl`'s header still says "after the sky, clouds
    and fog"; `render-order.md` and the material say before.)
  - From below: the underwater post (`water_underwater.wesl`; blend path `colour = inscatter + scene × T` with dual-source
    blending, `render.rs` "Dual-source blending"): the multiply folds into the per-channel factor,
    `scene × T · (1 + …)`; the U4b replace path multiplies the scene sample. Receiver depth from the post's depth
    buffer and the surface level (camera depth below the surface `params.x` + camera height, or the flat body's level
    `line.y`). Needs new bindings: the caustics array + sampler and the CSM (as `sf_atmos_bevy` binds it).
  - Not lit: what is not in the depth buffer (translucents, particles, the water itself), and receivers above the
    surface (reflected caustics on hulls and piers: a follow-up, Crest has none either).
- **Budget.** `water.md` "Caustics in the hook": Medium 0.03, High 0.05, Ultra 0.05 ms. Estimate: raster 4 planes ×
  130k triangles + resolve ≈ 0.02-0.04 ms (resolution-independent), material apply 2 fetches + 1 CSM tap per water
  pixel ≈ 0.01-0.02 ms, post apply when under ≈ 0.02-0.04 ms (inside the underwater row's +0.1). Unmeasured: U5 slices
  carry the GPU counter `water/caustics/gpu_ms`. If the raster overruns, 2 planes on High is the first cut.
- **Exact test (Bevy-free, `sf_water`).** A CPU twin of the area-ratio raster: a flat surface gives exactly 1 on every
  texel of every plane; any surface conserves the tile's integral (mean 1 within float rounding); a single sine wave
  focuses (peak of the max ratio over planes) at the analytic `4/(a k²)`-family depth within a plane step.

## Where it lives (claims for U5-S)

`sf_water` (Bevy-free maths + twin + tunables, `caustics.rs`), `sf_water_bevy` (raster + resolve pass in `render.rs`
or a new `caustics.rs`, the material hook, the post bindings), host binding in `mw_environment_bevy` (switch + tunables
live, as `bind_lens`). No `sf_atmos_bevy` change (the CSM is Bevy's). Switch `water.caustics` (Scope::Player,
`Cost::Gpu("water_caustics")`), part `caustics`.

## Sources

- Crest 4 (MIT): https://github.com/wave-harmonic/crest at `ff0602f07a687d47e5c803e10e3383d41c42e709`:
  `crest/Assets/Crest/Crest/Shaders/OceanEmission.hlsl` (`ApplyCaustics`), `Shaders/Underwater/UnderwaterEffectShared.hlsl`,
  `Materials/Ocean.mat` (V).
- Evan Wallace, WebGL Water: https://github.com/evanw/webgl-water at `73eda8be832b649367b25ea5690c1f0181bb56ad`,
  `renderer.js` (V; no licence file); article https://medium.com/@evanwallace/rendering-realtime-caustics-in-webgl-2a99a29a0b2c (U).
- Abyssal Garden (MIT): https://github.com/Noniv/abyssal-garden at `a596354eff400d458bc2aeb9bdf5e0a9734b2bcf`,
  `source/src/shaders.js` (V).
- Guardado, "Rendering Water Caustics", GPU Gems 1 ch. 2 (2004):
  https://developer.nvidia.com/gpugems/gpugems/part-i-natural-effects/chapter-2-rendering-water-caustics (V, text).
- Martin Renou, https://medium.com/@martinRenou/real-time-rendering-of-water-caustics-59cda1d74aa (U).
- NVIDIA, ray-traced caustics in UE4: https://developer.nvidia.com/blog/generating-ray-traced-caustic-effects-in-unreal-engine-4-part-2/ (U).
- UE5 Water plugin caustics threads: https://forums.unrealengine.com/t/water-plugin-and-caustics/549922 ,
  https://forums.unrealengine.com/t/how-do-i-activate-caustics-underwater/486554 (U).
- Shallow-water fade: https://dualheights.se/caustics/caustics-water-texturing-using-unity3d.shtml (U).
- Courrèges, GTA V graphics study part 2: https://adriancourreges.com/blog/2015/11/02/gta-v-graphics-study-part-2 (U: no caustics).
- crates.io search "caustics" (2026-11-28); GitHub code search `caustic repo:Neopallium/bevy_water` (0 hits).
- Our code (V): `sf_water_bevy/src/shaders/water_material.wesl:360-396`, `water_snapshot.wesl`, `render.rs:944-1060`,
  `medium.rs:270-290`, `lib.rs:155-175, 951, 984`; `sf_water/src/spectrum.rs:218`; `sf_atmos_bevy/src/render.rs:1006`,
  `sun_visibility.rs:1-30, 608`; `vendor/bevy_pbr/src/render/shadows.wesl:389`; `render-order.md` step 3.
