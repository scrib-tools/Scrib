# Where the game's host of a use hooks in (IN49b), read in the code 2026-12-22

By a read-only pass; "inferred" = no test seen. `IB` = mw_interaction_bevy, `RPG` = mw_rpg_bevy, `PL` = mw_player_bevy,
`SIB` = sf_interaction_bevy (all `src/`).

- **Which crate:** state saving in `IB`; text, sound, particles, items, stats in `RPG` (it already depends on all of
  them); the gesture in `PL` (it owns `PlayerFeed`).
- **Text:** `Toasts::push` (`sf_ui_bevy/src/notify.rs`), `UiLocalizer.0.format(key, None)`, copy the `say` closure in
  `mw_exterior_bevy/src/leave.rs:69`. Strings: `bevyrrowind/base/l10n/en/bevyrrowind.ftl`. A refused use shows the player
  nothing today: `UseRefused` is only logged (`IB/report.rs`); its reasons so far are `locked`, `trap_sprung`.
- **Sound:** `PlaySound { cue, at }`; `SoundAt::Point` is render space: copy `swing_door_sounds` (`mw_audio_bevy/src/lib.rs:408`).
  An unknown cue is skipped silently. A level object is not in `ScriptPlacements`: take its place from the index.
- **Gesture:** `UPPER` slot through `PlayerFeed.animator`, as `play_stance` (`PL/combat.rs:1025`); not while a stance change
  or another upper/full move plays. Clips: `life.*`, `use.*` in `base/animation/sources.ron`; none presses, pulls, knocks.
  The hand reach would be a fourth source in `PL/grip.rs`.
- **Particles:** `FxRequest::Play` (world coordinates). `fx.enabled` is off in the game: a use must not rely on it alone.
- **Items, stats:** `RpgCommand::AddItem` / `RemoveItem` (`RPG/inventory.rs:364`); `StatCommand` with `PoolAdjust` (`RPG/fall.rs:57`).
- **States saved:** `ObjectStatesChanged` / `ObjectStatesRest` have no reader in the game. Copy `IB/light.rs:376-404` with an
  owner name of its own, after `ObjectStateSystems`; stamp `ResetClass::State`. Restore on `IndexChange::Insert`, only on
  first residence: a data reload and the switches send `Insert` again and an old blob would overwrite live states.
- **Focus:** statics, activators, containers, items and a level's `placed:` records can be focused. A level's `objects:` with
  `interact:` cannot (BG-240), so `touch-lab` uses `placed:`. A def bound to an item loses Take and Carry unless it lists
  them (`IB/input.rs:355`, inferred).
- **Not in the game:** the player moving furniture (IN6: nothing writes `LoosenFurniture` for the player), damage by thrown
  props (IN36: people react, no damage, no culprit), ladders (IN43). Impact damage works for breakables (IN4).
- **Real ids:** no well, basin, bell, drum, lute, lever, ladder, forge or anvil id is anywhere in the repo, and working
  vanilla levers are scripted. The owner's laptop must list them from the install before Morrowind data is written.
