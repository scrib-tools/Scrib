# Sky, atmosphere and weather

## What it does

One game clock drives a physically based sky (Bevy `Atmosphere`, sun, moon, stars, exposure, ambient floor). A
weather state (a pure function of records, seed, overrides, clock and the camera's climate) blends haze, dust, cloud
cover, fog, precipitation and wind, so changes glide. Volumetric clouds, fog and froxel god rays are our own passes.

## How it works

- **Sky plugin.** `SkyPlugin` (`superfargoth/crates/sf_sky_bevy/src/lib.rs:290`): `advance_clock` on `FixedUpdate`
  (`:515`), then `SkySystems::{Clock, RenderPath, Apply}` in `Update` (`:315`-`:331`). `evaluate_sky` fills `CurrentSky`;
  `apply_lights` writes sun and moon (`:689`), `apply_cameras` writes `Exposure`, `AmbientLight` and the airglow
  (`:712`). Cameras with `SkyCamera` get Bevy `AtmosphereSettings` and `AtmosphereEnvironmentMapLight` (`:602`); removed
  indoors. `place_atmosphere` keeps the planet under sea level after floating-origin shifts (`:588`).
- **Calendar (C3).** The date is a view of the clock's instant through `sf_calendar::CalendarView` (a resource; the
  content's `sf.calendar` `main` record, Morrowind's in `bevyrrowind/base/records/calendar.ron`, inserted in
  `mw_exterior_bevy` `exterior.rs:490`). `sync_calendar` (`sf_sky_bevy`) gives the sky its day and year length;
  `mw_rpg_bevy` `services::sync_clock` writes the `MWScript` date globals from it. Spec: clock.md "Calendar (C3)".
- **Medium and weather scales.** `build_medium` (`:399`) bakes the density and phase LUTs (256^2,
  `SkyRenderOptions::medium_resolution` `:132`) only when the atmosphere model changes. Haze and dust are live
  `ScatteringMediumScales` (`update_medium` `:534`, steps 0.05/0.02/0.02, at most every 0.25 s,
  `MediumStats`). On a scale change the cached static pass recomputes once on the GPU: the combined medium LUTs (P1b
  `medium_lut.wesl`: unit falloff and phase x live coefficients, stock layout), then transmittance and multiscattering;
  every other pass samples the combined LUTs with stock single fetches.
- **Vendored `bevy_pbr` atmosphere patches** (`superfargoth/vendor/README.md`): `AtmosphereStaticLutCache` (`:23`),
  P1 live medium scales (`:24`, `vendor/bevy_pbr/src/medium.rs`), N2 airglow (`:29`: night sky glow in the sky-view LUT, so
  sky, env map, fog and clouds all see it), N1 ambient-specular toggle (`:27`), surface weather hook (`:26`).
  The transmittance LUT holds optical depth (bevy #26208 part), and the aerial perspective's segment transmittance is
  a depth difference read from upward rays (`bruneton_functions.wesl` `sample_transmittance_lut_segment`): stock f16
  transmittance underflowed under weather haze and drew coloured bands on far terrain at eye level (SK-HB).
- **Sun visibility in the haze (FG-12, A1-A3).** One rule, `sf_atmos_bevy/src/shaders/sun_visibility.wesl` (cascades,
  terrain far map, cloud shadows; the froxels import it). `sun_visibility.rs`: a half-res march per pixel (16 samples,
  5 km reach, lit beyond, 3x3-clipped history; a ray that stops at geometry takes `ceil(16 sqrt(reach / 5 km))` of them, the
  sky ray's spacing: `sky.sun_vis.adaptive_samples`, on, `sf_atmos/src/sun_visibility.rs` `sample_count`) gives `V_atmo` (weighted by Bevy's medium) and `V_fog` (our fog past the
  froxels). The vendored aerial LUT writes the sun's single scattering apart (`aerial_view_key_lut`); `render_sky` takes
  `total - (1 - V_atmo) key`, so the sky fill, multiple scattering and moon stay; the composite's fog sun term x `V_fog`.
  The result is half resolution, one ray per texel (the nearest geometry of its 2x2 block), with the texel's scene distance in
  blue (0 = sky): `render_sky` (`light_shaft_open`) and the composite (`sun_vis_common.wesl` `sun_vis_read`) take the texels of
  the pixel's own kind, sky or geometry by depth, and the resolve never blends the two kinds (BG-291, twin
  `sf_atmos::sun_visibility::{tap_weight, read, resolve_kinds}`).
  `--off sunvis` = stock. The older AS (LUT x far map, blocky) and LSO (screen-space mask, dark disc) are off, A/B arms
  (`sky.aerial.shadow`, `sky.shafts.enabled`). Spec: aerial-shadow.md "Architecture review".
  Sky shafts (FG-13, `sky.sun_vis.sky`, cloud lab K): sky rays march to 32 km and `render_sky` masks their key light;
  the clouds composite masks the haze in front of a cloud the same way (`cloud_composite.wesl`, key LUT at the cloud's
  depth, twin `sf_atmos::sun_visibility::mask_cloud_front`). Spec: aerial-shadow.md "Sky shafts".
