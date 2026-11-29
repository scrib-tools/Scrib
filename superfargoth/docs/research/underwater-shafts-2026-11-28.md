# Underwater light shafts (U6-R, 2026-11-28)

Research for ROADMAP 3.x water slice U6 ("froxel shafts", `water-underwater.md`). Docs only. Sources marked **V** were
read in full (code or page); **U** were not (search summary, blog caption, recalled), so treat them as leads.

## Summary

Build a **water-owned shaft volume in `sf_water_bevy`**, not a water variant of the atmosphere's froxels. A small
camera froxel grid sized for underwater visibility (High 160×90×48 to 64 m, Ultra 160×90×64) is injected only while
the camera medium is `Under` or `Split`. Each froxel below the camera body's surface holds the sun's direct single
scattering: `σ_s · E_sun · phase(g) · T(surface→p along the refracted sun) · CSM(p) · R(p) · T(camera→p)`, spectral
and attenuated in the inject. Here `R` is U5's caustic ratio, read from U5's depth planes and interpolated in depth. The
volume integrates with zero scalar extinction: the attenuation is already in each froxel. The underwater post reads
it at the pixel's fog distance and uses it in place of its flat, unshadowed sun term inside the volume's range.

With this design the atmosphere's froxel code is not touched. One optional row (below) skips the atmosphere froxels
on a view that is fully under water. They run there today and nobody reads them.

Low and Medium get no shafts; they keep the analytic sun term, as Crest 4 does. The cost estimate fits the
water.md High budget of +0.1 ms once the atmosphere's unused froxels are skipped under water. Measure it with
`water/shafts/gpu_ms`.

## 1. What runs today (checked in code)

- **The atmosphere froxel volume runs on every preset at the High grid.** `CloudsPlugin` inserts
  `Fog { froxels: Some(FroxelSettings::high()) }` (`sf_atmos_bevy/src/lib.rs:445`): 160×90×64, near 0.5 m, far 384 m,
  history 0.95 with a 3×3 clip (`sf_atmos/src/froxel.rs:186-188`). The game only edits jitter and clamp
  (`mw_exterior_bevy/src/exterior.rs:606-616`) and switches it off with `--off froxels`
  (`sky.froxels.enabled`, `:651-656`). No quality preset swaps it for `FroxelSettings::medium()` or turns it off. A grep
  of `mw_exterior_bevy`, the game crates and the data finds no `sky.froxels` or `FroxelSettings::medium` use. The
  comment on `Part::Froxels` (`mw_game_core/src/perf.rs:53-56`) says "off ... (the Low preset)", but nothing wires that.
  **Finding outside this lane** (sky): log it, don't fix it here.
- **Cost:** froxels 0.13 ms, inject and integrate together (`docs/ledger/perf.md:63`, 2026-11-12 floor breakdown,
  High, 1440p + DLSS Q on the 4060 laptop).
- **No water in it.** `sample_froxel` (`froxel_inject.wesl:144-197`) is air only: height fog, ground bank, key light ×
  CSM × far map × cloud shadow × HG phase, sky fill, point lights. Below sea level it is only the air height fog's
  exponential, which keeps growing.
