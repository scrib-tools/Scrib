# Underwater: as-built notes (archive of water-underwater.md)

Moved from [water-underwater.md](water-underwater.md) on 2026-11-28 (U5-S, spec size). History, not current truth:
the wiki page `docs/wiki/engine/terrain-and-water.md` and the code are. Sections keep the spec's headings.

## U4a: waterline in the post (`Split` draws)

- **As built U4a1 (2026-11-28).** `sf_water/src/waterline.rs`: `waterline_s(p0, iterations, displaced)` (`displaced(x0)` =
  `(dx, absolute height, dz)`; 0 iterations = no inversion), `grid_ndc(i, w)` (w < 2 taken as 2), `grid_dims(grid, aspect)`
  (rows `ceil(grid / aspect)`, at least 2; bad aspect = 1); defs `WATERLINE_GRID` / `WATERLINE_ITERATIONS` in
  `waterline::TUNABLES`, not registered yet (U4a3 binds them). Tests `waterline_tests.rs` (7): the spec's cases plus a
  Gerstner wave (k·A 0.4) whose inversion error shrinks to < 1 cm by 4 steps.
- **As built U4a2 (2026-11-28).** `water_common.wesl` `surface_at(p, disp, wave_s, shore, shore_s, bed, x0, camera)`
  (WGSL takes the textures as arguments; time = `p.misc2.x`) = the chain the clipmap vertex shader ran (shore sample,
  scales, bed slope, shore waves, cascades); `water_material.wesl` `vertex` now calls it, same maths, no picture change.
  `water_velocity.wesl` keeps its own chain (two frames, previous cascades). Test `clipmap_vertex_draws_the_shared_surface`.
