# Papers against our code: light and image (2026-12-26)

For agents. Every outside claim is from a document opened on 2026-12-26 (PDF text or slide text). "Ours" from specs and code read
the same day. "p." = PDF page or slide number; a section name is given where the number was not checked. NOT OPENED items are at
the end. A paper's ms are on its hardware, not the RTX 4060 laptop.

Links: [DDGI2] https://jcgt.org/published/0010/02/01/paper-lowres.pdf . [Sousa25] https://advances.realtimerendering.com/s2025/content/SOUSA_SIGGRAPH_2025_Final.pdf .
[GI10] https://arxiv.org/pdf/2310.19855 . [GIBS24] https://advances.realtimerendering.com/s2024/content/EA-GIBS2/Apers_Advances-s2024_Shipping-Dynamic-GI.pdf .
[VBAO] https://arxiv.org/pdf/2301.11376 . [Patry21] https://advances.realtimerendering.com/s2021/jpatry_advances2021.pdf .
[GT7] https://blog.selfshadow.com/publications/s2025-shading-course/pdi/s2025_pbs_pdi_slides_v1.1.pdf .
[CoD14] https://advances.realtimerendering.com/s2014/sledgehammer/Next-Generation-Post-Processing-in-Call-of-Duty-Advanced-Warfare-v17.pptx .
[Wronski14] https://advances.realtimerendering.com/s2014/wronski/bwronski_volumetric_fog_siggraph2014.pdf .
[Hillaire15] https://advances.realtimerendering.com/s2015/Frostbite%20PB%20and%20unified%20volumetrics.pptx .
[Bauer19] https://advances.realtimerendering.com/s2019/slides_public_release.pptx . [STBN] https://arxiv.org/pdf/2112.09629 .
[MegaLights25] https://advances.realtimerendering.com/s2025/content/MegaLights_Stochastic_Direct_Lighting_2025.pdf .
[SSSR15] https://advances.realtimerendering.com/s2015/Stochastic%20Screen-Space%20Reflections.pptx .
[DLSS4] https://research.nvidia.com/labs/adlr/DLSS4/ . [KPNSM25] https://hoosus.github.io/publications/kpnsm.pdf .

## 1. Global illumination and sky light

**Probe GI.** Ours: DDGI (Majercik 2019), `sf_gi_bevy/src/probe_update.wesl`, sampled in `vendor/bevy_pbr/src/render/gi_probes.wesl:48`.
Irradiance history is blended linearly (`probe_update.wesl:344`); probes are two-sided, no relocation or classification (`:269`);
one hysteresis per probe, lower near a changed light.
- Best published for our budget: [DDGI2] 2021 (in RTXGI, Unity, UE4 and several games, abstract). §4.1 single self-shadow bias (we
  have it). §4.2 perceptual encoding (irradiance stored as pow 1/5, decoded at sampling): faster light-to-dark convergence, less
  firefly flicker. §4.3 per-texel thresholds: change > 25 % lowers hysteresis by 0.15, > 80 % sets it to 0; per-event drops for a
  few frames. §5, §7.1 probe relocation and state machine: probes leave walls; sleeping gives 30-50 % faster updates.
- Shipped newer systems: [Sousa25] idTech 8 cascaded irradiance volumes + world radiance cache, about 1.7-2.1 ms on consoles
  (p.32 table). [GIBS24] surfels, 6-7 ms average, "no 6 ms to spare" at 60 fps. [GI10] two-level radiance cache, 3.5-4.2 ms at
  1080p on an RX 6900 XT. All cost far more than ours (0.08 ms logged in the office, `gi.md` "Slice 3 run").
- Difference: simplified. Lost: faster response to a torch or lamp, fewer leaks and black probes, cheaper update. Also not built:
  specular occlusion from the visibility tiles, edge blend at the box boundary (`gi.md`).
- Player notices: light lagging behind a carried torch; leaks and dark patches at walls; a hard line where the volume ends.
- Cost: shader arithmetic, expected under noise for §4.2/4.3 (not measured); relocation is meant to save time.
- Verdict: **small change** (relocation + classification first, then §4.2/4.3). Keep the technique; the newer ones are not better
  at our budget.

