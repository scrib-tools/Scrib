# F: scripts can hide and show people and things (milestone 2, after F-script-reads)

**Goal:** `Disable` takes a reference out of the world, `Enable` brings it back, `GetDisabled` reads it; saved.

**Why (`.sessions/scout/disable.py`, Morrowind.esm):** 108 of 632 scripts and 97 dialogue results call them, most on people and creatures, then
activators and items. Today all three have no `Builtin` (`mw_script/src/interp.rs:46`): nothing happens, `GetDisabled` reads 0.

**Already there (read in code)**
- Scripts of a hidden reference keep running: membership comes from the records (`mw_rpg_bevy/src/dialogue/local_scripts.rs`, "Disabled references").
- Taking one live thing out: an actor `Streaming::despawn_from` (`mw_walkers_bevy/src/link_cross.rs:82-95` shows the call); an item, door, container or
  activator `ActivePlacements::deactivate` plus its `LiveRoot` (`mw_scripts_bevy/src/lib.rs:274-297`); a static `hide_covered`
  (`mw_rpg_bevy/src/breakable.rs`, `hide_static`). Putting one in: `Streaming::spawn_when_ready` (`breakable.rs`, `spawn_live`).
- The one place a cell load filters: `sf_world_bevy/src/stream.rs:1396-1403`, `PlacementOverlay::apply`.

**Slice 1, engine: the state** (`sf_world/src/overlay.rs`)
1. `disabled: BTreeSet<PlacementId>`, `set_disabled`, `is_disabled`; `apply` leaves them out, moved and spawned ones too. Not `remove()`: that
   means "taken".
2. Overlay format v3, v2 frozen beside v1; save section `OVERLAY_VERSION` 3 (`sf_save_bevy/src/sections/mod.rs:57`), golden file and migration.
3. The three "touched by the overlay" tests must know it: `stream.rs:2399`, `sf_scene_bevy/src/residency.rs:927`, `sf_physics_bevy/src/stream.rs:439`.

**Slice 2, game: the calls**
1. `GameOp::SetEnabled { target, on }` and the read, along the path of `ShowMap` (`interp.rs:70`, `api.rs:557`, `runner.rs:339`, `script_host.rs:364`,
   `dialogue.rs:1177`). A name means the reference `ObjectLocals::resolve` picks.
2. A system beside `apply_breaks` (`breakable.rs:93`) applies it: overlay first, then the live removal by class; no work when the state is already right (scripts
   call it every tick).
3. Enable in a loaded cell needs the placement: keep what was taken out live, by id. One hidden since the cell loaded, or a static
   (`hide_covered` is one way), shows at the next load: log it.
4. `mw_walkers_bevy/src/bodiless.rs` `follow_bodiless` must not spawn a hidden actor.

**Ruled out:** Bevy's `Disabled` on the entity: a cell reload would bring it back, and statics have no entity.
**Tests:** `sf_world` overlay: hidden left out of `apply`, back after enable, v2 bytes load. `sf_save_bevy` formats. `mw_rpg_bevy`: a script hides its own
reference and `GetDisabled` reads 1. `mw_walkers_bevy`: a hidden bodiless actor is not spawned.
**Risks:** quest people vanish or appear that stood still before; after a skipped character creation check who scripts hide in Seyda Neen.
**Not verified:** nothing compiled; OpenMW's `World::disable` not opened.
**Docs:** lane row DQ-7; `scripting-adapter.md:219`; wiki `engine/rpg-and-scripting.md`; ledger `dialogue-quests.md`: only the count of calls.