- **As built U4a3 (2026-11-28).** The grid is a **fragment pass**, not a compute dispatch: `R16Float` is a render attachment
  on every adapter but a storage texture only with an optional feature (wgpu-types 29 `format.rs`). `render.rs`
  `underwater_pass` draws `water_waterline.wesl` (`waterline_s` in `water_common.wesl`, the twin of `sf_water`'s, through
  `surface_at`) into the view's grid (`GRID_FORMAT`, re-made on a resize), then the post. `UnderwaterUniform` gains `line`
  (mode `LINE_WHOLE` / `LINE_GRID` / `LINE_FLAT`, flat level, steps, grid) and `grid` (size + texel steps, filled in prepare
  from the view's aspect). Grid = camera in the ocean, with the passes' params (`WaterRender::params`, the ocean's when
  shown); any other body takes the flat line (`eye.y + depth`) per pixel, no grid draw (a wavy clipmap lake would be
  flat: noted, none ships). A split view with no grid yet (pipeline compiling) gets no post that frame. `post_on` = Under,
  or Split with `water.waterline`; `sky_occluded` only Under. Switch `WATERLINE` (costs `water_underwater` +
  `water_waterline`), part `waterline` (`Kind::CommandLine`: live in the Features panel); grid tunables bound live.
  Scene `wa-waterline`. Tests `waterline_grid_and_post_match_their_rust_side`, `split_camera_uniform_carries_the_waterline`,
  `underwater_post_is_gated_on_the_medium`, `waterline_switch_registered_and_live`, perf `Off` "waterline".

## U4b: no double fog, plane exit distance

- **As built U4b1 (2026-11-28).** `sf_water/src/underwater.rs` `fog_distance(scene_d, s, h, p0, dir)` (exit clamped ≥ 0,
  ε = `EXIT_MIN_RISE` 1e-6, a maths guard) and `below_source(live_depth, snap_depth: Option<f32>) -> BelowSource`:
  reverse-Z device depths, `Snapshot` when `live <= snap`, `Live` when nearer or no snapshot. Tests `underwater_tests.rs`
  (5, exact as "Test" above + eye above the line → no exit). WESL twin in U4b2.
- **As built U4b2 (2026-11-28).** `water_underwater.wesl` shares `fog(in)` between two entries: `underwater` (blend path:
  MSAA, deep `Under`, a camera sub-viewport, or no snapshot this view) and `underwater_replace` (`REPLACE`, layout
  `underwater_replace_layout`: + live colour, snapshot colour/depth, the snapshot's draw arguments). `fog_distance` /
  `from_snapshot` are the WGSL twins (∞ = `FAR` 1e30); the exit (`t0 + fog_distance(scene_d − t0, s, dir.y)`, t0 = eye to
  near plane) runs only on a split view: deep `Under` keeps U3's whole distance, since `SkyOccluded` leaves no sky to
  show through a plane exit. "Snapshot drew" = the gate's instance count (`args[1]`), or an always-drawn `[3, 1, 0, 0]`
  buffer on a gateless view; the pass makes the bind group after `post_process_write` (Bevy's SSR does the same mid
  main pass). Test `replace_pass_matches_its_rust_side`.

## U4c: meniscus band

- **As built U4c (2026-11-28).** `sf_water::waterline` `meniscus_weight` / `refract_offset` (exact tests, + the strip
  reads above the line in order) and the five tunables; `water_underwater.wesl` twins, film on both paths (blend path:
  in-scatter mixed toward the film, transmittance × (1 − w)), refraction on the replace path only, live colour now
  filterable and read with the grid sampler. `sg.water` membership is `WaterQuality::waterline_refraction` (High/Ultra),
  applied in the extract (`UnderwaterUniform::with_quality`). Test `meniscus_film_and_refraction_match_their_rust_side`.

## U4d: CPU/GPU agreement, band from the wave height

- **As built U4d (2026-11-28).** `sf_water::waterline` `Drive {Off, Waterline, Deep}`, `drive` (edges inclusive to the
  waterline), `band`, `significant_height(m0)` + `crest_hs`, `margin_m`; `CameraMedium` keeps `gap_lo`/`gap_hi` (`+inf`
  = no water). `Hs` is read from the uploaded `h0` bytes (`texel_variance`, max of a transition's two ends) into
  `WaterWaveHeight`, the shore term from the blended `ShoreWaves`; no `× WaveTerms.amplitude`: `SpectrumParams.amplitude`
  is already in `h0` and the GPU applies no body scale. Non-ocean bodies (drawn flat) get the margin. No hysteresis: the
  band's edges are where the line is off the lens. Tests `waterline_tests`, `drive_follows_the_band_not_the_cpu_state`.

## U2: surface seen from below (Snell window, TIR)

- **As built U2 (2026-11-28).** `sf_water::underwater` `snell(cos_i) -> Snell { r, cos_t }`, `WATER_IOR` 1.333; WESL twins
  `snell`, `medium_at_infinity` in `water_common.wesl`. The branch runs on a back face only while the eye is below the
  shaded point (`camera.y < world.y`): a back face seen from above (grazing wave) keeps the front shading. The light comes
  from `WaterBelow` (main world: `surface_light` = `ambient + sun × (1 + sky_fill)`, the post's `sun + ambient`, first water
  camera's ambient) in the new `WaterParams::below` slot (rgb, on); the probe along `t` is Bevy's `compute_radiances(..).radiance`
  (`environment_along`). Foam is lit by `apply_pbr_lighting` only where foam > 0. Part `waterbelow`, live in the panel.

## W-LENS: lens droplets after surfacing

- **As built W-LENS1 (2026-11-28).** `sf_water::lens` `LensWetness { wet, under_s, under }::update(cue, dt, &LensSettings)`
  (the cue is processed first; the dive frame counts toward `under_s`, the surfacing frame does not dry; switch off keeps
  `wet = 0`) + `LensSettings { enabled, duration_s, full_after_s, min_wet }` and the seven look tunables (`lens::TUNABLES`,
  not yet registered: W-LENS2 binds them with the pass; `water.lens` stays a feature switch for `sf_water_bevy`).
  Tests `lens_tests.rs`, exact at dt = 1/64.
- **As built W-LENS2 (2026-11-28).** `sf_water_bevy/src/lens.rs`: `WaterLens` (required by `WaterCamera`) stepped in
  `PostUpdate` after `WaterSystems::Medium` from the camera's `Underwater` cue on the host's water clock (`WaterFrame::time`
  delta); `WaterLensSettings` (switch + the seven tunables, bound by `mw_environment_bevy` `bind_lens`); `LensUniform::of`
  extracted only while wet and on. Pass `water_lens.wesl` (beads, running drops with trail beads left on the lens, hash >
  1 - wet, hemisphere normal, refraction + 4-tap blur, time from Bevy's globals), ordered after `Core3dSystems::EarlyPostProcess`
  and before `PostProcess` (bloom: no `bevy_post_process` dependency needed), `post_process_write`; mask on a view with the
  post's line (`UnderwaterBindings::line_mask`: its medium buffer + waterline grid; `signed_height` twin); none on a camera
  sub-viewport. Switch `water.lens` (`LENS`, `Cost::Gpu("water_lens")`, Player), part `lensdrops`.
