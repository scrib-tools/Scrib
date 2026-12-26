# Lights

## What it does

Every Morrowind light record becomes a Bevy `PointLight` with inverse-square falloff, placed at the model's
`AttachLight` node and flickering per its record. Bevy's GPU clustering feeds them to the main pass. A few lamps
get shadow maps (see [shadows](shadows.md)). Night readability comes from an ambient floor, not from wide-open exposure.

## How it works

- **From content.** `LightCalibration::point_light` (`bevyrrowind/crates/mw_assets/src/lights.rs:126`):
  `intensity = lumens_per_radius_sq (8000) x radius^2`, `radius` 0.05 m emitter, `shadow_maps_enabled: false`,
  shadow near plane 0.25 m (`SHADOW_NEAR_Z` `:145`). `spawn_light` (`:148`) adds `BudgetedShadow`, `ShadowReach` and,
  for flicker or pulse records, `AnimatedLight` (`:226`, rewrites `intensity` only past 1.5 % change, skips hidden lights).
  Callers: `mw_exterior_bevy/src/exterior.rs:634` (placements), `level.rs:304`. `attach_lights` (`:174`) reparents the light
  under the model's `AttachLight` node. Held torches: `mw_actors_bevy/src/held.rs` (`HeldLightBudget` 12 nearest held lights, `:64`).
- **Reach follows shadow state.** `PointLight::range` is written each frame by the shadow budget as a blend of
  `ShadowReach::unshadowed` and `shadowed` by the shadow fade (`sf_sky_bevy/src/shadow_budget.rs:134`). Both scales
  are 4 x radius today (`LightCalibration::default` `lights.rs:80`; `reach` `:121`).
- **Lamp bodies.** Emissive meshes of light carriers get `GiSkipEmissive` so probe GI does not light twice
  (`mark_lamp_bodies`, `lights.rs:194`).
- **Clustering.** Bevy 0.20 GPU clustering is the default on desktop; we set no `ClusterConfig` (grep finds none).
  Extraction re-runs every frame for animated lights; per [lights spec](../../../superfargoth/docs/specs/lights.md) neither
  that nor `prepare_lights` showed up above 0.4 ms. No light budget or draw distance exists beyond the shadow budget.
- **Night brightness and ambient.** The exterior ambient floor is `night_ambient_nits` 4 (sun below -12 deg;
  `LightCalibration::apply_sky` in `mw_assets/src/lights.rs`). Through twilight it rises with the exposure *schedule*, so it keeps its
  on-screen value until the sun is at 0 deg, and is gone at 4 deg (dusk hold: `exposure.twilight.strength`, `.hold_deg`, `.end_deg`;
  strength 0 = its own fade to 0 by -4 deg). By day the cloud deck adds its own flat light, by cover, sun height and the weather's ini
  brightness over Overcast's (`sky.cloud.ambient_nits` 5000, `sky.cloud.weather_brightness`; 0 at night). Both in
  `superfargoth/crates/sf_sky/src/fill.rs`, bound by `SkyPlugin`; `SkyState::flat_ambient` is their sum, which the camera's
  `AmbientLight` and the shadow gates read, while the night glow follows the floor only. No weather is darker than night on the CPU
  model (`mw_environment_bevy/src/light_budget_tests.rs`; table in [exposure-tonemap](../../../superfargoth/docs/specs/exposure-tonemap.md)).
  The exposure floor is EV100 4.5 (owner EX-1, 2026-11-17; was 3.5). The two floors, the moon ratio and the sky glow ratio are live tunables (`exposure.min_ev100`, `sky.night.ambient_nits`,
  `sky.moon.light_floor_ratio`, `sky.night.glow_ratio`; `mw_assets::lights::add_night_tunables`, exterior only);
  the moon scatters `sky.moon.sky_scatter` (0.15) of its light into the sky (vendored per-light scale, E1b); interior cell
  ambient is 300 nits x cell colour (`ambient` `:106`). The flat ambient lights diffuse only
  (`AmbientLightSpecular(false)`, `mw_environment_bevy/src/render.rs:183`; vendor row N1, `vendor/README.md:27`).
  Moonlight is 2.5 x pi x the floor in lux, artistic (`FULL_MOONLIGHT_FLOOR_RATIO`, `lights.rs:77`).