**Outdoor GI.** Ours: sky visibility from height maps (O1, built, `gi.sky.enabled` off); sun bounce (O2) not built (`gi.md`
"Outdoors"). No paper opened ships that exact route at our cost. Verdict: **needs the owner's look** at O1 before more research.

**Ambient occlusion.** Bevy's SSAO; `gi.md` records that Bevy's `ssao.wesl` uses the visibility bitmask of [VBAO] (2023). Verdict:
**keep** (already the recent method; its indirect-light extension, about 1-2 ms in its tables, is not worth it beside probes).

**Sky / atmosphere.** Bevy's `Atmosphere` (Hillaire 2020 LUTs, `sky-lighting.md`). Verdict: **keep**.

**Clouds in the sky's light.** `sf_atmos_bevy/src/env_clouds.rs`, off; HDRP-like (`clouds-in-sky-light.md`). No better published
method found in this run. Verdict: **keep**, needs its ms and look.

## 2. Sun glare, bloom, lens

**Bloom.** Ours: Bevy `Bloom::NATURAL`, no threshold, intensity 0.1 (`graphics_presets.ron:147`), shader
`vendor/bevy_post_process/src/bloom/bloom.wesl:48-127`. [CoD14]: no threshold (slide 141), 13-tap down, 3x3 tent up, partial Karis
average on the first mip (slides 157-166). **Same** method. Verdict: **keep**.

**Sun glare.** Ours: 32 depth taps on the disk, a stylised halo added (`sf_sky_bevy/src/shaders/sun_glare.wesl`), off by the owner's
choice. The eye's point-spread (Spencer 1995) is **NOT OPENED**; `sun-glare.md` already takes its formula from Blender's kernel and
states ours falls off far slower (0.12 vs 0.017 at 6 degrees). Difference: deliberate. Verdict: **keep**.

**Screen-space light shafts.** `sf_atmos_bevy/src/shafts.rs:1-30`, the classic radial blur (GPU Gems 3 ch. 13), used to occlude
haze plus a light-shaft bloom. Froxels carry the near shafts. Verdict: **keep**.

## 3. Exposure and tone mapping

**Exposure.** Ours: anchored adaptation, histogram on the lit picture (`sf_sky/src/exposure.rs:1-8`). [Patry21] p.129: mostly
illuminance-based, so albedo does not feed back. Ours meters luminance because there is no G-buffer (`exposure-tonemap.md`
"Metering without albedo: not built"); the reference/expected anchor limits the harm. Verdict: **keep**.

