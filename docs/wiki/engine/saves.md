# Saves

## What it does
One self-contained file per save, made of owner-keyed, versioned sections. The framework writes atomically off the
main thread; each owner supplies snapshot, apply and migration. The game has quicksave/quickload, a save/load
screen and Continue.

## How it works
- **File** (Bevy-free `superfargoth/crates/sf_save`): 64-byte preamble, table of contents, sections postcard-encoded,
  LZ4 when it helps, blake3-hashed (`container.rs:300` `SaveWriter`, `:410` `SaveFile`). `sf/meta` first and raw so a
  list reads a few KiB (`read_meta` `:512`). `Registry` (`registry.rs:149`): current/oldest versions, stepwise
  `v -> v+1` migrations; newer versions refused by name.
- **Write**: `write_atomic` (`fs.rs:196`): temp, fsync, read-back verify, optional `.bak`, rename. Slots: `SlotDir`
  (`slots.rs:88`), `<n>-<reason>.sfsave`, automatic saves rotate. CLI `sf_save info|verify|dump`.
- **Plugin** (`sf_save_bevy/src/lib.rs`): `SaveRequest` (`:301`) -> `SaveGate` (`:161`; transient blockers wait, a
  refused autosave retries every `AUTOSAVE_RETRY` 1 s `:786`) -> snapshot at frame end after `FixedUpdate` -> encode and
  write on the IO pool -> `SaveDone`. `LoadRequest` (`:330`): read/verify/migrate off-thread, then replace every
  provider in apply order (never merge) -> `LoadDone`. A `LoadTransition` defers apply to the fade's black cut
  (`apply_pending_load` `:1017`).