- **Env map.** Bevy refilters the sky env map every frame (~0.7 ms a run); `EnvMapRefresh` keeps the result for N = 8
  frames (`sf_sky_bevy/src/env_refresh.rs:24`), so it costs ~0.09 ms a frame. Bevy timings appear only on frames a pass
  runs: the perf report shows `GPU ms/run` and `runs/frame` and sums the per-frame share (`sf_diag` `PassTiming`).
  A run still lands on one frame (a ~0.7 ms spike every 8th); spreading it over frames (UE-style) is not done.
- **Clouds in the env map** (off, `sky.clouds.env.enabled`): `superfargoth/crates/sf_atmos_bevy/src/env_clouds.rs` marches one cube face a frame into a kept
  layer and blends it over the sky's cube before each filtering; surfaces of that camera then keep
  only `sky.clouds.env.flat_share` (0) of the flat deck light (`thin_flat_light`, render world only); spec `clouds-in-sky-light.md`.
- **Night sky.** Stars, textured moons and sun glare are drawn after the water and before the cloud composite (`night.rs`); the moon
  light is separate from the drawn disks. Morrowind's moons follow OpenMW's path model (`mw_weather/src/moons.rs`) under
  `MoonHorizon::Rise` (default since 2026-11-17): opaque and textured from the horizon, dimmed by the atmosphere's
  transmittance; `OpenMwFade` (hidden below 30-40°) is the classic rule. Each moon also draws its own small glow under
  its disk (`sf_sky::Moon::glow`, NS-3c), hued by its texture's average colour on the GPU and scaled by its own light at
  its phase and the transmittance; the single moonlight (and its white atmosphere halo) is unchanged. Raster or Solari path switch: `path.rs`; DLSS/TAA: `upscale.rs`.
- **Sun glare over silhouettes** (off, `sky.sun_glare.enabled`): after the upscaler a one-pixel measurement of how much of the disk is seen, then
  light added over what stands before the sun (`superfargoth/crates/sf_sky_bevy/src/sun_glare.rs`; spec sun-glare.md).
  The glow in the sky itself has the player's switch and strength (Options, Graphics: `sky.sun_glow.*`, resource `SunGlow`).
