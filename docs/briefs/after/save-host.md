# Save host: state (branch `claude/after-save-host`, after version 1)

Lane: people. Row `save-host` of `NEXT.md` (`docs/briefs/lanes/` on `claude/orders`); points 16 and 18 of "What the engine lacks" in `superfargoth/docs/specs/sample.md`.
The branch is `claude/after-hosts` d72684023 (holds `main` and the interface pass), because the sample's save, menu and pause code moved there. **Nothing is built yet: read and designed only.** CI never ran.

Paths: `I` = `superfargoth/crates/sf_interaction_bevy/src`, `M` = `bevyrrowind/crates/mw_interaction_bevy/src`, `S` = `superfargoth/crates/sf_sample/src`.

## Slice 1: lamps and doors in a save (point 18)
The spec's words "no section holds them" are true of the engine only: the game already keeps them, as blobs of the placement overlay (`sf/overlay`), in its own crate. So: move that, no new save section.

- **Moves** from `M/object_states.rs` (all of it, with its tests), `M/door.rs` `save_rest` and `rest_in`, and the overlay half of `M/light.rs` `follow_changes`
  into a new `I/keep.rs`, behind the feature `physics` (it brings `sf_world_bevy`: `WorldOverlay`, `OverlayReset`; every user of the crate has it on through the root `Cargo.toml`).
  Owner names and bytes stay (`object_states`, `door`, `light`), so old saves open as before.
- **Doors:** kept are those in `DoorBodies`; the game's swing doors are all listed there. The game's `DoorHook` gives its own doors their rest while it builds them: it needs a small resource
  of the engine naming placements the host restores itself (in place of `swing.get(..).is_none()`), filled where `SwingDoors` is.
- **Lamps:** every `LightChanged` writes the byte, and the first insert sends a `LightRest`. The game's own `LightRest` on activation says the same and may stay (its anchor needs `saved_lit` at spawn).
  New for the game: a level file's own lamp is kept too; today only `ResidentLights` are.
- **Objects that stay through a load** (the sample's one level): `rest_residents(world)` empties the set of restored ones and marks a full rest; the next `FixedUpdate` puts every resident as the new overlay has it,
  else as at the start (no states, door shut, `LightState::initial`). It replaces `S/usable.rs` `rest` (called by `S/menu.rs` `new_game`) and is called on a load from `S/save.rs` `reset`. Until that tick `persist_object_states` writes nobody.
- The sample's overlay snapshot (`S/save.rs`, `sections::overlay`) calls `persist_object_states` on its copy, as `mw_saves_bevy` `snapshot_overlay` does.
- **Tests:** a save written by the sample BEFORE the change, as a golden file (write it first), opens with lamps and doors as at the start; lamp on and door open survive F5, F9 in the same run and in the next;
  a new game shuts them. The game's `tests_door`, `tests_light`, `touch_lab_tests`, `mw_saves_bevy` stay as they are.
- Later, same kind: waiting uses (`M/links.rs` `restore`, `save`) and broken things (`M/breakable.rs` `save_rest`).

## Slice 2: the host itself (point 16)
Both games have the same three things: keys (`mw_saves_bevy/src/lib.rs` `keys`; `S/save.rs` `keys`, equal but for the game's refusal during a fade), the line that says what came of it (`notices`; `tell`), closing windows on a load
(`close_menus`; `reset`), and the folder of the user's data (`mw_boot_bevy::mods::user_data`; `S/main.rs` `user_folder`). `sf_save_bevy` has no interface dependency. **Not decided:** the crate (`sf_player_bevy` and `sf_ui_screens`, which
has `talk_host.rs`, are the candidates; look at their dependencies on `sf_save_bevy` first). The game's words about older saves (`menu::fell_back`, `load_failed`) use its calendar: a hook, not a move.

**Next:** slice 1, starting with the golden save.
**Machine:** `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`; `CARGO_INCREMENTAL=0`, debug info off.
