# Cloud light shafts: how shipped engines do it (2026-12-14)

Sourced in this run by two researchers (ROADMAP 1.27, FG-13). For the design: `specs/aerial-shadow.md` "Sky shafts".

## RDR2 (Bauer, SIGGRAPH 2019 Advances, `advances.realtimerendering.com/s2019/slides_public_release.pptx`)
- S27/S73: voxels near, raymarch far. S42: froxels 160x88x64 over < 160 m (shadow, material, scattering volumes).
- S43: the froxel shadow volume (R16F) takes the cascades, the **cloud shadow map** and the terrain shadow map.
- S49-51: froxels undersample at distance; a half-res far raymarch starts where they end, ray length from screen depth,
  ground plane and cloud dome, blue-noise offset, rebuilt over 4 frames (S52, S56).
- S35: the cloud shadow map is an **exponential shadow map** (768² R16F, 6 mips, transmittance-weighted depth): it knows
  the cloud's height along the sun ray.
- S61-63: sky scattering from a Bruneton LUT, 32x16x32 frustum volume; visibility "separated from integration".
- S57 (PS4): far raymarch 1.31 ms, reconstruction 0.23, cloud ESM 0.16, shadow volume 0.20.
- No slide names god rays or shafts: they follow from the cloud shadow map feeding froxels and raymarch (inference).

## Frostbite
- Hillaire 2016 (`s2016_pbs_frostbite_sky_clouds.pdf` 5.9): 2D cloud shadow map (transmittance) on surfaces, particles,
  GI; aerial perspective once at the clouds' weighted depth (eq. 21-22): cheap, does not shadow the haze.
- Hillaire 2020 (`cgf14050`): AP LUT 32x32x32 over 32 km; volumetric cloud shadows on the atmosphere cannot use epipolar
  sampling or shadow volumes: "we must ray march", jittered per ray, reprojected.

## UE5
- Volumetric Cloud "Cast Cloud Shadows" on the light gives shafts ("God Rays") in the SkyAtmosphere; needs raised shadow
  view and cloud shadow ray sample counts; quality tied to the FastSkyLUT. Whether cloud shadows enter Volumetric Fog:
  not confirmed by the docs read.

## Community Shaders (github.com/community-shaders/skyrim-community-shaders @ 1b5f555a, GPL-3.0 + linking exceptions)
- Physical Sky (v0.2.1): per-pixel 30-step sun-shadow trace camera -> surface or sky, extinction-matched steps, R2 jitter,
  full or half res; per step cascades x terrain shadow x cloud-shadow cube x a **3D cloud transmittance volume**
  (`ApShadow.hlsli` `SampleShadow`, `ShadowVolume.hlsli`, mean-profile fallback outside its range).
- Exponential Height Fog: UE VolumetricFog port (froxels, history), sun term = cascades, terrain, cloud shadows.
- Also: Skylighting (256x256x128 SH probe volume of sky visibility), Screen Space GI (XeGTAO MIT + visibility bitmask),
  Terrain Shadows (height-field DDA with penumbra heights).

## What it means for us
- Canonical: a cloud shadow that knows height (RDR2 ESM, CS 3D volume) feeding the sun visibility inside the in-scatter
  integration; froxels near, a jittered reprojected march far. Ours (16-step march weighting V by scattering x
  transmittance, masking the LUT's key single scattering) is the same integral for the sun's single scattering, cheaper.
- Our gap was the haze in front of cloud pixels (cloud trace adds unmasked aerial in-scatter): fixed in round 2.
- Left behind them: our 2D cloud shadow map with an altitude fade vs a height-aware ESM or 3D volume; 16 vs 30 steps.