- **Camera exposure.** `sf_sky_bevy/src/exposure.rs` (`drive`) alone writes the `Exposure` of a camera with `SkyCamera` or `CameraPlace`: the
  sun's schedule outdoors, `exposure.indoor.*` indoors, or `exposure.fixed_ev100` with `exposure.mode` fixed. In `auto`, the default, the eye
  adapts around that value; benchmark and `--screenshot` runs use `schedule` unless their own `--set` says otherwise
  (`mw_exterior_bevy/src/exposure.rs`). `mw_doors_bevy` only states the place (`camera_place`). Viewers keep a fixed `Exposure` of their own.
  A colour meant for one exposure is drawn as luminance times `view.exposure`: rain, snow and ash (`sf_precip_bevy` `nits`, at the schedule's
  EV100); a room's clear colour is `ExposedBackground` (`sf_sky_bevy/src/background.rs`), never `Camera::clear_color`. Far light sprites (only for lights with a model, `FarLight::visible_source`)
  don't follow yet. Live values: console `exposure`, and the F1 sheet. What the game's places usually meter over the reference
  (`exposure.expected.*`, `exposure.indoor.expected`) and how far the eye opens (`exposure.adapt.dark_near`) are records of the base mod
  (`bevyrrowind/base/records/tunables.ron`, read in Balmora and two rooms); the framework's defaults are its own bare sky's.
- **Storm decks.** A weather's `sky.deck_light` (sun low, sun from 45 deg) takes more of the sun than its cover does, so storms are darker
  than Overcast by day (`bevyrrowind/base/weather/extra-presets.ron`, `Weather::sun_light_factor`). Not the moon.
- **Storm fog.** `sky.fog_light` is the share of the day's fill (sky and deck light) the weather's fog scatters, full from 8 deg of sun, all of
  the light at the horizon and by night (`Weather::fog_light_factor`, applied to `Fog` in `sf_weather_bevy` `apply_fog`). Fog is lit as if from
  every side, so at 1 it is brighter than a street and often than the deck: a thicker fog makes a brighter picture. That is what Rain
  and Foggy still do. Blizzard stays brighter than Overcast. Measure with `mw_exterior_bevy` `print_storm_fog` (GPU, ignored).
- **Sky-side lights.** Sun, moon, lightning flash (`sf_weather_bevy/src/fx.rs`) and the cloud-shadow light are
  directional lights; see [sky-atmosphere-weather](sky-atmosphere-weather.md).
- **Light on a face.** `light.face.enabled`, off in the game: `FaceLight` on a camera brings one spot light without shadow onto the person talked to, by the camera's exposure,
  in dark places only (`sf_sky_bevy/src/face_light.rs`, `sf_sky/src/face_light.rs`; spec `talk-layout.md`).
- **Ray-traced path.** `PointLightProxy` turns point lights into emissive spheres for Solari
  (`sf_sky_bevy/src/proxy.rs`); GI reads a 64-light list (`sf_gi/src/lights.rs`).

**Night vision** (off: `render.night_vision.enabled`; `mw_environment_bevy/src/look.rs`): in little light the picture turns bluer before the tone curve, as the eye sees it
(`vendor/bevy_core_pipeline/src/tonemapping/night_vision.wesl`), and not at all once the eye is set for `none_ev`, so lamp-lit rooms keep their colours. **Steady highlights** (off:
`render.specular_aa.enabled`): a surface whose normal turns within a pixel counts as rougher, in `apply_pbr_lighting`; water has its own (def `OWN_SPECULAR_AA`). Both are values of the view: no shader to compile when they turn on.

## Bevy features used

`PointLight`, GPU clustering (`bevy_pbr` cluster passes), `GlobalAmbientLight`, `AmbientLight`, `Exposure`.
Vendored: DLSS cluster lookup fix #26236 (`vendor/README.md:14`), ambient specular toggle (N1).

## Switches and counters

`light.local.enabled`, live: off, every point and spot light reads hidden (`sf_sky_bevy/src/local_lights.rs`), flames stay; `--off lights`; `--range-unshadowed X` (reach scale without a map); live `flip ambient_specular`, `flip gi`. The lamp
shadow budget is live tunables (`set shadow.lamp.count 4`, `shadow.lamp.fade_m`, `shadow.lamp.map_size_px`, ...; list in
[shadows](shadows.md) "Switches and counters").
Counters: `PointShadowBudget` state, perf report light counts via `mw_devtools_bevy/src/perf.rs`.

## Known limits

- A lamp without a map lights through walls at 4 x radius; shortening to 1.5 x was rejected by the owner
  (towns and interiors darkened, [ledger](../../ledger/shadows.md), LT-reach).
- A lamp whose short reach misses every frustum never ranks for a shadow (Bevy visibility uses the current range).
- Night "too lit versus OpenMW" and the unconfirmed night glow are open (RO-16, [sky ledger](../../ledger/sky-weather.md)).

## Specs

[lights](../../../superfargoth/docs/specs/lights.md), [sky-lighting](../../../superfargoth/docs/specs/sky-lighting.md),
Morrowind light rules `bevyrrowind/docs/research/`.