- **Under water nobody reads it.** On a fully under view the composite is skipped
  (`render.rs:1213`, `Without<SkyOccluded>`), but `trace_pass` (`render.rs:1165-1188`) has no such filter, so inject
  and integrate still run (~0.13 ms) for nothing. On a `Split` view, the below-line pixels are fogged from the opaque
  snapshot on the replace path (U4b) or blended by `under`, so the composite's froxel fog doesn't reach them either.
  Translucents read `FroxelVolume` through `FroxelFogMaterial` (`transparent.rs`), so under water they get air fog
  (U3's known caveat: "fog on translucents underwater" is in Later).
- **Depth coverage, if the atmosphere grid were reused:** with exponential slices `d = 0.5·768^z`, distance d sits at
  slice `64·ln(2d)/ln 768`: 1 m → 6.7, 10 m → 28.9, 40 m → 42.2, 64 m → 46.6. So about 47 of 64 slices fall within
  64 m. The slices are about 11 % deep (1.1 m deep at 10 m), and a tile is 1/160 of the width (0.125 m across at
  10 m with a 90° FOV). That resolution would be fine. The grid is not the reason to build our own volume (§3).
- **The post's sun term today** (`water_underwater.wesl:177`):
  `albedo · (ambient + sun) · exp(-σ_t · Kd · z_cam) · (1 - T)`. It is isotropic and unshadowed, with one falloff at the
  camera's depth for the whole ray. `sun` comes from `UnderwaterUniform::new` (`sf_water_bevy/src/medium.rs:297`), and
  the light at the surface is `ambient + sun·(1 + sky_fill)` (`medium.rs:414`). U6 replaces the direct-sun part of this.
- **The water-level clipmap does not exist.** water.md:435-441 specifies it as a consumer of "froxel fog (water
  medium)", and `water-underwater.md:37-40` says "froxels below the water-level clipmap's surface". A grep of the
  crates finds no level clipmap and no `sf_water::sample` WESL module (water.md:600). The post decides "below" from
  the camera body's `WaterParams` and the cascades (`surface_at`, U4a). U6 must do the same. **U6-S rewrites those
  spec lines.**
- **Bindings U6 can share:** after U5d the post binds GpuLights, ViewShadowBindings, ShadowSamplers and its own
  `csm_at` (no `sf_atmos_bevy` dependency), the `Caustics` uniform, the slope array and the caustics target
  (U5-V, spec "U5: caustics"). The shaft inject needs exactly those, plus the camera body's params (bound by the
  post since U4a, `lib.rs:988`).

## 2. Reuse check (rule 0)

| Candidate | What it is | Fit |
|---|---|---|
| Bevy 0.20 `VolumetricFog` + `FogVolume` (vendored `bevy_pbr/src/volumetric_fog/mod.rs:1-30`, `bevy_light-0.20.0/src/volumetric.rs:25-78`, **V**) | screen-space per-pixel ray march into shadow-map space, `step_count` 64 by default, directional lights with shadow maps, a box `FogVolume` with density, absorption, scattering, HG phase | No. A box can't follow a displaced, unbounded sea surface. Its extinction and scattering are scalar where ours is spectral. It doesn't let the light pick up a caustic modulation. 64 steps per pixel costs more than a froxel grid. The repo doesn't use it. |
| Bevy unified volumetrics, issue #18151 (design note hackmd `@bevy/SyaDBESi1l`, **U**: summary only, issue not opened) | a proposal to merge `FogVolume` and `Atmosphere` into one volume plugin in `bevy_pbr/src/volume` | Nothing has landed in 0.20. Re-check at the next Bevy upgrade. |
| Crates (crates.io API, 2026-11-28: `underwater`, `god rays`) | `bevy_weather` 0.2 (air volumetric fog, 77 downloads); `scenix-water` (CPU tinting for another engine); the rest unrelated | None does underwater shafts. |
| Our atmosphere froxels (`sf_atmos`, `sf_atmos_bevy`) | the same estimator we need (Wronski 2014, Hillaire 2015): R3 jitter, clipped history, closed-form slice integration | **Reuse the technique and its Bevy-free twins, not the volume** (§3). |

## 3. Options

