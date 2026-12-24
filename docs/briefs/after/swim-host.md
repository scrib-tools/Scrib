# After version 1: swimming and breath in the engine (row `swim-host`, lane screens; branch `claude/after-swim-host`)

State 2026-12-24: **slices 1 (swimming) and 2 (breath) are built; slice 3, the pool in the sample, is designed below, not begun** (the run's
context was full). Nothing new to see in the game: a move. CI never ran on this branch and nobody has played it.

## What works
`sf_swim_bevy`: `SwimPlugin<W>`, `BreathPlugin<W>`, `SwimWater`, `SwimEffects`, `SheetElsewhere`, `Drowns` (who needs air), `Drowning { body, damage }`
(the harm; `harm` puts it on an `sf_stats` sheet). The game's side: `mw_environment_bevy/src/{swim,breath}.rs`. `Breath` left `mw_game_core`.
Changed in the game: a marked body without a sheet or a health role holds a `Breath` too.

Tested (Linux, no game data): `sf_swim_bevy` 12 passed; `mw_environment_bevy --lib` (swim, wading, water_walk, breath, tunables) 47 passed, 2 ignored;
`mw_player_bevy --lib hud` 14 passed; clippy `-D warnings` clean on both, `mw_game_core`, `mw_exterior_bevy`, `mw_devtools_bevy`; censuses, wiki refs, hakari ok.

## Slice 3, designed against the code
- **Level:** `base/assets/levels/pool.ron`; `water: Some((level: -0.2))` fits. `Ground` slabs are 1 m thick, so dig with `Box`es (top at y 0) round a
  floor ~4 m down, `Stairs` or a `Ramp` (they climb toward -z) to get out. Give the body a `WaterShape::Polygon` of `Level::bounds()`, not `Bounds`:
  who falls off the level must fall, not swim for ever.
- **`src/pool.rs`**, called once from `lib.rs`: without `level.water` only `register_tunables` of `swim.*` and `swim.breath.*` (else an `sf.tunable`
  record for one is refused on dry levels); with it a `Water(WaterWorld)` that is `SwimWater`, both plugins, and
  `configure_sets(FixedUpdate, ControllerSystems::Drive.after(ActionSystems::Move))` (nothing in the sample orders them).
- **Who drowns:** a new record kind in a new file, so that `fight.rs` stays: `sample.swimmer`, its id the creature's or `sample/player`, fields
  `drowns`, `sinks`. An observer on `Player` and `fight::Placed` marks the body. An id nobody has is an error at load.
- **One who stands under water:** every `ActionBody` swims and rises, so a creature would float up. Missing engine word: a component `Sinks`
  in `sf_swim_bevy` (never swims: `next_mode` stays `Ground`, `drag = 1 - wade_factor`, still in `InWater`), with an engine test.
- **Harm:** health is `Combatant.fighter.vitals.health`, there is no harm call without a hit; do as `fight.rs` `fall`: lower `cur`, at 0 write
  `CombatantDied { who, killer: None }` once, `run_if(on_message::<Drowning>)`, before `fall`. On any `CombatantDied` in a wet level take off `Drowns`
  and `Breath` and put on `Sinks`: `fall` holds a dead body only once it is grounded, a swimmer never is.
- **HUD:** `fight.rs` `show_health` rewrites `HudView::bars` whole; let its query read `Option<&Breath>` and add a bar `breath` while `is_short()`
  (whole percent, as `mw_player_bevy/src/hud.rs` `breath_value`), or two systems fight over it. `hud-breath` in `sample.ftl`, `.sf-hud-bar.breath` in `theme.css`.
- **Keys:** Jump is Space; dive is missing: add `dive` to `controls.rs` `BUTTONS` and `bind` as `ActionClass::Sneak`, `key:ControlLeft` is free. On
  land it then sneaks.
- **Surface:** one translucent plane over the same rectangle, two-sided, one line in `view.rs`.
- **Saves:** `VERSION` stays; a breath is full after loading.
- Tests in `tests/it/pool.rs`; count a dry level's systems as `sf_swim_bevy/src/counts.rs` does.

## Decided by the agents, owner to confirm
Harm is a message, so a game needs no `sf_stats`; who drowns is a mark the game sets; `BreathPlugin` works without `SwimPlugin`.

## Lines for the coordinator
- CHANGELOG: `2026-12-24: swimming, breath and drowning are the engine's (sf_swim_bevy); the game only hands in its water, effects, sheets, who drowns and its settings.`
- ROADMAP `swim-host`: `[~]` slices 1 and 2 built, the sample's pool left.
- `git merge-tree` against `origin/main`, `after-crafting`, `after-hosts`, `after-level-host` (2026-12-24, after a fetch): clean.