- **Clouds and fog.** `CloudsPlugin` (`sf_atmos_bevy/src/lib.rs:229`): a half-res raymarch lit through the atmosphere
  LUTs, temporal resolve, depth-aware composite after the water (Bevy's transmissive pass) and `render_sky`, before
  transparents; the trace and composite read a depth that holds the water, so weather covers sea like land (W-ORDER,
  [render-order](../../../superfargoth/docs/specs/render-order.md) "Frame graph")
  (`render.rs:53`-`:67`). Cloud shadows: a 1024^2 toroidal map given to `CloudShadowLight` as a
  `DirectionalLightTexture` (module doc `lib.rs:1`). Noise: v1 value-noise shape RG8 128^3 + detail R8 32^3
  (`sf_atmos/src/noise.rs`); v2 = cloudscape port (CL-1, `sf_atmos/src/noise2.rs`: Perlin-Worley/Alligator shape RGBA8
  128^3, Alligator detail RGBA8 64^3, curl RGBA8 snorm 128^2), generated off-thread on first `sky.clouds.noise.v2`
  on (~0.75 s release, + box mips) and swapped into the same bindings by `sf_atmos_bevy/src/noise2.rs:update_noise2`.
  With v2 bound (`shape2.rs:v2_bound`) calm decks run the cloudscape port (CL-2..CL-5): density `density2.rs` / `cloud_density.wesl`,
  lighting `light2.rs` / `cloud_trace.wesl`, sky irradiance pass `cloud_irradiance.wesl`, curl binding 7, irradiance 8;
  storm cells keep S3. Off by default until WE-20 (`scene level-cloud-lab`, N toggles). In a storm (map storm scalar > 0) the density samples the shape noise
  in world altitude, tops follow coverage (domed cells), an anvil shelf spreads above h 0.72, the base erodes ragged and
  cells shrink by threshold at the region edge; calm decks run the old functions (S3, `CumulonimbusShape`,
  `sf_atmos::combine_density_shaped`; `--off cbshape` = old profile). `Fog` (`:112`): analytic height fog and ground banks in the same
  node, plus a froxel volume near the camera (god rays, shadowed and point-lit fog; `render.rs:1069`) that reads the
  terrain's far shadow heights (`FogShadowHeights` `:129`). Fog fill adds the camera's ambient (`view_ambient` `:457`).
  Valley fog (`sky.fog.valley`, on): a weather's `fog.valley` lies on the low ground of each place: `mw_exterior_bevy/src/fog_ground.rs` gives the
  ground, `sf_atmos_bevy/src/fog_map.rs` resolves the map and marches each view's optical depth, every fog reader takes it (`weather/fog.md`).
  Ground-fog banks: the half-res trace (`shaders/cloud_trace.wesl`, 6x6-window depth) records the bank ratio at the
  window's nearest and furthest depth as packed (distance, bank) pairs in `dist` G/A; the resolve keeps the far pair's
  history by open/cut population, the near pair's by near distance; the composite blends them by each pixel's
  log-depth with bilateral depth weights (FOG-BANK, `sf_atmos::bank_edges`, `FogBankEdges`; spec `weather/fog.md`).
  The clouds sit inside the fog column: the composite evaluates the fog again to the clouds' tap-weighted depth and
  puts only that part in front of them, the rest behind (`rgb = L_f + T_f·C + T_c·(L − L_f)`, UE5/Frostbite; WE12-FIX,
  `FogCloudSplit`, `sf_atmos::compose_fog_split`), and the far weather (rain curtains, fog by location) has its own volume (`far_weather_march.wesl`), read at each pixel's or slice's distance by `medium_to` (`far_weather.wesl`; switch `sky.far_weather.volume`).
  The cloud colour has the same pair: a texel over two surfaces also keeps the low clouds up to the nearest one (target `near`,
  `sky.clouds.near_edges`, `sf_atmos::cloud_edges`), so a low deck in front of a ridge reaches its outline (BG-291).
  Under the checkerboard the trace takes that window over the whole 2x2 block (plus the composite's 1-px bilinear reach)
  and classes it along the block's centre ray, so silhouette blocks keep one open/cut class across phases; a texel whose
  history held only the other population shows its same-population 3x3 mean, and the stored cloud distance accumulates
  like the colour (S1, `CloudEdgeStable`, `sf_atmos::temporal::depth_window`; `--off cloudedge` = old window, raw sample).
  Far rain (CW-1 + S2 fixes, `far_weather_shaped`, CPU twin `sf_atmos::storm`): map precipitation × the clouds' rain
  cores (from just under the coverage threshold) × a profile reaching up to the visible base, its region edge re-blended over
  `StormShape::edge_m` (64 m, ±48 m noise) from 4 map taps at ±band, widened to the sample spacing along the ray
  (`edge_half_width`) and back to the band within 128-256 m of the camera (the near FX hand-off),
  integrated in closed form over 16 fixed segments (no jitter: a smooth function of the ray).
  Froxel history (`shaders/froxel_inject.wesl`): per-froxel R3 jitter, history reprojected with last frame's
  clip-from-world and read at the froxel centre (off screen or past `far`: this frame alone), then clipped to the
  min/max box of this frame's 3x3 samples in the slice (Karis 2014 TAA clip; 16x16 workgroups write 14x14 tiles,
  the apron is the box) at weight 0.95 (`FroxelSettings::clamp`, `HISTORY_CLAMPED`; FOG-CLAMP, `--off fogclamp` =
  unclipped 0.9).
  Translucents (drawn after the composite) fog themselves with one fetch of the translucent media volume
  (`FroxelVolume` / `sf_render_order_bevy::TranslucentFog`; `translucent_fog.wesl` `froxel_fog_lookup`): the froxels' tiles,
  their slices continued at the same ratio to `sky.translucent_fog.reach_m` (32 km; High 160x90x107,
  `sf_atmos::translucent::TranslucentGrid`). The compute pass `shaders/translucent_media.wesl` (after the cloud resolve
  and the sun visibility, `render.rs` `media_pass`) writes per texel what an opaque pixel at that distance gets: the froxel fog, the analytic layers
  past it (`froxel_common.wesl` `fog_column`, shared with the composite) and Bevy's aerial perspective (aerial view LUT,
  mean transmittance), froxels on or off (BG-16; Hillaire 2020 EGSR 5.4). Cloud taps and sun visibility are read once per column (`CloudColumn`, `sun_vis_column`). `sky.translucent_fog.depth_cut` (on, BG-357): each column stops one slice past the furthest solid pixel of its tile and the 8 around it (`column_end`; off with MSAA), so **texels behind the scene depth hold old data: only depth-tested fragments may read the volume**. Switch `sky.translucent_fog.far_media` (Features
  panel; off = the froxels alone). Blended `StandardMaterial`s are swapped to `FroxelFogMaterial` (`transparent.rs`,
  `fog_translucents.rs`).
