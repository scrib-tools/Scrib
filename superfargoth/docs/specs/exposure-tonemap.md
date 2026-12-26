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
- Overcast read as dark as night and dusk darker (calculated in
  [research 2026-11-26](../research/exposure-overcast-2026-11-26.md) §2): measured, and fixed as lighting, in slice 2a below.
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

In `auto`: metered scene EV -> departure from what the place expects -> speeds -> clamp -> rendered exposure.

- **Anchored adaptation** (changed 2026-12-08: slice 2a's table shows a curve over metered EV alone can't work, since Overcast at 30 deg and
  Clear at 8 deg both meter 13.6). Each place has a reference: the EV we want there and the EV its meter should read when nothing is
  unusual. Outdoors both follow the sun's elevation under a clear sky; indoors they are the place's data (EV 7 today). The eye follows
  the **departure**: `EV = reference EV + f(metered - expected)`. `f` is a curve (`exposure.adapt.*`) that follows small departures
  partly and large ones more. So clear day and clear night keep today's calibration, overcast lands ~1.5 stops under clear, and an
  alley or a cave opens up. Our inference from the table, not a technique found in a shipped game.
- **Storms darker than overcast** is weather data (`sky.deck_light` per weather, "Slice 2b"), not an exposure rule: today Thunderstorm has less
  cover than Overcast and comes out brighter.
