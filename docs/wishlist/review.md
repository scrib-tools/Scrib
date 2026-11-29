# Adversarial review of areas 01-16 (2026-11-27)

Scope: the 279 table rows marked `built` or `partial` with evidence `V` (or `V/D`) in the 16 area files.

## Count

**8 corrections: 2 statuses, 3 gap or title claims, 3 citations.** Both status changes go from `built` to `partial`.

## Corrections

| # | File | Row | Was | Now, and why |
|---|---|---|---|---|
| 1 | 09 | Snuff and relight lamps; darkness matters | `built` | `partial`. Snuffing hides the render light and saves the state, but NPC sight takes `on` from the `LIGH` record (`mw_walkers_bevy/src/light_inputs.rs:171,335`). The framework publishes `GameplayLights` for the host to copy; only a test reads it in the game. |
| 2 | 07 | Morrowind AI packages and script AI calls | `built` | `partial`. Only go-to and stay-near directives drive a walker; follow, escort, use and fight do not (`mw_walkers_bevy/src/directive_drive.rs:35`). |
| 3 | 07 | Hearing through doors | "only the player's steps and landings make noise; no impacts" | Wrong: `mw_interaction_bevy/src/noise.rs` (added at its `lib.rs:196`) sends doors, breaks, impacts and thrown landings to NPC hearing. Still missing: combat and NPC noise. |
| 4 | 08 | Rebinding, gamepad, hold/toggle | "rebind screen is a dev key" | Wrong: Options "Key bindings" opens it (`mw_exterior_bevy/src/pause_menu.rs:338`); F10 is a shortcut. |
| 5 | 03 | Fast travel and door loads behind a fade | title claimed fast travel | Retitled to door loads and teleports. No player fast travel exists; travel has a price formula only (`mw_rpg/src/services.rs:432`) and the service list sells training only. |
| 6 | 01 | Many shadowed local lights | path under `sf_sky_bevy` | `point_shadow_atlas.rs` is in vendored `bevy_pbr`. |
| 7 | 01 | Occlusion culling | `exterior.rs:1061` | `:1068`. |
| 8 | 02 | Snow and ash cover | `sf_surface` `shelter.rs` | `sf_surface_bevy/src/shelter.rs`. |

## What was checked, and how deep

- **Paths:** cited files looked up by name with `git ls-files`. Crate-wide and wildcard references were not expanded.
  Line numbers were only spot-checked.
- **Wiring:** game-side `add_plugins` or `add` calls searched for the main framework plugins behind `built` rows
  (sky, weather, water, terrain, far field, groundcover, retained scene, GI, animation, character, camera, action,
  combat, lock-on, AI, nav, physics, interaction, effects, saves, video, scripts, audio).
- **Gap claims re-confirmed by search:** no app adds `PhysicsAudioPlugin`; GI only for an interior start; outfit
  cache `lod: 0`; no game reader of `Bashed`; no writer of `AiWeatherMask`, `RuleCause`, `CameraShake`; `SayVoice`
  sent by tests only; creature cues, UI sounds, ambience layers, debris sets and the rich-text reader unused;
  actor poses persisted by a test only; no drive arbitration or slot claim in the game; sounds from scripts not
  routed; parallel physics not enabled; no `thread_rng`; skill use only from haggling and persuasion.
- **Not re-checked:** the behaviour behind most other rows (their files exist and nothing searched contradicted
  them), `D` evidence halves, measured numbers, owner verdicts, and `specced` or `missing` rows. Treat an untouched
  `V` as "seen in code once", not as tested in the running game: no build or game run happened in this loop.

## Pattern to watch

Correction 1 and several confirmed gaps share one shape: the framework side is built and tested, and the game never
feeds it or reads it. A `built` status should need a game-side caller, not a framework test.

## Found along the way (not fixed here: docs only)

- The snuffed-lamp sight gap is a code bug candidate for the ROADMAP (copy `GameplayLights` into `AiLightInputs`).