- **Weather that travels (`weather.moving`, off).** `moving_switch` in `sf_weather_bevy/src/lib.rs` calls `WeatherBook::set_moving` (`superfargoth/crates/sf_weather/src/regime.rs`): one main weather for
  a world, and rain, storms and fog as patches that drift over it, from records (`bevyrrowind/base/weather/moving.ron`). The map of it:
  `sf_weather/src/chart.rs`, `bevyrrowind weather map`; in the running game: `sf_weathermap_bevy/src/lib.rs` (switch `weather.map.enabled`, off; pixels from `sf_weather/src/picture.rs`). Spec: `superfargoth/docs/specs/weather/patches.md`.
  Test level: `weather-lab` (`mw_exterior_bevy/src/level/weather_lab.rs`), climates drawn as letters (`sf_weather/src/drawing.rs`, level field `climates`).
  The resolve pass blends the patches too (`sf_weather/src/map.wgsl`, `WeatherMap::gpu_patches`); redrawn when they have moved enough to show.
  The land steers them (`superfargoth/crates/sf_weather/src/ground.rs`: slopes, rain shadow, valleys, way inland; heights from
  `bevyrrowind/crates/mw_exterior_bevy/src/strike_land.rs`, or a drawn land's `relief`).
  Live factors on the patches: `weather.patches.amount/size/speed/land`; one put over a place for a time: `WeatherRequest`
  (`sf_weather_bevy/src/request.rs`), from a rule file's effect `Weather(..)`, the console's `weather.park` or the lab's panel.
  A generated world has its own climates and heights: `sf_weather/src/classes.rs`, `mw_environment_bevy/src/world_climates.rs`, `bevyrrowind/base/weather/world-classes.ron`.
  Where the player stands: `WorldWeatherMap::under_patches`. A patch's own lightning: `sf_weather/src/storm.rs`; the ground its
  rain wets: `sf_surface/src/rained.rs` (128 m nodes, not saved: a loaded game steps the last hours again).
- **Weather.** `WeatherPlugin` (`superfargoth/crates/sf_weather_bevy/src/lib.rs:184`): `evaluate` into
  `CurrentWeather` (`:223`), then `apply_sky` (`:318`), `apply_clouds` (`:354`), `apply_fog` (`:379`), `apply_wind` (`:427`),
  precipitation, lightning flash and sound cues (`fx.rs`). Distant weather: a world weather map mirrored to
  `CloudWeatherMap` (`:291`, `sf_atmos_bevy/src/weather_map.rs`). Surface weather (wet, puddles, snow, ash) steps in
  `surface.rs` and shades through the vendored SW patch.
  Presets: Morrowind's ten from the ini plus extras copied from a base and patched by data (Windy = Cloudy + a dry gale;
  `mw_weather::EXTRA_PRESETS`, `bevyrrowind/base/weather/extra-presets.ron`); `--weather`, the C key and BRP `set weather` take
  any preset name or record id (`mw_environment_bevy::weather::parse_weather`).
  A redraw counts only once its meshes were drawn (`sf_sky_bevy` sun_view.rs `SunViewReport`: Bevy skips meshes whose shadow pipeline is building).
  `weather.precip.enabled` off (live): what falls is not drawn and its map not redrawn, the weather goes on (`sf_precip_bevy` `PRECIP`).
  Shelter (`sf_surface_bevy` shelter.rs, exposure.rs) and precip occlusion (`sf_precip_bevy` occlusion.rs) are top-down caster maps
  around a world-texel-snapped centre; every caster draws its level at a fixed LOD distance (vendored `bevy_render`
  `RenderViewLodDistances`: 0 m near, 150 m far level), whatever the camera, and cover exposure eases toward each redraw (~2 s,
  world-anchored, kept across a big_space recentre). The captures are one-frame views of Bevy's shadow pass owned by a
  `DepthViewAnchor` (`sf_sky_bevy/src/sun_view.rs`): Bevy's `extract_lights` strips an anchor's shadow tables every frame, so
  `extract_anchors` runs after it (2026-11-17; unordered, about every other capture was dropped and the old texels sat under the new
  centre); a dropped anchor capture logs a warning. Only the static world casts: skinned meshes and everything under an `Animator`
  (`mw_exterior_bevy/src/shelter_casters.rs`) are out. The static scene's batches cast too (`IndexedCasterBatch`, BG-276,
  2026-12-09; leaf batches into the canopy map), and a cell commit or release near a map redraws it (`StaticCastersChanged`). Read a capture back as numbers with console `surface probe` (dev tools page).
  A shelter redraw with more than `surface.shelter.casters_per_frame` casters (700; 0: whole) is drawn in parts (at most 12 for all maps of a level together, `shelter_slices.rs` `MAX_PARTS`), one view a frame,
  the near maps first (`sf_surface_bevy/src/shelter_slices.rs`, `sun_view.rs` `ViewPart`: the first part clears, the rest load);
  the pack takes the map in after the last part. A new mesh redraws a level only if it can cast into it (BG-356).
