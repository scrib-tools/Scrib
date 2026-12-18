# RayEngine water vs ours: what to replace (audit, 2026-12-18)

Owner 2026-12-18: still unhappy with the foam; RayEngine's code-made foam, shore, wetness and lapping waves are much
better: "take all that, copy it, don't reinvent the wheel". This audit is step 0: what we have, what gets replaced.
Owner look: `docs/reviews/rayengine-water-audit-2026-12-18.html`.

Source: RayEngine `fee796c` (0.1.6), Apache-2.0, shallow clone at `D:/Gamedev/RayEngine/repo` (release build beside it in
`0.1.6/`, its "Beach" demo project in `Projects/Beach`). Read in source, not run (it needs SM 6.10 drivers). Ported code
cites `fee796c` + file in its module docs and gets a `superfargoth/THIRD_PARTY_NOTICES.md` entry. Every RE `#define`
becomes a tunable or a commented `const`. RE keeps C++/HLSL shared headers (`Foam.h`, `Shore.h`, `Swash.h`...): the same
shape as our CPU twins, so each ports to a Rust function in `sf_water` + a WESL twin.

## Verdicts at a glance

| Piece | RE | Ours | Verdict |
|---|---|---|---|
| Foam pattern | procedural: Voronoi bubble walls at 2 sizes + lace contour lines, footprint-faded (`Waves.hlsli:68-154` `FoamDetail`) | a picture from `framework/water/foam`, hex-tiled, cut by the amount (`water_foam.wesl`, 17 `water.foam.*` tunables) | **REPLACE** (picture stays only as RE's optional override) |
| Foam cover | `FoamCover` = sat((amount*1.2 + detail - 1)*4): thin foam opens into lace (`Foam.h:93`) | `foam_cut` + `foam_thick` + grain (`water_foam.wesl:61-100`) | **REPLACE** |
| Whitewater | amount 1..4 = a roll standing on the water: raises the surface (Deform) and slopes the normal, covers solid (`Foam.h:103-121`, `Water.surface.hlsl:128-183`) | 1 cm normal-only relief (`water.foam.relief_m`) | **ADD** |
| Foam shading | covered = opaque rough layer: colour (0.78, 0.8, 0.8), roughness 0.8, F0 0.02, no water behind (`SceneAccess.hlsli:213-226`) | base colour mix, albedo 0.9 fresh / 0.7 aged, roughness 0.75, "air under the surface" tint | **REPLACE** with RE's values; the "air" layer goes |
| Foam amount, sea | fold over cascades, faded over a lifetime (`FoamStep`) | the same Jacobian in `water_fft.wesl:189` | **KEEP** the source, take `FoamStep`'s maths |
| Foam amount, shore | breaking of the ported shore waves, none where the swash rules (`FoamBreakingKept`), swash front white from its first moment (`FoamAtFront`, `SwashRush`) | WA-6 band, SF-1 `surf_foam` bore/swash/contact lace, `swash_edge` | **REPLACE** (after the shore port) |
| Foam amount, wakes | `RippleFoam` from wake slope and rise | contact foam against things (`water.foam.contact_*`) | **MERGE**: RE's formula fed by our reactive solver |
| Foam amount, rivers | none (RE has one sea level, no rivers) | falls, turbulence, flow speed, against posts | **KEEP ours** (where river foam is born); the look of step 1 applies to river foam too |
| Foam field | 1024² R16F, 25 cm, 256 m, one tier; lives in the drifted frame and is read at whole texels, so it never blurs; carried only by the swash flow (`Foam.hlsl`, `FoamPass.cpp:124-128`) | two tiers 512² (0.25 m, 2 m), carried by the current, semi-Lagrangian (`water_foam_field.wesl`) | **KEEP ours** (rivers need it), take RE's whole-texel drift for the sea |
| FFT spectrum, cascades | JONSWAP, 3 cascades 512/64/8 m | JONSWAP+TMA+Donelan-Banner, finite depth, 4 cascades, CPU twin (`sf_water/spectrum.rs`) | **KEEP ours** |
| Cascade read | anisotropic `SampleGrad` by the pixel's footprint, 16:1 (`Ocean.hlsli:89-118,371-396`) | isotropic read, then `N` flattened and roughness raised far away (`water_material.wesl:754-760`) | **REPLACE**, delete the two kludge lines |
| Sun on the sea | unseen-slope table per cascade/mip + Cox-Munk Gaussian sun glitter (`OceanSpectrum.h:307-325`, `GBufferCommon.hlsli:83`) | Bevy GGX with the roughness heuristic | **ADD + REPLACE** (table built in Rust from our `H0`) |
| Glints | Poisson sparks in world cells (`Glitter.h`) | none | **ADD** |
| Sky reflection | 9 Gauss-Hermite facets × Fresnel × env map (`GBufferCommon.hlsli:105-135`) | env map + "second bounce" (failed WA-31, BG-314) | **REPLACE** |
| Light in the water | single scattering in closed form, HG phase, sun + sky (`WaterLight.h`) | albedo·(1-T), a crest hack (`water_material.wesl:816-822`) | **REPLACE** |
| Caustics | photons through the full surface onto the real bed, splatted, temporal (`Caustics.hlsl`) | Wallace area ratio over the finest tile (`sf_water/caustics.rs`; BG-92, BG-297) | **NOT PLANNED** (owner 2026-12-18 asked what it adds): candidate fix for BG-92/BG-297 only; would splat into a storage buffer of `atomic<u32>` |
| Wakes, ripples | damped wave membrane (`Ripples.h`) | linear shallow water carried by the current (`water_reactive.wesl`) | **KEEP ours** |
| Shore map | GPU eikonal: crest travel time at local crest speed, 512² 0.5 m round the camera, ridges where two shores meet (`Shore.h/.hlsl`) | CPU Euclidean distance + openness + slope, world-wide, 3.66 m (`sf_water/shore.rs:555,696`) | **REPLACE** distance/direction/slope; **KEEP** openness |
| Shore waves | `ShoreSurf`: phase by travel time, exact shoaling, 3 trains in sets, crest peaking, curling lip (`ShoreWaves.hlsli`, `Shore.h`) | Gerstner trains, Green's law, McCowan, skew (`sf_water/shore_waves.rs`) | **REPLACE** (keep our wind-sea train) |
| Swash | nonlinear shallow water, HLL, wet/dry, 512² 0.25 m, forced by the shore waves (`Swash.h/.hlsl`) | Stockdon closed-form lift (`water_common.wesl:505-511`) | **REPLACE**: lifts the `water.md:40` non-goal |
| Wet sand | swash wetness, 20 s drying, damp band (`Swash.h`, `Ocean.hlsli:310-334`) | rain wetness only (`sf_surface`); WH-4 not built | **MERGE**: RE's source into our wet material; drop `Wet.h` |
| Spray mist | 128×32×128 volume, from the lip and breakers, wind-carried, into the froxel fog (`Spray.h/.hlsl`) | waterfall particles only; WH-2 planned | **ADD**; keep WH-2 for droplets |
| Water bed | DXR ray down per texel, up to 6 crossings (`WaterBed.hlsli:15-38`) | the sea's `ShoreField` reads terrain only, but `sf_water::solids` already bakes placed meshes (rocks, piers, quays) into bed columns over the terrain for the river solver (`solids.rs:1-20`, `solid_ground`) | **REUSE ours**: feed `solids` to the ported shore map and swash beds; no new capture (corrected 2026-12-18, the first draft said ADD) |

## What cannot come across

- Path-traced light: ray-traced reflections and refraction, shadows, GI on the foam, the stochastic cover. Part of RE's foam
  look is that light (foam shadowed by the next wave, sky occluded in troughs); raster gets shadow maps, SSPR and the env map.
- DXR bed rays (above), bindless block offsets, DLSS-RR settling the shimmer.
- RE is one sea: no lakes at height, no rivers, no openness. The ported shore and swash work per water body and level.

## What gets deleted

Foam: the picture cut and its tunables (`water.foam.texture` stays as an override, the rest goes), the "foam before" arm
(`water.foam.look`), the WA-6 band, SF-1 `surf_foam` bore/lace, `--off surffoam`, the "air under the surface".
Surface: far `N` flatten and roughness lines, second bounce, `albedo·(1-T)` body.
Shore: `ShoreField` distance/direction/slope (bake keeps openness), most of `shore_waves.rs`, Stockdon swash.
Each deletion lands in the slice that replaces it; until the owner's look the old arm stays as the A/B toggle on the panel.

## Order

1. **Foam look** (no dependency; the owner's complaint): `FoamDetail`, `FoamCover`, whitewater thickness (surface rise +
   slope), RE's foam colour and roughness, `FoamStep`. Seen in `level-river` and on the sea. One slice.
2. **Far sea shading:** anisotropic cascade read, unseen slopes + sun glitter, 9-facet sky reflection; then glints and
   in-scattering. Seen on the open sea.
3. **Shore**, on a new synthetic beach level first (rule 1: there is none; `water-lab` is a still pool): bed from `solids` ->
   travel-time map -> `ShoreSurf` (curl limited by our 0.25 m ring) -> swash -> its foam sources (`FoamAtFront`,
   `FoamBreakingKept`) -> wet sand -> spray mist.

Needs a DECISIONS line: the swash lifts `water.md`'s non-goals "fluid simulation" and "breaking waves" (owner 2026-12-18).
Not measured: any GPU cost on the 4060 (swash ~23 MB video memory, photon count, shore relax steps).

## Verification (2026-12-18, the owner's session, after the owner asked)

Foam: read in full by the session. Shore: every claim of the shore agent re-read in code by the session. Held: shore map
(`Shore.h:53-54,155-164`, `ShorePass.cpp:28-31,54,58,131`: 512² 0.5 m, moves 16 m, 8 relax steps a frame / 96 fresh, depths
again every 2 s), shoaling by group speed and breaking at 0.78 depth (`Shore.h:62,101-121`), 3 trains in sets with a peak
sliding along the beach (`Shore.h:415-462`), swash HLL + hydrostatic reconstruction + Manning (`Swash.h:175-181`), steps of
1/120 s (`SwashPass.cpp:177-185`), grid moves 8 m, wetness soaked from 1.5 cm and a third in 20 s, seen to 30 cm, damp band
(`Swash.h:58,105-145`), `Wet.h` darken 0.45 + film after the surface's shader (`SceneAccess.hlsli:635-645`), spray grid
128×32×128 at 0.5 m from the lip and breakers (`Spray.h:36-56`, `Spray.hlsl:37-52`). Ours: `ShoreField` is a Euclidean
distance transform + openness + slope (`shore.rs:1-7,482-503,696`), 3.66 m texels in Morrowind (`mw_water/src/lib.rs:369`),
shore waves Gerstner + Green's law + McCowan/Miche + Stockdon lift (`shore_waves.rs:1-57`, `water_common.wesl:505-511`), the
reactive grid linear (`water_reactive.wesl:1-4`), no shore source in `sf_surface` wetness, finest water ring 0.25 m
(`water.md:168`), spray only under falls. Wrong: RE's leeward "facing" quarter is `ShoreWaves.hlsli:96-97` (not :253);
the bed (row above). Not checked: the swash's ~23 MB (an estimate from its formats), any GPU cost.