- **Sections** are added with `add_save_section`; sections no provider knows stay in `DormantSections` (`:212`) and are
  written back byte for byte. `Autosave`: 10 min of play time by default, plus the game's `AutosaveTrigger`
  (`Travel`, `Rest`) behind tunables `save.autosave.on_travel` / `on_rest` (default on, Skyrim's `bSaveOnTravel/Rest`).
  `SaveGate::refuse(reason)` refuses every save at once while held (the player is dead); an autosave stays pending.
- **Save on quit** (`sf_save_bevy/src/leave.rs`): `LeaveRequest(FrontEnd|Desktop)` -> an `Exit` save -> `LeaveEvent::Go` (Desktop: the plugin writes
  `AppExit` next frame). Refused: leaves unsaved, logged. Failed: stays once, the next request leaves. Bounded by `save.exit_wait_s` (10 s real
  time); switch `save.on_exit`. Loads are refused meanwhile. Game: `mw_exterior_bevy/src/leave.rs` (pause menu, window close; release start
  only, `view`/`scene` leave unsaved).
- **Game sections** (`mw_saves_bevy/src/lib.rs:1-60`): `sf/overlay` (taken/removed placements by `PlacementId`; v2:
  each may carry a reset stamp, class + born game ms, that a cell load's `reconcile` expires, `sf_world/src/overlay.rs`),
  `sf/rpg`, `sf/clock`, `sf/weather` (seed, overrides, surface), `sf/character/<key>` (position, `ActionState`,
  `Locomotion`, inventory, effects), `sf/effects`, `sf/services`, `mw/rpg` (dialogue state, containers, script
  locals/globals). Stable ids only, never entity bits.
- **Files**: `<user data>/saves/single/<world id>/<n>-quick.sfsave`; two quicksaves rotate. F5/F9, rebindable
  (`mw_controls_bevy::Control::QuickSave`).
- **Quickload** runs in the live game behind a blackout: sections replaced at the cut, `StartTravel { reload: true }`
  moves the player and respawns resident cells from the overlay. Its arrival gives the player a fresh body
  (`mw_player_bevy/src/lib.rs` `respawn_on_load`; every hold of the old one, death, knockdown, physics layer, goes with
  it), then `arrive` puts the saved action and mover state on it and hands back a restored physics-held move (a
  knockdown saved mid-fall gets up; BG-342). A fresh run takes the newest quicksave of any world.
- **Screens**: `mw_saves_bevy/src/menu.rs` (`OpenSaveLoad`, `LoadChosen`, `DeferLoads`) serves the pause and main
  menus; Continue = `newest_save`. Toasts via `sf_ui_bevy::Toasts`. A save is titled by the player's cell (`display`, from
  `mw_rpg_bevy::place::PlayerCell`): interior or named exterior cell, else region, else `sDefaultCellname`.
- **New game baseline**: `sf_save_bevy/src/baseline.rs` (`apply_baseline`), captured on first Frontend entry.

## Bevy features used
`AsyncComputeTaskPool`/IO task pool, `Time<Fixed>` tick boundary, resources and events. No Bevy scene format.

## Switches and counters
Counters (with `SfDiagPlugin`): `save/snapshot_ms`, `save/encode_ms`, `save/write_ms`, `save/bytes/<owner>`,
`load/total_ms`. No `--off` part.

## Player death (D1, 2026-12-18)
A dead player refuses every save (`SaveGate`, `sf_death_bevy`); `mw_saves_bevy::death` hosts the death screen (Load most recent
save = `LoadRequest::latest(None)`); a door's arrival writes `AutosaveTrigger::Travel` (`autosave_on_arrival`), a finished rest
`Rest` (`autosave_on_rest`). Spec `superfargoth/docs/specs/player-death.md`.

## Dead actors (2026-12-20)
A killed NPC or creature writes the `death` overlay blob of its placement (game ms, pinned;
`mw_walkers_bevy/src/deaths.rs` `remember_deaths`). Once the physics layer marks the corpse's pose `PoseAtRest` (Rapier ragdoll asleep, Delirium's corpse frozen once it lay still; never a blown-up or timed-out one, which may hang in the air), `remember_death_poses` keeps it as the `death_pose` blob (`sf_character_bevy::death::DeathPose`: skeleton id (`Skeleton::id`), joint locals + rig scale, ~21 B a joint, own version byte 2; layout 1, a non-positive scale or a non-unit rotation read as no pose); it is cleared when the body moves again. A pose taken on another skeleton (a mod that reordered joints) is not shown: the body crumples. Where it lies is its rig's rest place, written like any actor
pose: at its cell's unload, in the save snapshot (`snapshot_overlay` -> `poses.rs` `persist_actor_poses`, which also saves
living NPCs where they stand) and at a cell crossing (`crossing.rs`: dead bodies and Mover-less fighters re-home too). A
character spawned from it gets `DiedBefore` (`sf_character_bevy/src/death.rs` `mark_died_before`) and dies again where it
lies, no blow, once its ground is loaded (`lay_out_dead`, the walkers' `GroundReady` gate). With a kept pose (`RestPoseBefore`) it shows that pose from its first frame and dies lying still (BG-343): takeover kind `Rest` (Delirium: its frozen corpse, no fall), else the limp ragdoll spawned asleep (`sf_physics_bevy::RagdollAtRest`); without one (older save, a save mid-fall) it crumples as before. A searched
body's `searched` blob re-dresses it from its saved store (`mw_rpg_bevy/src/body_loot.rs` `searched_again`). Rides
`sf/overlay`: no new section. Spec save.md "Dead actors".

## No game, no save
Outside `AppPhase::InGame` the gate refuses every save (`mw_exterior_bevy/src/teardown.rs` `save_only_in_game`): the world is torn down, the last playthrough's session is not.

## Known limits
No load-side identity check or mod diff (save.md S3); `sf/records` unused; no save during dialogue; host `PlayerKey` is
a constant; guest character files (S4) not built; the autosave interval and the kept counts are no tunables yet.

## Specs
`superfargoth/docs/specs/save.md`, `net.md` ("Saves").