- **Wind.** One field (`sf_wind`; `WindField`, `superfargoth/crates/sf_wind_bevy/src/lib.rs:65`): the weather's gusty wind plus
  local sources, stepped in `PostUpdate` and uploaded with last frame's copy. Shaders call `wind_sample*`
  (`superfargoth/crates/sf_wind_bevy/src/wind.wesl:64`), the CPU `WindField::sample`. **Shelter:** a `WindShelterVolume`
  (`superfargoth/crates/sf_wind_bevy/src/lib.rs:176`) is a box that follows its entity and leaves only `factor` of the weather's wind inside, back to full over `edge` meters outside;
  overlaps take the calmest, local sources blow on, the 16 nearest the origin count
  (`superfargoth/crates/sf_wind/src/shelter.rs:48`). Felt by what samples the field: mesh groundcover and particles. Rain lean,
  blade grass (`GrassWindFrame`), fog and cloud drift read the weather's mean wind, so no shelter there.
- **Blocked sky light (on by default since 2026-12-14, `gi.sky.enabled`).** `sf_surface_bevy` sky_visibility.rs/.wesl marches those heights, and the near
  columns' undersides from a capture from below (shelter.rs `UndersideFrame`, only while it is on), and dims the sky's light where
  little sky is seen. Limits (one interval per column, near map only): `superfargoth/docs/specs/gi.md` "Outdoors" O1.
  Water is in no depth prepass, so it reads a second layer marched where the pixel's ray crosses a water body's rest level
  (`sf_render_order_bevy::RefractivePlanes`, filled by the water), not the bed's; its SSPR takes out the same sky term (BG-279).
