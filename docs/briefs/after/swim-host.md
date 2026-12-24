# After version 1: swimming and breath in the engine (row `swim-host`, lane screens; branch `claude/after-swim-host`)

State 2026-12-24: **slice 1 (swimming) is built**, slice 2 (breath) not begun: see the end. Before that: The run that claimed it had no room left; it only read. The lane's crafting is done (`claude/after-crafting`, `docs/briefs/after/crafting.md` there).
From `main` 01880ee3e. No other branch has open work in `swim.rs` or `breath.rs`; `after-sea` and `after-weather` touch `water.rs` and `weather.rs` beside them.

## What is there (by reading)
- Rules are in the engine already, Bevy-free: `sf_water::{swim, breath}`, `swim_medium`, `WaterQuery`; stroke and dive in `sf_action`, vertical motion in `sf_controller`. Only the systems that run them sit in the game:
  `bevyrrowind/crates/mw_environment_bevy/src/swim.rs` (435 lines) and `breath.rs` (250), with four test files (885).
- What ties them to the game, all of it:
  1. `crate::water::Water`, the game's water. The engine needs a resource or a trait of its own for "ask this world for its water" (`sf_buoyancy_bevy` has the same need: look first how it asks).
  2. `mw_effects`: the effect keys `SwiftSwim`, `WaterWalking` (`SwimSpeedSettings`, `WaterWalkEffect`), `WaterBreathing` (`BreathSettings`): become keys the game hands in, none by default.
  3. `mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter}`: whose sheet belongs to which body.
  4. `mw_actors::NPC_KIND`: who drowns. A question the game answers.
  5. `mw_game_core::breath::Breath`, read by `mw_player_bevy/src/hud.rs:42`: moves along, the game re-exports it.
  6. `mw_world::ids`: the default worldspace in `swim::worldspace`, also used by `water_fx.rs:190` and `reactive_bodies.rs:109`.
  7. `BreathGmsts` and `swim_height_scale`: values on the `Mod` tunable layer; stay in the game.
- Called from `water.rs:876`, `:877`; tunable lists named in `water.rs:78-89` and `mw_devtools_bevy/src/perf/tunables.rs:95-102`; `WaterWalkEffect` in `mw_exterior_bevy/src/level/water_lab.rs:10`.

## Proposed slices
1. `swim.rs` into a new crate `sf_swim_bevy` with the seams 1, 2, 3, 6; the game keeps an adapter; its tests stay as they are.
2. `breath.rs` the same way (4, 5, 7). Drowning is a `StatCommand`, but `sf_sample` keeps health in `Combatant` and has no stats: how harm is dealt is a seam too.
3. The sample: a pool where a made-up person dives and drowns, with the breath on the HUD. `sf_sample` depends on no water crate today, and other branches change it (`after-sample`, `after-hosts`, `after-level-host`, `after-crafting`, `lane-items`): keep its changes in a file of its own.
Adding a crate: CONTRIBUTING "Adding a crate". Read `superfargoth/docs/specs/swimming.md` (Model, Breath and drowning, Tunables) and `docs/wiki/engine/swimming-and-floating.md` first; neither was read for this note.

## Handoff after slice 1 (2026-12-24)
Built: `sf_swim_bevy` (`SwimPlugin<W: SwimWater>`, `SwimEffects`, `SheetElsewhere`, `SwimSystems::Swim`, `swim::InWater`); the game's side is `mw_environment_bevy/src/swim.rs`.
Slice 2, designed against the code, not built:
- `breath.rs` moves beside `swim.rs` as `BreathPlugin<W>` (its own plugin: the breath tests run it without the swim rule), in a set `SwimSystems::Breathe`, ordered as `add` has it now. `SwimEffects` gets `breathes_water`; the sheet is found by `Bodies::sheet`. `swim::capsule` can be `pub(crate)` again.
- Who drowns: a marker on the body or a child. Game: `On<Insert<Character>>` (sets it for `NPC_KIND`, takes it off any other), `On<Remove<Character>>`, and on `PlayerBody` in an observer like `link_body`. Nothing changes a `Character`'s kind in place.
- Harm: a message (body, damage); a system `.run_if(on_message::<..>)`, `.after_ignore_deferred(breathe)`, before `StatSystems::Apply`, writes today's `StatCommand`. The plugin calls `add_message::<StatCommand>()` itself, so that a game without `SfStatsPlugin` runs.
- What changes by that in the game: a marked body without a sheet, or a stat table without a health role, holds a `Breath` too (today neither does).
- `Breath` moves to the engine crate; `mw_player_bevy` depends on that directly (`mw_game_core` would get the action, controller and effects crates by a re-export); delete `mw_game_core/src/breath.rs`.
- `breath_crowd_tests` moves with it (needs `counts::runs`, and `sf_swim_bevy`'s `testing.rs` lake); the other breath tests stay.
