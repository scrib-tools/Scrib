# Water switches, tunables and visibility gate

## What it does

The water lane's tunables in the console and the opt-in visibility gate. Overview: [Terrain and water](terrain-and-water.md); surface: [Water surface](water-surface.md).

## Switches and counters

**Every water and swim tunable is in the console (TUN-W):** `mw_environment_bevy::water::LANE_TUNABLES` lists the lane's
lists; each is in the app catalog (`bevyrrowind tunables --md`) and registered by the water setup (tests
`every_lane_tunable_is_registered_by_the_water_setup`, `the_catalog_lists_every_water_and_swim_tunable`). Live: breaker foam
`water.surf_foam.*` (into `WaterSurfFoam`), swim stroke `move.swim.vertical_ratio` / `pitch_below_m` (into every
`ActionCharacter`, `swim.rs` `swim_stroke`). Read at start (Restart): surf shape `water.surf.*`, `water.shore.foam_full_breaking`
(baked into the shore field, `water.rs` `shore_tunables`), lake/river mesh `water.lake.*` / `water.river.*`
(`worldgen_water::settings`).

**Shore port values (HOUSE-1), all in `sf_shore::TUNABLES` (registered by the shore plugin): the surf voice `shore.audio.*` (`output_gain`, `wind_scale`, `contrast`, `contrast_seconds`, `settle_seconds`, `grain_reach`, `foam_margin`, `ear_height`, `reference_distance`, `soften_hz`, `deep_gain`, `deep_width`, `soft_limit`; `sf_shore_bevy::audio::surf_tuning` into `SurfAudio::tuning`, then `SurfSynth::set_tuning` between blocks, numbers only), water on stones `shore.stone.*` and the front face `shore.front.reach` (fields of the `WaterParams` uniform, 96 B; `reach` is ranged to 1.1 m, what the 5-block spread covers), spray `shore.spray.amount` (`SprayGpu::surf_gain`, live), `shore.spray.min_px` (`SprayView.minPx`, live) and `shore.spray.phase_rays` (Restart: the phase table is baked once), sand ripple bake `terrain.sand_look.ripple_steps` / `wind_steps` (Bake: read when the sand maps are made; bound in `quality_presets.rs`). Defaults are the old constants. Foam, wakes and the sand look are off in the game and on in their test scenes (`bevyrrowind/base/records/tunables.ron`).

**Around a shore square (BG-325, live):** `water.sea_even_join`, `water.sea_outer_surf` (framework defaults on and 1; the game's rows are false and 0), bound in `bind_whitecaps`; on the panel of `level-swash`.
**Light through the crests (BG-325, live):** `water.crest_light` (framework default on; the game's row is false), `.strength` 1.7, `.falloff` 5, bound in `bind_whitecaps`; on the panel of `level-open-sea` and `level-open-sea-evening`.
**Long swell (BG-325, live):** `water.sea_long_swell` (framework default on; the game's row is false), bound in `bind_whitecaps`; toggle and fetch slider on the panel of `level-open-sea`.
**Waves far out (BG-325, live):** `water.sea_far_waves` (framework default on; the game's `base/records/tunables.ron` row is false), bound in `bind_whitecaps`; toggle on the panel of `level-open-sea`.
**Whitecaps (BG-325, live):** `water.whitecaps` (framework default on; the game's `base/records/tunables.ron` row is false), `water.whitecaps.threshold`, `.gain`, `.decay_s`, `water.choppiness`; registered by `sf_water_bevy::whitecaps`, bound in `mw_environment_bevy` `bind_whitecaps` (tests `whitecap*`, `foam_tunables`). Panel: scene `level-open-sea` (toggle, threshold, choppiness, `water.sea_wind_mps`).

**Water visibility gate (CW-10a, opt-in, built 2026-11-17; on Balmora's walk 2026-12-23 it saved nothing, ledger perf.md):** without it the FFT, mips, snapshot, SSPR and
velocity run in every exterior frame (the velocity redraw tests the view's depth in hardware, read-only, since 2026-12-07: `water.velocity.depth_test`, on; its shader test still decides) (the clipmap is one `NoFrustumCulling` mesh to the 32 km skirt). `set water.gate.visible on`
(live both ways; `water.gate.margin_m` 16, `water.gate.idle_fft_s` 0.125; `sf_water_bevy/src/gate.rs`, bound in
`sf_water_host_bevy/src/tunables.rs` `bind_gate`). Frustum term (CPU): per `WaterCamera`, boxes where water can be drawn (the shore
field's wet leaves, `sf_water::WetTiles`, plus the open sea around the field and the shown bodies, grown by the margin) culled by
the frustum planes and a view-pyramid SAT; none left: that camera's snapshot, SSPR, velocity are not queued and the FFT runs every
`idle_fft_s` with all cascades (foam stays current), re-entry runs every cascade and copies `prev_displacement` after the FFT (no
stale motion). Occlusion term (GPU, same frame, no readback): the boxes are drawn depth-only after the opaque pass in an occlusion
query (`water_gate.wesl`, `render.rs` `gate_probe`), resolved into the indirect arguments of the snapshot, SSPR and velocity
(zero when no sample passed). The camera inside a box (shore, swimming) skips the probe. Counters: `sf_water_bevy::gate_stats()`
(frustum closes, probes), GPU timer `water_gate`. On an island the frustum term rarely closes looking level (the sea is in every
direction): the occlusion term is the one that saves in streets and valleys; the FFT (~0.16 ms) is only frustum-gated.

