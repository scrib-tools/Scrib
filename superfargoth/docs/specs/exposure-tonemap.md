# Exposure and image look (eye adaptation, local exposure, weather and dusk light, tonemapping)

Status: spec rewritten 2026-12-08 (owner go: the full feature in one lane). ROADMAP 1.26. Visual checks `EX-`. Earlier spec, with
the E0-E1b and X0-X3 text: [2026-11-26](archive/exposure-tonemap-2026-11-26.md), [history](archive/exposure-tonemap-history.md). Wiki:
[lights](../../../docs/wiki/engine/lights.md). Ledger: [sky-weather](../../../docs/ledger/sky-weather.md).

<!-- agent-summary -->
> **Agent summary.** The camera meters the scene on the GPU, adapts, and **renders at the adapted exposure** (pre-exposure), so every
> shader that reads `view.exposure` stays right. That part is Bevy's: PR #26210 (merged upstream) + #26211 (open), vendored. Ours: the
> night and weather curve, dusk and cloud light, resets on cuts, rescaling of our own temporal histories, local exposure, the GT7
> tonemapper, the options page and the test level. Read "Design", then your slice.
<!-- /agent-summary -->

## Goal

Owner asks: nights dark enough (2026-11-17); eye adaptation; sunlit patches that nearly burn out with rich shade (Crimson Desert);
overcast never darker than night (2026-11-26), about 1.5 stops under clear, storms darker still; no dark dip at dusk; a lit look over
physical darkening (2026-11-05). Every value live, with an options row (2026-11-17).