- **Exposure and night.** Exposure range floor EV100 3.5 and the night ambient floor come from the game
  (`bevyrrowind/crates/mw_assets/src/lights.rs:93`); see [lights](lights.md).
- **Pre-exposure (built, unused).** With Bevy's `AutoExposure` (+ `AutoExposurePlugin`, not added by the game yet) the view renders
  at the adapted exposure: the vendored `bevy_post_process` overwrites `ExtractedCamera::exposure` in `RenderSystems::CreateViews`.
  Read the exposure in the render world after that set, or `view.exposure` in a shader; never the main world's `Exposure`. A
  temporal history that stores exposed light multiplies what it reads by `sf_atmos::StoredExposure::step` (clouds, froxels and
  water shafts do). Details: `superfargoth/vendor/README.md` "Pre-exposure".

## Bevy features used

`Atmosphere`, `ScatteringMedium`, `AtmosphereSettings`, `AtmosphereEnvironmentMapLight`, `SunDisk`,
`DirectionalLightTexture`, `Exposure`, `GeneratedEnvironmentMapLight`, STBN blue noise (vendored file) for cloud jitter.

## Switches and counters

`--off sunvis|clouds|fog|froxels|godrays|fogdither|fogjitter|foghistory|fogbank|fogclamp|cloudfog|stormshape|cloudedge|cbshape|transfog|envslice|skymotion|surface`
(`mw_game_core/src/perf.rs:135`); live `flip ambient_specular`, console `surface set|dump|clear`, weather overrides
(`WeatherOverrides`). GPU spans `clouds_shadow|trace|resolve|composite`, Bevy `atmosphere_luts`; `MediumStats`
(`rebuilds`, `scale_updates`), `WeatherStats`.