| | Where | Samples (High, 1440p DLSS Q internal ≈1707×960) | Pros | Cons |
|---|---|---|---|---|
| **A. Water variant inside the atmosphere inject** (the 2026-11-17 plan, spec bullet (d)) | `froxel_inject.wesl:144-197`, `froxel_common.wesl` uniform, the froxel bind group in `sf_atmos_bevy/src/render.rs` (~:984-1013), `lib.rs` `CloudFrame` | 921,600 per frame, already paid | no new pass or texture | Couples `sf_atmos_bevy` to water: it would bind cascades, body params and the caustics target, and need to know the medium. Its transmittance is scalar, so the spectral light needs the same pre-attenuation trick as B anyway. 384 m range and 64 slices. The composite that reads it is off under water, so the post would need the atmosphere's volume bound as well. This touches another system's crate in four places. |
| **B. Own shaft volume in `sf_water_bevy`** (recommended) | new `water_shafts.wesl` (inject + integrate) and `shafts.rs` beside `underwater.rs`, run in the underwater node before the post | 160×90×48 = 691,200 (High), only while `Under` or `Split` | Range and slices fit water. Spectral attenuation is done per froxel, so its scalar σ is 0. It shares U5d's light, shadow and caustics bindings. It costs nothing above water. No `sf_atmos_bevy` edit. | a second volume texture (160×90×48 RGBA16F ≈ 5.3 MB, plus history) |
| **C. Per-pixel half-res march in the post** (Abyssal Garden, Bevy `VolumetricFog`) | the post | 853×480 × 24-34 steps ≈ 10-14 M | sharpest shafts, no history lag | 15-20× B's samples. Estimated 0.3-0.6 ms (Guess: about 20× the per-sample work of B), over the 0.1 ms budget. Needs its own blur and depth-aware upsample. |

**Decision: B.** It is the industry's estimator (Wronski 2014, Hillaire 2015), the one our atmosphere already uses.
It sits in the lane's own crate and puts no new dependency on `sf_atmos_bevy`. Its CPU twins can reuse the Bevy-free
`sf_atmos::froxel` functions (`slice_distance`, `slice_coord`, `frame_jitter`, `clip_history`, the integration step)
through a dependency of `sf_water` on `sf_atmos`, both of them Bevy-free cores. Alternatively the SPEC can copy the
~40 lines and pin them with a test. U6-S decides; the dependency is preferred (reuse).

## 4. Shaft modulation: U5's caustics, not cascade normals

The irradiance at a point under the surface is the caustic irradiance at that depth. A shaft is that pattern swept along the
refracted sun, seen through the volume. So the physical modulation at froxel `p` is exactly U5's area ratio `R` at
`p`'s depth below the surface:

- **From U5's planes** (recommended): sample the caustics target at U5's lookup uv (flat-sun offset + slope term,
  spec "U5: caustics" lookup) on the two planes around `p`'s geometric depth, and interpolate linearly. Between depth 0
  and the first plane (0.5 m), lerp from 1. Past the last plane (12 m), use U5's depth fade toward the mean 1. This adds
  no surface computation: the floor caustics and the shafts come from the same texels, so they line up, and the mean is
  1 (U5's exact test), so the shafts redistribute the sun term without changing its average.
- **Cascade normals / Jacobian** (rejected): `R ≈ 1/|det(I − d(1−1/n)·H)|` with `H` the Hessian of the surface
  height. It is continuous in depth, but `H` needs finite differences of the slope maps (4+ taps per cascade). It
  diverges at the first fold, where U5 clamps an area ratio instead. It would differ from U5's floor pattern.
- **Aliasing and motion:** caustic lines (cm) are far finer than a froxel (0.125 m at 10 m). The jitter plus the
  history is the box filter over the froxel's footprint, which is correct. But the finest cascade's pattern moves at
  about its phase speed (λ = 4 m deep water: c = √(gλ/2π) ≈ 2.5 m/s, period 1.6 s). History 0.95 at 120 fps averages
  ~20 frames (0.17 s), so the pattern moves 0.4 m within the window: shafts smear. Use a lower history weight for
  this volume (`water.shafts.history`, start 0.8: about 5 frames, about 0.1 m; Guess) with the same 3×3 clip, and
  ask the owner whether the shafts smear (look check).
- **CSM:** objects that block the sun (hulls, piers, cliffs) cut shafts. Use U5d's `csm_at` at `p` with the view z of
  `p`. Past the cascades, CSM visibility is 1. The cloud shadow comes in only through U5's CPU sun share, as a mean
  (U5 decision). No far map under water.
- **Phase:** HG with the body's `WaterOptics::phase_g` (0.8 by default, `sf_water/src/records.rs:168`), about the
  refracted sun direction. Looking toward the sun the shafts are bright; looking away, almost none (real underwater
  behaviour).

## 5. Low and Medium

No volumetric shafts on Low or Medium: the post keeps today's analytic sun term. The sources found show no built-in
shafts in Crest 4 or in the Unity HDRP water system (HDRP needs a custom sample scene). The water.md Underwater budget row gives
Medium "analytic 0.1" only. A screen-space radial blur from the refracted sun's position on screen (Mitchell, GPU Gems 3
ch. 13; our `sf_atmos_bevy/src/shafts.rs` does it for air) could give Medium cheap rays converging on the sun seen
through Snell's window. List it in Later, not U6.