Not in this feature: HDR display output (upstream unfinished: bevy #26357, #26358 open), ray-traced GI.

## Today (code read 2026-12-08)

- Exteriors: EV100 = schedule of sun elevation, clamped (`sf_sky/src/sky.rs` `evaluate`), written to `Exposure` at
  `sf_sky_bevy/src/lib.rs:830` and `:991`. Interiors: fixed `SCENE_EV100` 7 (`mw_doors_bevy/src/lib.rs:390`, saved and restored there).
- Night: `exposure.min_ev100` 4.5, `sky.night.ambient_nits` 4 (`mw_assets/src/lights.rs`); E1/E1b await the owner (EX-1).
- Overcast reads as dark as night, and dusk (sun -6..-3 deg) darker: calculated in
  [research 2026-11-26](../research/exposure-overcast-2026-11-26.md) §2, not measured.
- No `AutoExposure` inserted, no tonemap or grade tunable; Bevy's default `TonyMcMapface`. Bloom on from Medium up
  (`graphics_presets.ron:145-149`).
- DLSS gets `DlssSuperResolutionExposure::Automatic` (`bevy_anti_alias-0.20.1/src/dlss/node.rs:49`): it estimates exposure itself.
- **Histories stored already exposed, so they need the exposure ratio:** clouds (`cloud_trace.wesl:817` multiplies before
  `cloud_resolve.wesl` accumulates), froxel fog (`froxel_inject.wesl:194`, history mixed at `:136`). Probe GI: no exposure
  term found in `sf_gi_bevy`. SSR, water and Solari: to check in slice 1.

## Reuse check

- **Bevy #26210** (merged 2026-12-08, after 0.20.1): meters absolute EV100, 128 bins, range -8..20, real time, starts at its first
  metered target. **#26211** (open, unreviewed, AI-assisted by its own disclosure; head `e69d2bd7`): pre-exposes the view from a 1-3
  frame old readback (`view.exposure` and `ExtractedCamera::exposure`), `AutoExposureState` in the main world, `AutoExposure::reset`
  on cuts, TAA history rescaled, DLSS SR given the exposure and pre-exposure, `HDR_CEILING` against fp16 overflow. Adopted as a
  vendored patch (CONTRIBUTING rule 4). It replaces the old spec's own meter and CPU adaptation (E3, E4).
  DLSS Ray Reconstruction is not given the exposure by that PR.
- **Bevy `ColorGrading`, `Bloom`, `Tonemapping`:** used as they are. `Tonemapping` is a closed enum, so GT7 is a patch to our already
  vendored `bevy_core_pipeline` (upstream issue #22636 asks for the same).
- **GT7 tonemapper:** Polyphony's reference code, MIT ([source][gt7]). Port it with its notice in `THIRD_PARTY_NOTICES.md`.
- **Local exposure:** nothing in Bevy and no PR found. Ours, written from Patry's published description. Wronski's
  exposure fusion demo is public domain and is the fallback method. Never from Unreal source or ports of it.

## Industry comparison (sources read 2026-12-08)

| Who | What | Ours |
|---|---|---|
| [UE 5][ue] | 64-bin log histogram, metering mask, compensation curve over scene EV100, up/down speeds, exponential near the target (1.5 stops); Local Exposure recommended for a bright exterior seen from inside | match |
| [Ghost of Tsushima][got] | Exposure mainly from illuminance, so albedo doesn't drive it; luminance only for very bright highlights. Local tonemapping by bilateral grid 64x32x64 blended 40/60 with a Gaussian against halos and ringing, ~0.25 ms on a base PS4 at 1080p with the histogram | local: match. Metering: slice 2 decides by what our frame holds |
| [Knarkowicz][kn] | Illuminance metering, sky and fog included, darkest 50-80 % and brightest 2-20 % dropped, darker key in low light | curve: match |
| [DLSS guide][dlss] §3.9 | Pre-exposed frames must pass `InPreExposure`; wrong values ghost and band | match through #26211 |

Not found, so not claimed: exposure details for RDR2, Horizon, Cyberpunk or Crimson Desert. No shipped game was found that predicts
exposure from a modelled sun + sky + cloud budget: the old weather EV bias (X2) is dropped.

[gt7]: https://blog.selfshadow.com/publications/s2025-shading-course/pdi/supplemental/gt7_tone_mapping.cpp
[ue]: https://dev.epicgames.com/documentation/en-us/unreal-engine/auto-exposure-in-unreal-engine
[got]: https://advances.realtimerendering.com/s2021/jpatry_advances2021/index.html
[kn]: https://knarkowicz.wordpress.com/2016/01/09/automatic-exposure/
[dlss]: https://github.com/NVIDIA/DLSS

## Design

### Exposure

`exposure.mode`: `auto` (interactive default), `schedule` (today's sun curve and interior EV 7: forced for perf runs, `--screenshot` and
baselines), `fixed` (`exposure.fixed_ev100`). The mode applies to exteriors and interiors alike, through one owner of the camera's
exposure: the door code stops writing `Exposure` itself and states the place's reference EV instead.

In `auto`: metered scene EV -> compensation curve -> speeds -> clamp -> rendered exposure.

- **Curve** (`exposure.comp.*`): stops over scene EV100. It is what keeps night dark, overcast ~1.5 stops under clear and storms below
  that, with no weather-specific term. Fitted from the light-budget measurement (slice 2), at these targets: clear day as today; clear
  night as EX-1's calibration; a lamp-lit interior near EV 7.
- **Clamp:** `exposure.min_ev100` stays the lamps' guard; `exposure.max_ev100` above noon.
- **Speeds:** 3 stops/s toward bright, 1 toward dark (Bevy's defaults), tunable.
- **Cuts** (door, teleport, fast travel, load, mode change): `AutoExposure::reset`. Walking through a cave mouth is not a cut.
- **Determinism:** presentation only. Gameplay, including AI light detection, never reads the adapted value.

### Light that was missing (lighting, not exposure: applies in every mode)

- **Dusk hold:** the night ambient floor keeps its on-screen value until the sky takes over. Formula and tunables: X1 in the
  2026-11-26 spec, "Twilight hold". In `auto` its input is still the schedule's EV, never the adapted one (no feedback loop).
- **Cloud ambient:** the deck's own diffuse light by day, from the weather's data brightness. X3 in the same spec.

### Local exposure

A post pass on the HDR image after TAA/DLSS and bloom, before tonemapping: bilateral grid of log luminance, base/detail split around
the metered middle, separate highlight and shadow contrast, base blended with a wide Gaussian (Patry's fix for halos and ringing).
Tunables `exposure.local.*`: on, highlight contrast, shadow contrast, detail, blend. Highlights are compressed less than shadows are lifted, so sunlit
patches may still burn. Off on the lowest presets.

### Look

`render.tonemap`: Bevy's ten + `gt7`. `render.grade.*`: saturation, temperature, highlights and shadows contrast, gain, lift (Bevy
`ColorGrading`). `render.bloom*` as today. Default stays `tony_mcmapface` until the owner picks.

### Content as data

Curve points, per-place reference EV and look defaults are records or tunable overrides in the base mod. The Image options page is a
`ui.setting` record **file** (the Graphics page's records are a Rust string today: not the model to copy). One more row needs: a file.

### Cost

Target: meter + adaptation + local exposure <= 0.4 ms GPU on High (a budget, not a measurement). One `perf ab` at the end.

## Slices

1. **Pre-exposure base.** Vendor `bevy_post_process` and `bevy_anti_alias` 0.20.1; apply #26210 + #26211 across the vendored crates; rescale cloud
   and froxel histories by the exposure ratio; check every other history and the DLSS plugin path. `schedule` behaviour unchanged.
   Tests: shaders link and validate; history ratio exact on the CPU twin or uniform; a headless app gives `AutoExposureState`.
   **Built 2026-12-08**, see "Slice 1 as built".
2. **Exposure control and missing light.** Light-budget measurement (X0), dusk hold, cloud ambient, modes, curve, clamps, cut resets, interiors.
   Decide the metering source from what the frame holds (albedo available or not) and write it here.
   Tests: dusk never darker than deep night on the CPU model; curve hits its targets; reset on each cut; an override changes behaviour.
3. **Local exposure + GT7 + grade tunables.** Tests: neutral settings are an identity; GT7 matches the reference code's values.
4. **Test level `exposure-lab`** with generic kit rows for hour, weather and tunables: open ground with bright and dark surfaces, a shaded alley, a
   lamp-lit room with a door-sized opening, a dark tunnel. Live arms: old/new exposure, local on/off, tonemapper.
   **Owner's first look here.**
5. **After the look:** Image options page, the owner's values as defaults, cost A/B, in-context check in the game, one review, wiki and ledger.

### Slice 1 as built (2026-12-08)

- **Vendored** #26210 + #26211; our differences and what was left out: `vendor/README.md` "Pre-exposure".
- **For slice 2:** add `AutoExposurePlugin` (not part of `PostProcessPlugin`), then `AutoExposure` on the camera. `AutoExposureState::ev100`
  (main world) is the adapted value, `None` until a readback. `AutoExposure::reset = true` on a cut. `correction_range` is **relative
  to the camera's `Exposure`**, in stops, positive brighter: an absolute clamp is `(ev - max_ev100)..=(ev - min_ev100)` with
  `ev = Exposure::ev100`. The curve's x is scene EV100, and compensation 0 puts the metered average at 1.0, not at mid-grey.
  The main world's `Exposure` stays the reference and the exposure of the frames after a reset. The meter and bloom both run in
  `Core3dSystems::PostProcess` before tonemapping with no order between them.
- **Colours written without `view.exposure`** feed back: the meter divides the exposure out, so a screen of them drives the exposure
  away from 1 until the clamp. Keep `correction_range` finite.
- **Histories that store exposed light, now rescaled:** TAA (PR), cloud colour (`cloud_resolve.wesl`), froxel fog
  (`froxel_inject.wesl`), underwater shafts (`water_shafts.wesl`, found in this slice), Solari's reference path tracer (PR: absolute now).
- **Checked, nothing to do:** Bevy SSR and the water's screen-space reflection and refraction (read this frame's image, no history); sun
  visibility (a 0-1 visibility); light shafts and their bloom (no history); probe GI (`probe_update.wesl`, absolute radiance);
  Solari realtime (reservoirs and world cache absolute; light tiles written and read in one frame); surface rings
  (heights and wetness); bloom (no history).
- **Order:** every render-world reader of `ExtractedCamera::exposure` (view uniform, clouds and froxels, water shafts, TAA, DLSS)
  runs in `PrepareViews` or later, after the override in `CreateViews`.
- **DLSS:** texture, scale and pre-exposure already pass through the plugin's ABI: no ABI change, no plugin rebuild. A camera without
  `AutoExposure` keeps DLSS's automatic exposure; adding or removing the component recreates the DLSS feature once. The guide
  (§3.9) says only presets J and K take an exposure and L always estimates it.

## Risks

- #26211 is unreviewed and may change: kept as its own patch file, dropped when a Bevy release has it.
- Unlit colours written without `view.exposure` no longer adapt (PR note): particles, self-lit torches, UI in the world to check.
- Grey nights if the curve is wrong; pumping when the view swings between sky and ground (trimmed histogram, centre weight).
- A new tonemapper shifts every look signed off so far: the owner picks once.

## Open questions (owner)

Taste only, answered in the test level: adaptation strength and speed, local exposure strength, tonemapper.