- **Clamp:** `exposure.min_ev100` stays the lamps' guard; `exposure.max_ev100` above noon.
- **Speeds:** 3 stops/s toward bright, 1 toward dark (Bevy's defaults), tunable.
- **Cuts** (door, teleport, fast travel, load, mode change): `AutoExposure::reset`. Walking through a cave mouth is not a cut.
- **Determinism:** presentation only. Gameplay, including AI light detection, never reads the adapted value.

### Light that was missing (lighting, not exposure: applies in every mode)

Both in `sf_sky/src/fill.rs`, from X1 and X3 of the 2026-11-26 spec; what changed against it is in "Slice 2a as built".

- **Dusk hold:** the night ambient floor keeps its on-screen value until the sky takes over: above -12 deg of sun, floor(e) =
  floor(-12) x 2^(schedule EV(e) - schedule EV(-12)) x w(e), w = 1 up to `exposure.twilight.hold_deg`, linear to 0 at `.end_deg`, never
  under the floor's own curve. In `auto` its input is still the schedule's EV, never the adapted one (no feedback loop).
- **Cloud ambient:** the deck's own diffuse light by day, `sky.cloud.ambient_nits` x cover x sin(e) x the sun's transmittance in clean
  air x (the weather's data brightness)^`sky.cloud.weather_brightness`. It joins the camera's `AmbientLight` (so fog and water see it)
  and the shadow gates' fill, never the night glow.

### Local exposure

A post pass on the HDR image after TAA/DLSS and bloom, before tonemapping: bilateral grid of log luminance, base/detail split around
the metered middle, separate highlight and shadow contrast, base blended with a wide Gaussian (Patry's fix for halos and ringing).
Tunables `exposure.local.*`: on, highlight contrast, shadow contrast, detail, blend. Highlights are compressed less than shadows are lifted, so sunlit
patches may still burn. Off on the lowest presets.

### Look

`render.tonemap`: Bevy's ten + `gt7`. `render.grade.*`: saturation, temperature, highlights and shadows contrast, gain, lift (Bevy
`ColorGrading`). `render.bloom*` as today. Default stays `tony_mcmapface` until the owner picks.

**As built (contrast lab, 2026-12-13):** `mw_environment_bevy::look` (`LookPlugin`, beside `render.bloom`; `sf_sky_bevy` is at its crate
size ratchet): `render.tonemap` (Bevy's ten, all available: our Bevy has `tonemapping_luts`), `render.grade.saturation` (every section),
`.temperature` (global), `.contrast.highlights`, `.contrast.shadows`, `.gain`, `.lift` (every section), `render.sharpen` (CAS, 0 removes
it). Defaults are Bevy's own; `neutral_defaults_are_bevys_identity` holds the identity. `exposure.compensation_stops` (`sf_sky`): stops
brighter in auto, schedule and fixed; it moves the reference, not the expected reading (`exposure.expected.day` was no such knob: it
acts only in auto and only through the eye's share). Kit rows: `levels/sky-light.kit.ron` "Look" tab, scenes `level-sky-light` and
`balmora-sky-light` (check LOOK-1).

### Night vision (PA-14, 2026-12-26; built, off, awaiting the look)

In little light the rods of the eye, which see no colour, answer beside the cones, and the brain takes their answer for a blue-grey light
(the Purkinje shift). So a moonlit night turns bluer, and a red thing stands dark beside the rest.

**Method.** In the tone-mapping pass, before the curve: `q = cones and rods of (light / unit)`, `light += shift / sqrt(1 + q) * rod * unit * amount`
(`vendor/bevy_core_pipeline/src/tonemapping/night_vision.wesl`). `light / view.exposure` is the scene's light in cd/m2 in every exposure mode. A
value, not a shader def: nothing to compile when the switch turns.

**When.** The model falls off only with the square root of the light, so alone it would turn a lamp-lit room blue. `amount = strength * (1 -
smoothstep(full_ev, none_ev, EV the eye is set for))`, with the eye's EV from the view's and the grade's exposure. Our night is set for EV 4.5, rooms for 7.

**What it does to the look** (computed, share of the colour's own light added at 1 cd/m2, red / green / blue): white 0.19 / 0.75 / 1.42, orange 0.08 / 0.53 / 1.04,
red 0.01 / 0.24 / 0.41. So the night gets brighter, by up to about a stop, and blue. Nothing gets darker in itself; reds look darker beside the rest. The
check says so (lit look before correctness).

**Path.** `render.night_vision.{enabled, strength, unit_nits, full_ev, none_ev}` (`mw_environment_bevy/src/look.rs`, `enabled` false) ->
`ColorGradingGlobal::night_vision` -> the view uniform. Off is zero: Bevy's own picture. Only for views with an HDR target (the pass); a view tone mapped in the
material's shader has none. Bloom, sharpening and the interface are untouched.

**Compared.** [Ghost of Tsushima](https://advances.realtimerendering.com/s2021/jpatry_advances2021.pdf) pp. 160-172: the same place in the frame and the same model
(Kirk and O'Brien 2011), shipped. [OpenGothic](https://github.com/Try/OpenGothic) `shader/lighting/purkinje_shift.glsl` @ 4e8de8717019: the same model, numbers taken from
it. Velia `v2/render/purkinje.js`: gates it by night, as we do by the eye's EV. Not opened: Kirk 2011 and Cao 2008 themselves.

**Reuse.** Bevy has nothing for it and no crate was found. The two matrices are OpenGothic's (MIT, `THIRD_PARTY_NOTICES.md`); two other sets that were found
add 30 times the blue in the dark when read in cd/m2.

**Proof.** CPU twin and a drawn picture against it (`sf_sky_bevy/src/view_patch_tests.rs`), every tunable reaches the view (`look.rs`). Scene
`level-night-colour`, check NV-1.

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
   **2a (measurement, dusk hold, cloud ambient) built 2026-12-08**, see "Slice 2a as built". **2b (framework half,
   storm data) built 2026-12-08, 2c in part: the game adapts, outdoors and indoors**, see "Slice 2b, as built so far" and what is left there.
   Decide the metering source from what the frame holds (albedo available or not) and write it here.
   Tests: dusk never darker than deep night on the CPU model; curve hits its targets; reset on each cut; an override changes behaviour.
0. **The look choice first (owner 2026-12-13):** a high-contrast look (lit areas and lights blowing out to white with bloom, the shade
   really dark) is chosen by eye in LOOK-1 before local exposure and GT7. Local exposure must then be tuned not to lift the shade: it
   reduces contrast by design (UE "Local Exposure" docs), so its shadow contrast stays near 1 unless the owner asks otherwise.
   The grade tunables and `render.tonemap` of slice 3 are built (Look, "As built").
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

### Slice 2a as built (2026-12-08): dusk hold, cloud ambient, light budget

No research: the spec covered it. Tunables, live, bound by `SkyPlugin`:

| Tunable | Default | Today's look before 2a |
|---|---|---|
| `exposure.twilight.strength` | 1 | **0** (the floor's own curve, to the bit) |
| `exposure.twilight.hold_deg`, `.end_deg` | 0, 4 | any |
| `sky.cloud.ambient_nits` | 5000 | **0** |
| `sky.cloud.weather_brightness` | 1 | any |

- **Against the 2026-11-26 text.** The floor's scale starts at the schedule's EV at -12 deg, not at `min_ev100` (a sky without a floor would
  scale by 2^12). A strength tunable, because the window alone can't give the old fade back. Window 0..4, not -2..2: that left half
  the night's value at 0 deg. 5000 nits, not 1500: a covered sky at 10 deg of sun was still up to 0.16 stops under night (4000 just
  missed in fog). The weather's brightness travels in its preset as a plain ratio over Overcast (`SkyTerms::cloud_ambient_by_hour`)
  and the exponent is applied live in the sky, so it is a framework tunable. The sky fill **is** dimmed by cover: the
  atmosphere is lit by the dimmed sun.
- **Guarantee** (`mw_environment_bevy/src/light_budget_tests.rs`): every weather, every 0.5 deg from -12 to 45, open level ground is never
  darker on screen than in deep night; at -12 and below the sky state is equal to the bit with and without both terms.

**Light budget (measured on the CPU model).** `test -p mw_environment_bevy --lib light_budget -- --include-ignored --nocapture`. The game's
calibration and weather presets, evening of day 172, no moon. *d* = cover's factor on the sun and on the sky it lights; *c* = the cloud
shadow map's mean, on the direct sun only. Sun and fill in lux on level ground, after both. Floor and cloud in nits on a white surface (the
tunables x the ambient colour's luminance, 0.65). Scene value = ground luminance / (1.2 x 2^EV), 1 = white, ground albedo 0.3. Meter EV100 =
log2((ground + sky) / 2) + 3, sky = fill / pi + cloud: half the frame each, K = 12.5 as the vendored meter. Pairs are before / after 2a; the other columns after.

| Weather (d, c) | Sun deg | Sun lx | Fill lx | Floor + cloud nits | EV100 | Scene value | Stops vs Clear | Meter EV100 |
|---|---|---|---|---|---|---|---|---|
| Clear (0.99, 0.99) | 45 | 53625 | 16254 | 0 + 72 | 14.00 | 0.3394 / 0.3405 | 0 / 0 | 15.53 / 15.54 |
| Clear (0.99, 0.99) | 30 | 30798 | 14700 | 0 + 45 | 13.62 | 0.2866 / 0.2875 | 0 / 0 | 15.14 / 15.15 |
| Clear (0.99, 0.99) | 15 | 8417 | 11003 | 0 + 11 | 12.83 | 0.2117 / 0.2121 | 0 / 0 | 14.39 / 14.39 |
| Clear (0.99, 0.99) | 8 | 1602 | 7254 | 0 + 3 | 12.00 | 0.1720 / 0.1722 | 0 / 0 | 13.62 / 13.62 |
| Overcast (0.20, 0.46) | 45 | 4437 | 4006 | 0 + 1732 | 14.00 | 0.0410 / 0.0674 | -3.05 / -2.34 | 13.02 / 14.08 |
| Overcast (0.20, 0.46) | 30 | 2400 | 3547 | 0 + 1094 | 13.62 | 0.0375 / 0.0591 | -2.94 / -2.28 | 12.73 / 13.61 |
| Overcast (0.20, 0.46) | 15 | 542 | 2516 | 0 + 404 | 12.83 | 0.0333 / 0.0472 | -2.67 / -2.17 | 12.09 / 12.66 |
| Overcast (0.20, 0.46) | 8 | 73 | 1567 | 0 + 132 | 12.00 | 0.0319 / 0.0399 | -2.43 / -2.11 | 11.36 / 11.69 |
| Thunderstorm (0.48, 0.65) | 45 | 12292 | 11355 | 0 + 982 | 14.00 | 0.1149 / 0.1298 | -1.56 / -1.39 | 14.52 / 14.80 |
| Thunderstorm (0.48, 0.65) | 30 | 6140 | 9786 | 0 + 620 | 13.62 | 0.1003 / 0.1126 | -1.51 / -1.35 | 14.18 / 14.41 |
| Thunderstorm (0.48, 0.65) | 15 | 1074 | 6517 | 0 + 175 | 12.83 | 0.0828 / 0.0888 | -1.36 / -1.26 | 13.45 / 13.56 |
| Thunderstorm (0.48, 0.65) | 8 | 93 | 3845 | 0 + 46 | 12.00 | 0.0765 / 0.0793 | -1.17 / -1.12 | 12.64 / 12.70 |
| Ashstorm (0.33, 0.55) | 45 | 3495 | 10275 | 0 + 475 | 14.00 | 0.0669 / 0.0741 | -2.34 / -2.20 | 14.16 / 14.35 |
| Ashstorm (0.33, 0.55) | 30 | 1293 | 8170 | 0 + 300 | 13.62 | 0.0596 / 0.0655 | -2.27 / -2.13 | 13.77 / 13.93 |
| Ashstorm (0.33, 0.55) | 15 | 87 | 4677 | 0 + 104 | 12.83 | 0.0519 / 0.0555 | -2.03 / -1.93 | 12.92 / 13.02 |
| Ashstorm (0.33, 0.55) | 8 | 1 | 2551 | 0 + 32 | 12.00 | 0.0496 / 0.0516 | -1.79 / -1.74 | 12.04 / 12.10 |
| Every weather | 0 | 0 | 40 | 83.7 + 0 | 9.50 | 0 / 0.0332 | 0 / 0 | none / 7.37 |
| Every weather | -4 | 0 | 7 | 14.8 + 0 | 7.00 | 0 / 0.0332 | 0 / 0 | none / 4.87 |
| Every weather | -8 | 0 | 1 | 2.6 + 0 | 4.50 | 0.0166 / 0.0332 | 0 / 0 | 1.37 / 2.37 |
| Every weather | -12 | 0 | 1 | 2.6 + 0 | 4.50 | 0.0332 / 0.0332 | 0 / 0 | 2.37 / 2.37 |

- **Overcast was as dark as night** (0.032-0.041 by day against 0.033) and 1 stop darker with the sun at 1 deg; now 0.1 to 1 stop over it.
  Dusk had no light at all in the model between -4 and 0 deg.
- **The model has no twilight sky:** at 0 deg and below its sky gives only the night glow, so the real meter reads higher there.
  Not modelled either: multiple scattering, the lit look of the drawn clouds, fog, buildings.

**For slice 2b:**

- The compensation that gives a wanted EV is `meter EV - 3.26 - wanted EV`. Today's clear day needs -1.7 (sun 45 to 8 deg), the night -5.4.
- **A curve over metered EV alone can't meet both targets.** Overcast at 30 deg and Clear at 8 deg both meter 13.6: today's clear needs -1.6
  there, Overcast at 1.5 stops under Clear needs -2.5. With the clear's value Overcast lands ~0.65 stops under Clear at the same sun.
- **Thunderstorm is brighter than Overcast** (-1.4 stops against -2.3): its preset has less cover (0.65 against 1), so less dimming. Exposure
  keeps that order; "storms darker still" (owner 2026-11-26) needs the weather's data (`SkyTerms::overcast_dimming` per weather).
- At the schedule's exposure, Overcast 1.5 stops under Clear by cloud light alone would take `sky.cloud.ambient_nits` ~15 000.

### Slice 2b, as built so far (2026-12-08)

**The game adapts since 2c (066870fd), proven by headless tests only:** it has not been launched with adaptation on, and DLSS has never run
with a changing exposure. An app without `AutoExposurePlugin` runs `auto` as `schedule`. Left: see the end of this section.

- **One owner** (`sf_sky_bevy/src/exposure.rs`, settings and maths in `sf_sky/src/exposure.rs`). The camera's `Exposure` is always the
  reference EV (or the fixed one). `CameraPlace` states where the camera is: `Sky`, or `Indoors` with that place's data. In `auto` the
  camera also carries `AutoExposure`; the other modes remove it, so they cost and draw what they did.
- **The departure is uniform data on the GPU** (`AutoExposure::anchor`, `vendor/README.md` "Pre-exposure"), not the compensation curve:
  that is an asset with an 8-bit table over metered EV, and a moving reference would rebuild it every frame. The shader does
  `target = camera EV + f(metered - expected)`, then speeds, then `correction_range`, which is the absolute min/max.
- **f:** dark side 0.5 of a departure up to 2 stops, 0.7 beyond; bright side 0.25 and 0.6 (`exposure.adapt.*`, all guesses fitted to the
  Overcast target). Every share stays under 1, so light written without `view.exposure` settles instead of running away.
- **Expected reading** = reference + an offset by sun height (`exposure.expected.night`, `.horizon`, `.day`), measured on the rendered
  clear sky (`print_metered_clear_sky`, GPU; level view over albedo 0.3, haze 20, no clouds):

  | Sun deg | 45 | 30 | 15 | 8 | 4 | 2 | 0 | -2 | -4 | -6 | -8 | -12 | -16 |
  |---|---|---|---|---|---|---|---|---|---|---|---|---|---|
  | Reference EV100 | 14.00 | 13.62 | 12.83 | 12.00 | 11.00 | 10.50 | 9.50 | 8.50 | 7.00 | 5.50 | 4.50 | 4.50 | 4.50 |
  | Metered minus reference, north | +2.35 | +2.29 | +2.19 | +2.09 | +2.08 | +1.87 | +2.04 | +1.47 | +1.70 | +1.10 | +0.49 | -1.61 | -1.87 |
  | Toward the sun | +2.48 | +2.67 | +2.82 | +2.73 | +2.62 | +2.29 | +2.28 | +1.72 | +1.93 | +1.42 | +0.80 | -1.55 | -1.87 |

  Framework defaults: day 2.4, horizon 2.0, night -1.9; indoors EV 7, offset 0. The CPU model reads ~0.85 stops lower by day. A game whose
  places meter otherwise says so in its base mod: "2e" below has what this one read.
- **Cuts:** every black frame of a transition, another place, a reference that jumps by `exposure.adapt.cut_stops`, a mode change,
  `ExposureCut` from the app. The shader takes the first reading after a reset in the same frame, so neither the reference nor a ramp shows.
- **Metering without albedo: not built.** The raster path has no G-buffer (depth, normal and motion prepasses only; a G-buffer exists
  on the ray-traced path), so it needs a new full-screen albedo target: RGBA8 at 1707x960 is ~6.6 MB plus its writes in every
  opaque pass (estimate, not measured). The meter reads the lit image, trimmed 10 % each side, centre-weighted (`exposure.meter.*`).
- **Ray-traced path:** `pre_exposure` is off there (Ray Reconstruction is not told one); the image is corrected at tonemapping.
- **Storms: `sky.deck_light`, not `overcast_dimming`.** Dimming is bounded by the cover: even at 0.95 Thunderstorm stays 0.6-0.7 stops
  *brighter* than Overcast. `deck_light` is what the deck leaves of the sun beyond its cover, sun low and from 45 degrees; one number
  can't do it, the room between Overcast and night being ~1 stop at 45 degrees and ~0.1 at 4. It applies to the sun only, in every mode, so it
  also dims the sky's light and the AI's outdoor light level (both read the sun). Values in `bevyrrowind/base/weather/extra-presets.ron`;
  one more storm needs: a line there.

  | Stops vs Overcast, schedule | 45 deg | 30 | 15 | 8 |
  |---|---|---|---|---|
  | Thunderstorm (0.53, 0.3) | -0.45 | -0.27 | -0.14 | 0.00 |
  | Ashstorm (0.85, 0.5) | -0.73 | -0.50 | -0.20 | +0.03 |
  | Blight (0.87, 0.5) | -0.72 | -0.49 | -0.20 | +0.02 |
  | Blizzard (1.0, 0.55) | -0.46 | -0.33 | -0.18 | -0.10 |

  The 2a table's storm rows are from before this.
- **Anchored, on the CPU model** (Clear's own reading as the expected one): Overcast -1.60, -1.51, -1.30 stops under Clear at 45, 30, 15
  degrees; storms 0.07-0.44 under Overcast and 1.2-1.6 over night. The gap between storms and Overcast shrinks, because the eye follows half.

**2c, in the game** (`mw_exterior_bevy/src/exposure.rs`, tests beside it):
- The game adds `AutoExposurePlugin`. Benchmark and `--screenshot` runs set `exposure.mode` to `schedule` on the command-line layer, over mods,
  presets and the player's settings; the run's own `--set` comes later on that layer and still wins, to measure what adapting costs.
- Doors state `CameraPlace` and never touch `Exposure`. All interiors use the indoor tunables; no place has its own values yet.
- Entering the game and a successful load of a save are cuts.
- The viewers (character, clip preview, `view.rs`) spawn their own fixed `Exposure` without `SkyCamera` or `CameraPlace`, so nothing drives it.

**2d, what did not follow the eye** (headless tests; not looked at):
- **Rain, snow, ash** (`sf_precip_bevy`): their colours are as they show at the sky's scheduled EV100. Drawn as the luminance that shows so, times
  `view.exposure`. The schedule is read after `SkySystems::Apply`: the weather's is a frame old, a bright flash of rain when hours are skipped.
- **A room's background** (`ExposedBackground`, `sf_sky_bevy/src/background.rs`): the clear colour, scaled in the render world by the exposure the
  frame is drawn with (the main world's is a frame older, off by all the eye adapted in the frame a reading first arrives after a cut). On the
  ray-traced path that is the reference, and tonemapping corrects the image. The room's colour is as it shows at the EV100 its light is
  calibrated for (7). Rooms draw no distance fog, so nothing else has to match it.
- **Readout:** console `exposure`, and the same line in the F1 sheet.
- **Still constant on screen:** far light sprites (`light_sprite.wesl`, night only: their additive glow keeps its value while the town under them
  adapts; not measured, and the fix needs the schedule's EV passed into `sf_lod_bevy`); held torch models and saturated particles, on purpose.
- **Not a problem:** every gizmo, gizmo text and selection box is a dev tool; the player's markers and texts are UI, drawn after tonemapping.

**2e, the game's own readings** (2026-12-08, running game, dev build with DLSS Quality; a town, one spot, median of five views: one from
above, four level at eye height; raw `.sessions/exposure-readings/`):

| Clear, hour | 8:00 | 12:00 | 19:30 | 20:00 | 20:30 | 21:00 | 3:30 |
|---|---|---|---|---|---|---|---|
| Reference EV100 | 13.81 | 14.00 | 10.44 | 8.13 | 5.18 | 4.50 | 5.18 |
| Metered EV100 | 14.04 | 14.33 | 10.12 | 7.35 | 3.68 | 1.42 | 3.96 |
| Metered minus reference | +0.23 | +0.33 | -0.32 | -0.78 | -1.50 | -3.08 | -1.22 |

| Noon, other weathers | Rain | Thunderstorm | Ashstorm | Overcast |
|---|---|---|---|---|
| Metered EV100 | 13.06 | 12.71 | 12.50 | 11.91 |

| Rooms, one view each, reference 7 | Guild hall | Office | Cave |
|---|---|---|---|
| Metered EV100 | 1.65 | 2.53 | 4.42 |

- **The values are the game's, so they live in its base mod** (`bevyrrowind/base/records/tunables.ron`), over framework defaults that stay what
  the framework's own bare sky meters: `exposure.expected.day` 0.3, `.horizon` -0.5, `.night` -1.2, `exposure.indoor.expected` -4.7,
  `exposure.adapt.dark_near` 0.35. One more: a record there.
- Clear at every hour read and both rooms settle within 0.3 stops of the schedule (at 21:00 the floor holds), and Overcast shows 1.44 stops
  under Clear at noon: `the_game_reads_its_own_clear_weather_as_usual` puts the readings above through the records and the tunables.
- **Weak:** the indoor value rests on two views. The cave read 2.1 stops over it, so it closes to EV 7.6 instead of opening: a place record's job.
- **The storms read brighter than Overcast**, against the light budget and the owner's target.

**Left in slice 2** (files and plan: `.sessions/exposure.md`): the `sf.exposure.place` records registered and read; live reload of the storm
values.

**2e, storms** (2026-12-09): they metered brighter than Overcast because of their fog, lit as if from every side. `sky.fog_light` (weather data) is the share
of the day's fill the fog scatters; the night keeps all of it. Held by `a_storm_is_darker_than_overcast_through_its_fog`. Blizzard stays brighter than
Overcast. To read again in the game: the storms at noon; Rain and Foggy still meter brighter than Overcast.

## Owner

- The goal and the look: "Goal" above, with their dates. The page of answers for the look: LOOK-1.
- Night vision: Owner, 2026-12-26, choosing from the page `docs/reviews/papers-2026-12-26.html`: "to add to the todolist right now". Off in the game until its look (NV-1) and its cost passed.

## Risks

- #26211 is unreviewed and may change: kept as its own patch file, dropped when a Bevy release has it.
- Unlit colours written without `view.exposure` no longer adapt (PR note): particles, self-lit torches, UI in the world to check.
- Grey nights if the curve is wrong; pumping when the view swings between sky and ground (trimmed histogram, centre weight).
- A new tonemapper shifts every look signed off so far: the owner picks once.

## Open questions (owner)

Taste only, answered in the test level: adaptation strength and speed, local exposure strength, tonemapper.