**Local exposure.** Ours: **not built** (no local exposure or bilateral grid in `crates/` or `vendor/`; specced in
`exposure-tonemap.md` "Local exposure"). [Patry21] p.130-135 (Ghost of Tsushima): bilateral grid 64x32x64 of log luminance beside
the histogram, about 0.25 ms on a PS4 at 1080p. Difference: missing. Player notices: interiors with a window or door either blow
out or crush; sunlit patches and deep shade cannot both read (the owner's stated wish, spec "Goal"). Cost: under 0.25 ms expected.
Verdict: **build what is specced**.

**Night vision (Purkinje shift).** Ours: none (no spec line). [Patry21] from p.160 (shipped): rod response added as a shift in
opponent colour space in the tone-mapping stage, so night reads as night yet stays visible (cites Cao 2008, Kirk 2011). Player
notices: moonlit nights that look like dim days. Cost: unknown; arithmetic per pixel or baked into a LUT. Verdict: **small change**,
an A/B for the owner; flag that it can darken reds (owner's lit-look rule).

**Tone curve.** Ours: TonyMcMapface default, Bevy's ten selectable; GT7 not ported. [GT7] 2025 with MIT reference code
(https://blog.selfshadow.com/publications/s2025-shading-course/pdi/supplemental/gt7_tone_mapping.cpp). No measurement says it looks
better than ours; it is a taste call and its main gain is HDR output, which we lack. Verdict: **keep**; port only if the owner asks.

## 4. Fog, volumetric light, underwater shafts

**Froxel fog.** Ours: 160x90x64, one jittered sample with history and clip, Hillaire's slab integral
(`sf_atmos/src/froxel.rs:242`), phase = 0.3 isotropic + 0.7 HG (`shaders/fog.wesl:106`), sky fill isotropic, 32 nearest point lights
**unshadowed** (`froxel_inject.wesl:200-204`, `fog.md`). Measured 0.16 ms.
- [Wronski14] p.46-47: about 1.1 ms total. [Hillaire15] slides 23, 36: 5 % history blend; 0.83-2.95 ms on PS4 at 900p.
  [Bauer19] RDR2, slides 28-31, 38, 48: two direct-light phase octaves for multiple scattering, local lights with shadow-map
  visibility, no history on scattered light (ghosting). [Patry21] p.102, 123: 128x64x64 grid, multiple scattering from LUTs.
- Difference: same core, cheaper. Lost: (a) lamp shadows in fog, so a torch glows through a wall; (b) the second scattering octave
  (our isotropic mix stands in for part of it).
- Cost: (a) unknown, needs the local-shadow atlas read in the inject pass; (b) a few instructions.
- [STBN] (spatiotemporal blue noise) beats our R3 + hash jitter for the same samples under a moving average; one texture fetch.
  Gain at 0.16 ms is small.
- Verdict: **small change**: (a) shadowed lamps in fog where the light already holds an atlas tile. (b) and STBN only if seen.

**Underwater shafts.** Ours: own froxel volume, CSM x cloud cookie x the floor's caustic ratio (`water-shafts.md` U6). Gruen,
Ray Tracing Gems ch. 14: **NOT OPENED**. Verdict: **keep** pending; it needs no ray tracing and lines up with our caustics.

## 5. Lamps, shadows, reflections, anti-aliasing

**Many lamps.** Ours: Bevy GPU clustering (`lights.md`; about 0.5 ms for 210 lights). [MegaLights25]: 5.51 ms on PS5 at 1080p,
1 spp, ray traced. Verdict: **keep**; stochastic lighting is worse at our light counts.

**Local shadows.** One atlas, static + dynamic layers (`local-shadows.md` §3, HypeHype 2025). Verdict: **keep**.

**Reflections.** Ours: the sky environment map on everything; screen-space reflections only on water (`water_material.wesl:395`);
no `ScreenSpaceReflections` added by any crate; reflection probes out of scope (`gi.md` "Goal"). [SSSR15] (Frostbite): stochastic
SSR with importance sampling and ray reuse. Difference: missing on opaque surfaces. Player notices: wet ground and metal mirror
sky, never the wall or lamp beside them. Cost: unknown (no ms read). Verdict: **needs a measurement**; first check whether interiors
reflect the sky (unconfirmed), and do the cheap specular occlusion from the GI probes; then try SSR.

**Upscaling / AA.** DLSS (`render.dlss.model` k on Medium, default on High), FSR 3.1 built off, TAA fallback. State of the art is ML: [DLSS4]
transformer Super Resolution; FSR 4 is signed binaries (`upscaler.md` "Reuse check"). Verdict: **keep**. The open gap is already
listed: no reactive/bias mask (`upscaler.md` U8, "Inputs"), so particles and rain can smear.

## Shadows from the sun and clouds, 2023-2026 check
- [KPNSM25] kernel-predicting neural shadow maps (not in `shadows-literature-2026-11-29.md`): 8.9 ms (0.9 raster + 6.4 inference
  + 1.6 filter). **Reject** on cost.
- ReSTIR-sampled shadow maps (2025) is already in that doc.
- Clouds: no dedicated search for new cloud papers was made; **unconfirmed** that `clouds.md` misses nothing.
- Not read: SIGGRAPH 2026 Advances "Smolder" (volumetric effects, IO Interactive), for the particles domain:
  https://advances.realtimerendering.com/s2026/content/AlexanderMueller_Smolder_Siggraph26.pdf

## Blocked: open in Chrome
- Spencer et al. 1995, glare: https://w1.graphics.cornell.edu/pubs/1995/SSZG95.pdf (mirror https://en-cg-web.coecis.cornell.edu/pubs/1995/SSZG95.pdf)
- Ritschel et al. 2009, temporal glare: https://resources.mpi-inf.mpg.de/TemporalGlare/TemporalGlare.pdf
- Gruen, Ray Tracing Gems ch. 14, volumetric water caustics: https://link.springer.com/chapter/10.1007/978-1-4842-4427-2_14
- Hullin et al. 2011, lens flare (only if lens effects are wanted): https://resources.mpi-inf.mpg.de/lensflareRendering/pdf/flare.pdf
