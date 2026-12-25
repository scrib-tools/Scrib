# Feature switches and the Features panel

## What it does
Every costly feature has one on/off switch: a tunable plus metadata (label, category, skips or only hides, cost tags,
requirements). Console, command line, BRP, the dev Features panel (Ctrl+F3) and the Advanced options page all set the
same tunable. Flipping a switch with a panel open measures the frame change; the A/B button measures its cost.

## How it works
- **Core** `superfargoth/crates/sf_tunables/src/feature.rs`: `FeatureSwitch` (`new` for a `Def<bool>`, `choice` with an
  off value, `named`), `Effect::{Skips, Hides}`, `Cost::{Gpu, Cpu}`, `Category`, `startup_only`. `FeatureSwitches::state`
  gives `on`, the effective `SetBy` layer and availability (`Available`, `NotBuilt { reason }`, `Blocked { by }`).
- **Bevy** `superfargoth/crates/sf_tunables_bevy/src/feature.rs`: resource `FeatureSwitches`, `app.add_feature_switch`
  (after its tunable), `mark_feature_not_built`, run condition `feature_on(name)`, message `FeatureToggled { name, running }`
  sent in `TunableSystems::Apply` (also for switches whose requirement flipped).
- **Skipping is the owner's job**: run conditions, despawning, or a resource that makes the pass return. Live skips today:
  groundcover (`sf_groundcover_bevy/src/tunables.rs`, `groundcover.enabled`), froxels (`sf_atmos_bevy`,
  `sky.froxels.enabled`), terrain far map (`sf_terrain_bevy/src/far_map.rs`, `shadow.terrain_far.enabled`), the models' particles (`mw_assets/src/particles.rs`, `mw.particles.enabled`),
  all point and spot lights (`sf_sky_bevy/src/local_lights.rs`, `light.local.enabled`), the lamps' shadows (`sf_sky_bevy/src/lamp_shadow_switch.rs`, `shadow.lamp.enabled`).
- **Registered**: 14 next to their tunables (sky, shadows, SSAO, upscaling, bloom, water, surface); 22 live A/B
  switches as interim game tunables synced both ways with `Switch` (`mw_devtools_bevy/src/live_switches.rs`); every
  startup `Part` (`mw_devtools_bevy/src/part_switches.rs`): mapped to its switch (`--off` writes it at `CommandLine`, or
  marks it not built when the run lacks the feature), else a `part.<name>` Dev row that answers "startup only: relaunch
  with --off x". A test fails if a new `Part` has neither.
- **Console** `superfargoth/crates/sf_console_bevy/src/features.rs`: `toggle <name>`, `features [filter]` (by category:
  state, layer, skips/hides, lifetime, availability), `set_feature` (refuses not-built and startup-only). Game
  `on/off/flip <name>` fall back to switches and part names (`mw_devtools_bevy/src/console.rs`).
- **Panel** `sf_devpanel_bevy/src/features_panel.rs` (+ `_model`, `_ui`): Ctrl+F3 (`keys.rs`, or the game's own key) or `flip featurespanel`, every
  interactive run incl. release. An overlay: opens with `PlayerMode::paused` (controls stop, cursor free, clock runs).
  Tabs per category; row = toggle, label, name, layer, badges (`restart`, `hides`, `not built`, `blocked by`, `re-bake`),
  frame change, A/B. Writes the `Console` layer only (never saved); "Reset all" peels it.
- **Probe** `sf_devpanel_bevy/src/switch_probe.rs` (+ `_model`): on `FeatureToggled`, mean frame/main/render/GPU over
  `diag.switch.window_s` before vs after `diag.switch.settle_s`; flags `noise` (< `diag.switch.noise_ms`), `moved`
  (camera past `still_m`/`still_deg`), `superseded`. Samples from the F3 panel's `PerfFrameFeed`; gauges run only while
  the panel is open or a flip waits. `QuickAb`: `diag.switch.ab_rounds` off/on pairs, median cost, restores the switch.
- **Player view**: Graphics > Advanced (`mw_exterior_bevy/src/advanced_page.rs`), rows generated from player-scope
  switches, `User` layer, `Machine` scope ([UI and menus](ui-and-menus.md)).

## Bevy features used
Run conditions, messages, `bevy_ui` + `bevy_ui_widgets::Button`, `ScrollArea`; see [schedules](../bevy/schedules-transforms-ecs.md).

## Switches and counters
`features` lists all of them; tunables `diag.switch.*`. No new gauges.

## Console `ab` and `sweep` (FB-1)
Any live tunable, in the running game (`sf_devpanel_bevy/src/console_ab.rs`, pure part `console_ab_model.rs`, schedule
and stats `sf_diag::flip_ab` / `sf_diag::sweep`). Camera still, window focused:
- `ab <tunable> <A>,<B> [pairs]`: A B A B, one cycle discarded, `pairs` kept (default `diag.switch.ab_rounds`); prints B - A for
  frame, main, render, GPU and the top 3 passes by GPU delta. `sweep <tunable> <v1>,<v2>,...`: each value once, against the first.
  `ab stop` / `sweep stop` cancel. A value with commas is written `a|b`. Example: `ab terrain.blend.enabled false,true 3`.
- It queues, and starts when the console is closed (an open console draws its overlay). Phase `diag.ab.phase_s` (3 s), wait
  `diag.ab.wait_s` (30 s), settle, noise line and still limits are the `diag.switch.*` tunables. The F3 gauges are kept running.
- Ends with no number ("moved", "unfocused", "stopped") when the camera moves past `still_m`/`still_deg`, the window loses focus,
  the console opens again or `stop`; the console layer's value always goes back. `diag.ab.moving = on` (off by default) measures
  while the camera moves (a fight, a walk); the result and the ledger line then say how far it went. One line is added at the top of the entries of
  `docs/ledger/perf.md` (found from the working folder or the exe's; an installed copy without it prints the line instead).
  The line says what it ran at: window size (and the render size when it differs), upscaler (MSAA / TAA / DLSS mode), build
  (dev / release), mains or battery (`?` when unknown); on battery the verdict adds "on battery: not comparable"
  (`console_ab_model.rs` `Meta::place`, filled by `collect_meta`; the power reader is `machine.rs`, shared with the suite).
- Refused: unknown tunable or value, `restart`/`bake` or start-up switches, another run or the Features panel's quick A/B, a
  benchmark run (use `--ab` / `perf suite`).

## Known limits
Hides-only switches still pay their cost (surface weather, night sky, ambient, terrain RO-16 set, puddles). No cost
column per GPU pass yet (cost tags declared, not matched to timers). Fog, froxels, sun visibility, groundcover, far
shadows and particles are in no `sg.*` preset group. `set part.x` writes the value past the refusal; `--off sky` leaves
cloud, fog and night switches "available". A flip with both panels closed records no delta. Console `ab` GPU columns need the
environment variable `BEVYRROWIND_PANEL_GPU_TIMERS=1` at launch (`--set diag.panel.gpu_timers=true` is applied too late).

## Specs
`superfargoth/docs/specs/feature-switches.md`; menus `superfargoth/docs/specs/menus.md` §7.