Tunables (T5a, quality level at `Preset`): `sky.clouds.map_per_sample` (live, into `Clouds.settings.quality`), `surface.puddles`
and `surface.shelter` (live, `SurfaceSettings`; `--off puddles|shelter` at `CommandLine`), declared in
`mw_environment_bevy/src/quality_tunables.rs`, bound by `quality_presets::bind_live`.
Moss (`surface.moss.*`, off; `sf_surface_bevy/src/moss.rs`, `layer.wesl` `surface_moss_amount`): a third cover look, how much from `Climate.moss` in layer 1 of the cells texture; grows only on the ground and on meshes marked `SurfaceGrowthReceiver`. Its look: record `mw_surface/moss` (`bevyrrowind/base/weather/surface-looks.ron`, a picture drawn from noise, live on save: `mw_exterior_bevy/src/surface_looks.rs`). Scene `level-moss`.
Puddle water level is a share of the surface's own relief (terrain: `surface.wesl` `relief`, from each layer's mean and p90 height), capped under the tops; hollows flood from `surface.puddle.flood_start_m`, terrain keeps `surface.wet.ground_film` of the wet film (uniform slot `puddle`). Cap: `surface.puddle.level_cap` (0.6, `sf_surface_bevy/src/puddle.rs`,
uniform `misc.z`), lifted by terrain hollows (`layer.wesl` `surface_puddle`); twin `sf_surface::layer::puddle_level`.

## Known limits

- Translucents: the media pass (`render.rs` `media_pass`, after the cloud resolve) takes the bank march, clouds, rain and sun
  visibility of an opaque pixel (BG-16, BG-293), but a surface inside a cloud gets all or none of it (one
  mean distance per texel); past the reach the last slice holds; the medium is one value per 16 px tile, filtered.
- `atmosphere_luts` rose 0.36 -> 0.84-0.93 ms with P1 (per-sample term sums); P1b restores stock single fetches, expected
  back near 0.36 ms, not yet measured ([ledger](../../ledger/sky-weather.md)).
- Local storms seen from outside look like a wall with a shimmering border (WE-10); rain and clouds not drawing over
  distant water (WE-7, cause: water drawn after the weather) is fixed by W-ORDER, awaiting owner (WE-11); no visible god rays at sunrise in fog (FG-10); weather fog vanishes at night (FG-8, WE-9 causes 1 and 3).
- A weather medium change moves the sky through the GPU LUTs (no CPU bake); a model change still bakes on the render thread.

## Specs

[sky-lighting](../../../superfargoth/docs/specs/sky-lighting.md), [weather](../../../superfargoth/docs/specs/weather.md),
[clouds](../../../superfargoth/docs/specs/weather/clouds.md), `superfargoth/docs/specs/surface-weather.md`.
[aerial-shadow](../../../superfargoth/docs/specs/aerial-shadow.md).

## Storm light (BG-288)
A weather with `sky.sun_breaks` keeps the whole sun in its beam; the cloud shadow map (`sky.deck_shadow`, its strength) darkens the land. `Weather::deck_terms` (sf_sky/src/weather.rs) fades it out below 8 deg of sun. The clouds get `DirectionalLightAtmosphereScatter` x `sky.deck_sun` (uniform `deck_sun`); past the map `CloudSettings::mean_shadow` (sf_atmos/src/deck.rs); `sky.eye_dark` scales the eye's dark share outdoors. Switch: `sky.breaks.enabled`.

## Lightning (WE-25)
`sf_weather/src/bolt.rs` grows a strike's bolt from its seed (port of bevy_elements), `strike.rs` picks the highest of 8 spots around it; the land comes from
`mw_exterior_bevy/src/strike_land.rs` (terrain and placed objects, the same for every co-op peer). `sf_weather_bevy/src/lightning.rs` draws the ribbons, the
flash (a light without shadows) and the cloud glow from one envelope, at most `sky.lightning.max_flashes` a second. The flash and the glow are capped against
what the camera shows as white (`sky.lightning.flash_max`), with the exposure from before the flash. Scene `lightning`. `CallLightning` aims one.
Without lightning `apply_lightning` and `draw_bolts` do not run (`lightning_waits`: a strike this frame, one that shows, thunder to come, the bolts
not hidden yet, or the precipitation switch turned), and the gauge `weather/fx/ms` has no value in such a frame. What they keep between frames is in
`LightningDue` and `BoltPool`: something new that has to end after a flash goes there and into the condition. Indoors, where the host may take
`CloudCamera` away first, `draw_bolts` puts the pool away without a camera, so nothing runs there either.