## 6. Budget

water.md Underwater row: High "froxel medium +0.1", Ultra "+0.15"; the 2026-11-17 guess was 0.2-0.4 ms. Estimate for
B: the atmosphere's 0.13 ms (921,600 froxels, both passes) × 691,200/921,600 × ~1.3 for the extra fetches (two caustic
taps, a CSM compare, the surface test) ≈ **0.13 ms while under** (Guess, from our own measurement).

- The "below the surface" test needs `surface_at` (cascades + fixed-point iterations) only for froxels within the
  wave band (`|p.y − level| < band`, U4d's band). Those below the band are water and those above are air (no
  scatter), so most froxels need only one compare.
- Skipping the atmosphere froxels on a `SkyOccluded` view (optional row: one `Without<SkyOccluded>` on
  `trace_pass`'s froxel dispatch, `sf_atmos_bevy/src/render.rs:1165-1188`) saves ~0.13 ms there, so **net ≈ 0 while
  fully under**. `Split` views pay the full +0.13 ms because the composite needs the atmosphere for the air part.
  Open point for U6-S: `FroxelVolume` would go stale on skipped frames, and translucents read it. Bind the 1×1×1
  stand-in on those views (`transparent.rs:114` already has it for "off"). That also stops the air fog on underwater
  translucents.
- Above water: 0 (no dispatch). The counter `water/shafts/gpu_ms` measures it. The verdict comes from one run if a
  decision needs it (CONTRIBUTING "Measure the cheapest way").

## 7. Industry comparison

| Engine / game | Underwater shafts | Source |
|---|---|---|
| Crest 4 (MIT) | **none**: the underwater scatter colour takes one shadow value from the shadow simulation at the camera (`UnderwaterEffectShared.hlsl:183-198`, `_LD_TexArray_Shadow`), and the fog is `lerp(scene, scatter, 1 - exp(-density·d))` (`:247`) | **V** (`wave-harmonic/crest` @ `ff0602f0`) |
| Unity HDRP water system | no built-in shafts; the Unity 6 "Cave"/water sample uses "custom passes and volumetric fog sampling the water system caustics buffer", i.e. a froxel volume modulated by caustics, the same as B | **U** (Unity blog caption, 2024) |
| UE4/UE5 Water + Single Layer Water | 4.26 forum: directional-light shafts don't appear under the water surface, and enabling volumetric fog changed nothing; community advice: volumetric fog + a caustics light function | **U** (forum threads; Epic SLW docs describe surface scattering only) |
| Subnautica (Unity) | "the caustic effects are based on the actual water surface conditions and light shafts that follow that model"; volumetric data for water and lighting parameters | **U** (Game Developer article; method not described) |
| Sea of Thieves (UE4) | no source found; the SIGGRAPH 2018 tech-art talk covers the FFT ocean, not underwater | **U** |
| Abyssal Garden (MIT, WebGPU) | half-res per-pixel march (34 steps; 12 on Low), max 120 m, stops at the surface plane, per step a shadow compare × a projected two-scroll pattern of its wave texture (`q = p.xz − sun.xz·p.y/sun.y`, mip 2-2.5) × the attenuation along the view and the sun path, IGN jitter, depth-aware 3×3 blur and 4-tap upsample (`shaders.js:685-760`, `quality.js:14`) | **V** (@ `a596354e`) |
| Ray Tracing Gems ch. "volumetric caustics" (Gruen) | "in underwater game scenes volumetric lighting is often generated from visibility information encoded in a shadow map"; its own DXR beam volumes are not for raster | **U** (search summary) |
| Zaragoza master's thesis 2022 (TAZ-TFM-2022-1369) | froxel single-scattering underwater lighting | **U** (PDF download timed out twice) |
| Cyberpunk 2077, RDR2, KCD2, GTA V | shafts are visible in RDR2 and GTA V under water; no technique published that we found | none (gap already logged as UC1 for caustics in industry-audit.md; shafts are in the same gap) |

## 8. For U6-S (claims to settle)

1. Rewrite `water-underwater.md:37-40` and bullet (d) at `:61`, water.md:9 ("froxels gain a water medium") and :441
   (the level clipmap as a froxel consumer): U6 is a water-owned volume using the camera body's surface, not the
   atmosphere volume or a level clipmap.
2. Grid and range tunables (`water.shafts.size`, `.far_m` 64, `.near_m` 0.25, `.history` 0.8, `.strength` 1),
   per tier: High 160×90×48, Ultra 160×90×64, Low/Medium off. Units, ranges, sources (Guess where it is one).
3. The post's change: inside the volume's range, the direct-sun share comes from the volume. Past `far_m`, the
   analytic term carries on from the volume's end, with no seam (as the composite does at `froxels.far`).
4. Exact Bevy-free tests: the closed-form single-scattering integral of the volume's own model (`R` = 1, CSM 1,
   isotropic phase) against the CPU integration over its slices (`sf_atmos::froxel` closed-form step); froxels above
   the band carry 0; `R` interpolation between planes and the fade to 1.
5. The optional atmosphere skip and the `FroxelVolume` stand-in (§6): a separate row, since it touches
   `sf_atmos_bevy`, a non-lane crate that no other loop owns.
6. Switch `water.shafts` / part `watershafts`, counter `water/shafts/gpu_ms`, owner check (next free WA id): one
   scene with a live toggle, fixed hour and weather (sun high, clear), camera 3-5 m under, looking toward the sun
   and down. Questions: do shafts follow the surface, do they line up with the floor caustics, do they smear when
   the waves move, do they vanish behind a hull's shadow.

## Sources

- Bevy 0.20 vendored `superfargoth/vendor/bevy_pbr/src/volumetric_fog/mod.rs` (V); `bevy_light-0.20.0/src/volumetric.rs` (V).
- Bevy unified volumetrics design note: https://hackmd.io/@bevy/SyaDBESi1l (U).
- Crest 4: https://github.com/wave-harmonic/crest @ `ff0602f07a687d47e5c803e10e3383d41c42e709`,
  `crest/Assets/Crest/Crest/Shaders/Underwater/UnderwaterEffectShared.hlsl` (V).
- Abyssal Garden: https://github.com/Noniv/abyssal-garden @ `a596354eff400d458bc2aeb9bdf5e0a9734b2bcf`,
  `source/src/shaders.js`, `source/src/quality.js` (V).
- Unity HDRP Unity 6 blog: https://unity.com/blog/lighting-and-environments-hdrp-updates-unity-6 (U, caption only).
- UE forum, light shafts underwater: https://forums.unrealengine.com/t/light-shafts-not-appearing-underwater-while-using-the-unreal-engine-water-system/246275 (U).
- Subnautica: https://www.gamedeveloper.com/design/how-i-subnautica-i-plunges-deeper-into-rendering-realistic-water (U, two quoted sentences).
- Sea of Thieves SIGGRAPH 2018: https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf (U).
- Zaragoza thesis: https://zaguan.unizar.es/record/128657/files/TAZ-TFM-2022-1369.pdf (U, not downloaded).
- Wronski 2014 "Volumetric fog" (AC IV), Hillaire 2015 "Physically based and unified volumetric rendering in Frostbite"
  (as cited in `sf_atmos/src/froxel.rs:7-10`; not re-read).
- Mitchell, GPU Gems 3 ch. 13 (as cited in `sf_atmos_bevy/src/shafts.rs:1-3`; not re-read).
