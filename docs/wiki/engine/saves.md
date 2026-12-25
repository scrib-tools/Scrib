# Saves

## What it does
One self-contained file per save, made of owner-keyed, versioned sections. The framework writes atomically off the
main thread; each owner supplies snapshot, apply and migration. The game has quicksave/quickload, a save/load
screen and Continue.

## How it works
- **File** (Bevy-free `superfargoth/crates/sf_save`): 64-byte preamble, table of contents, sections postcard-encoded,
  LZ4 when it helps, blake3-hashed (`container.rs:311` `SaveWriter`, `:421` `SaveFile`). `sf/meta` first and raw so a
  list reads a few KiB (`read_meta` `:556`). `Registry` (`registry.rs:149`): current/oldest versions, stepwise
  `v -> v+1` migrations; newer versions refused by name.
- **Write**: `write_atomic` (`fs.rs:242`): temp, fsync, read-back verify, optional `.bak` (only of a file that loads: a damaged save never replaces its good `.bak`, one whose picture alone is bad never a whole one), rename;
  a file another program holds is retried for 150 ms (`retrying`), an old save that stays unreadable is not overwritten. Slots: `SlotDir`
  (`slots.rs:126`), `<n>-<reason>.sfsave`, automatic saves rotate. CLI `sf_save info|verify|dump`.
- **Plugin** (`sf_save_bevy/src/lib.rs`): `SaveRequest` (`:399`) -> `SaveGate` (`:183`; transient blockers wait;
  `refuse(reason)`, the player is dead, answers every save at once while held; a refused autosave retries every
  `AUTOSAVE_RETRY` 1 s) -> snapshot at frame end after `FixedUpdate` -> encode and write on the IO pool -> `SaveDone`.
  `LoadRequest` (`:430`): read/verify/migrate off-thread, then replace every provider in apply order (never merge) ->
  `LoadDone`. A `LoadTransition` defers apply to the fade's black cut (`apply_pending_load` `:1288`).
- **Sections** are added with `add_save_section`; sections no provider knows stay in `DormantSections` (`:310`) and are
  written back byte for byte.
- **Autosave** (`Autosave` `:236`): `save.autosave.interval_min` of play (10; 0 = off; any save restarts it) and the game's
  `AutosaveTrigger` (`Travel`, `Rest`; `save.autosave.on_travel` / `on_rest`, on). Kept per playthrough:
  `save.autosave.keep` 3, `save.quick.keep` 2; only a new save of the same kind (the meta's, not the file
  name's) removes older ones, never a manual save.
  Dropped while a load runs, and while no game runs (`SaveGate::end_game`, held by `teardown.rs` outside `InGame`: play
  time stands still, nothing waits or is retried). `Autosave::enabled` false (`view`/`scene` runs, `leave.rs`): no automatic save, F5 and the
  menu still save, so a test level becomes Continue's save only if somebody saves there. Interval, triggers and
  `save.on_exit` are rows of the Gameplay options (`base/ui/options.ron`).
- **A place that is gone** (a save or door into a worldspace without an index, `Streaming::is_unavailable`): `mw_saves_bevy`
  `gate_place` holds saves until streaming knows the active place, then refuses every one there, the exit save too; `mw_exterior_bevy/src/phase.rs` goes back
  to the main menu, from play at once (`place_gone`), from the loading screen after the fade, and says why (`place-gone`). A door or trip brings the player
  back to where they stood instead (`ArrivalSpot::has_way_back`, `mw_player_bevy` `await_ground`); saves only wait meanwhile, so quitting then keeps an exit save.
- **Save on quit** (`sf_save_bevy/src/leave.rs`): `LeaveRequest(FrontEnd|Desktop)` -> an `Exit` save -> `LeaveEvent::Go`
  (Desktop: `AppExit` next frame). Refused: leaves unsaved, logged. Failed: stays once, the next request leaves. Bounded by
  `save.exit_wait_s` (10 s real time). Loads are refused meanwhile. Without an exit save it still
  waits, as long, for a save being written (an autosave without its picture) and a quick or manual one asked for before. Game: `sf_menu_bevy/src/leave.rs` (pause menu,
  window close; a promised save that did not happen is told in the menu; release start only).
- **Pictures** (`sf_save_bevy/src/picture.rs`; `save.thumbnail.on`, off until the owner has seen it): optional section `sf/thumbnail`, an RGB PNG, 16:9, `save.thumbnail.width` 256, `.color_bits` 6. `start_save`
  snapshots, asks (`SavePictures`) and holds the write; `start_held` starts it with the answer, or without one: declined, no
  source, off, `.wait_s` 0.5 s real time, half of `save.exit_wait_s` while leaving, or at once when the world goes. Crop, scale and PNG
  run in the save job. The source calls `set_source(true)`, polls `take_ask()`, answers `answer(id, Option<Picture>)`.
  Here that is `mw_saves_bevy/src/capture.rs` (once a frame, both sides of `SaveSystems`) over `sf_view_picture_bevy`
  ([frame-and-views](frame-and-views.md#a-picture-of-the-view)); without a renderer there is no source. When no save `waits_for(id)` it gives up.
  A load skips the section, so it is never dormant. The list (`mw_saves_bevy/src/pictures.rs`): `read_picture` per row on the
  IO pool (`read_section`: the file's head and that section only), kept while the screen is open; no or a bad one: no
  room is kept. Shown beside the list for the chosen save only, never enlarged; switched off, not at all (`SaveLoadModel::pictures`).
- **Game sections** (`mw_saves_bevy/src/lib.rs:1-60`): `sf/overlay` (taken/removed placements by `PlacementId`; v2:
  each may carry a reset stamp, class + born game ms, that a cell load's `reconcile` expires; v3: the hidden ones,
  `set_disabled`, none in an older save; `sf_world/src/overlay.rs`),
  `sf/rpg`, `sf/clock`, `sf/weather` (seed, overrides, surface), `sf/character/<key>` (position, `ActionState`,
  `Locomotion`, inventory, effects), `sf/effects`, `sf/services`, `sf/quests` (the quest each
  player follows, left out when nobody chose; `mw_saves_bevy/src/quests.rs`), `sf/map` (land uncovered, places found, pins; map.md), `mw/rpg` (dialogue state, containers, script
  locals/globals), `mw/waiting` (below, "Commands under way"), `mw/ai_runs` and `mw/follow_ends` (what scripts read of an actor's packages; where their follow orders end, by actor and
  the `DirectiveId` of `sf/ai`), `mw/greetings` (whom a script's `ForceGreeting` sent and who is not heard to the end, the one
  talking first; `mw_saves_bevy/src/greetings.rs`, applied after `mw/scripts`), `mw/questions` (the scripts' boxes with buttons nobody
  answered yet, the answers no script read yet, and the questions of scripts with a call that does not run yet, whose answer was
  thrown away, by asker; `mw_saves_bevy/src/questions.rs`, applied after `mw/scripts`: the boxes come up again in the next frame,
  the last kind only once the script runs whole, else it stays in the saves; an asker gone from the content is dropped). Stable ids only, never entity bits.
- **Files**: `<user data>/saves/single/<world id>/<n>-quick.sfsave`. F5/F9, rebindable (`mw_controls_bevy::Control::QuickSave`).
- **Quickload** runs in the live game behind a blackout: sections replaced at the cut, `StartTravel { reload: true }`
  moves the player and respawns resident cells from the overlay. Its arrival gives the player a fresh body
  (`mw_player_bevy/src/lib.rs` `respawn_on_load`; every hold of the old one, death, knockdown, physics layer, goes with
  it), then `arrive` puts the saved action and mover state on it and hands back a restored physics-held move (a
  knockdown saved mid-fall gets up; BG-342). A fresh run takes the newest quicksave of any world that loads.
- **At rest** neither the list's nor the death screen's systems run: `menu.rs` `menu_waits` (an unread `OpenSaveLoad`,
  `SaveLoadEvent`, `VerifyDone` or `SaveDone`, the open screen, reads of a closed one), `sf_death_bevy/src/screen.rs` `death_screen_waits` (dead, or dead a
  frame ago, the open screen, its answer). A new message or cause of theirs goes into these conditions too.
- **Look**: `sf_ui_screens/src/saveload.rs` is a full screen (`kit.rs`): rows (place, in-game date, kind) at the left, the chosen save's
  `SaveEntryView::facts` and the buttons at the right. `SaveMeta::character_name` comes from `PlayerIdentity` (`menu.rs` `display`; empty in
  saves before 2026-12-25) and stands in the rows when the list holds several characters.
- **Screens**: `mw_saves_bevy/src/menu.rs` (`OpenSaveLoad`, `LoadChosen`, `DeferLoads`) serves the pause and main
  menus, both lists in `newest_first` order, a `.bak` beside its save no row (`Folder::list`); damage behind the
  head is marked later (`checks.rs`: whole files through `sf_save::is_damaged` on the IO pool, top row first, one at a time, a verdict
  kept per path, `save_id` and file date while the screen is open; locked or newer: no mark); Continue = `LoadSource::Newest` ([below](#a-save-that-does-not-load)), and the main menu asks the same check for the line under it ([ui-and-menus](ui-and-menus.md)). Toasts via `sf_ui_bevy::Toasts`. A save is titled by the player's cell (`display`, from
  `mw_rpg_bevy::place::PlayerCell`): interior or named exterior cell, else region, else `sDefaultCellname`.
- **New game baseline**: `sf_save_bevy/src/baseline.rs` (`apply_baseline`), captured on first Frontend entry.

## Bevy features used
`AsyncComputeTaskPool`/IO task pool, `Time<Fixed>` tick boundary, resources and events. No Bevy scene format.

## Switches and counters
Counters (with `SfDiagPlugin`): `save/snapshot_ms`, `save/encode_ms`, `save/write_ms`, `save/bytes/<owner>`,
`load/total_ms`. No `--off` part.

## Player death (D1, 2026-12-18)
A dead player refuses every save (`SaveGate`, `sf_death_bevy`); `sf_death_bevy/src/screen.rs` opens and closes the death screen, `mw_saves_bevy::death`
fills it (Load most recent save = `LoadRequest::latest(None)`). A door's arrival writes `Travel` (`autosave_on_arrival`), a finished rest `Rest`
(`autosave_on_rest`, not when dead; a load drops a rest still pending). Spec `superfargoth/docs/specs/player-death.md`.

## Dead actors (2026-12-20)
Rides `sf/overlay`; spec save.md "Dead actors".
- **Written:** a kill writes the placement's `death` blob (game ms, pinned; `mw_walkers_bevy/src/deaths.rs`
  `remember_deaths`). Once the corpse is `PoseAtRest` (Rapier ragdoll asleep, Delirium's frozen after lying still; never a
  blown-up or timed-out one), `remember_death_poses` keeps the `death_pose` blob (`sf_character_bevy::death::DeathPose`:
  `Skeleton::id`, joint locals + rig scale, ~21 B a joint, version byte 2; layout 1, a non-positive scale or a non-unit
  rotation read as no pose), cleared when the body moves again.
  One that died with its weapon out also gets the one-byte `death_readiness` blob: `mark_died_before` draws it again
  (`CharacterReadiness`), or the weapon would be hidden as one put away.
- **Place:** its rig's rest place, like any actor pose: at cell unload, in the snapshot (`snapshot_overlay` -> `poses.rs`
  `persist_actor_poses`, living NPCs too) and at a cell crossing (`crossing.rs`: dead bodies, Mover-less fighters).
- **Back:** `DiedBefore` (`sf_character_bevy/src/death.rs` `mark_died_before`) dies again where it lies, no blow, once its
  ground is loaded (`lay_out_dead`, `GroundReady`). With a kept pose (`RestPoseBefore`) it lies in it from the first frame
  (BG-343): takeover kind `Rest` (Delirium), else the limp ragdoll spawned asleep (`sf_physics_bevy::RagdollAtRest`).
  Without one (older save, saved mid-fall, another skeleton) it crumples. A `searched` blob re-dresses it from its saved
  store (`mw_rpg_bevy/src/body_loot.rs` `searched_again`).

## A character this build cannot read
`UnreadPlayer` (`bevyrrowind/crates/mw_saves_bevy/src/lib.rs`): from blob version 3 on, the bytes and the name are kept and written
back unchanged until the player has an identity again; the player is told once. Older blobs hold no identity and are rewritten.
The blob (`PlayerExt`, v4): view, `PlayerIdentity` (v3, whose layout is frozen as `PlayerIdentityV3`), the skill books that taught the character (`BooksUsed`, v4; none in older
saves). Every load sets them, also to none. While an unreadable blob is kept, books read meanwhile are not saved.

## Records made in play
`sf/records` (`sf_save_bevy/src/sections/records.rs` `RecordOverlay`) holds them; it loads first (`order::RECORDS`), before bags, stores, dropped things and spell books that name a `save:` id (a made spell is an effect source again in the same step). The game's set is `mw_rpg_bevy/src/created.rs` `replace`: the save's list replaces the running one whole. A save without the section, and a new game (the baseline), load none. `next_id` is saved, and an id somebody has is passed over. An entry the content can't take is logged and kept. A made record wins over content that brings the same id later. Inside, a value has the fields of the `tes3` crate's struct, none with a default: a field that crate adds would leave every older potion out, so `created_tests.rs` `the_saved_layout_of_a_potion_is_pinned` (and `.._spell_..`) holds the layout and says what to do when it changes.

## Commands under way
`StatCommand` and `EffectCommand` wait for the fixed tick, which stands while a screen is open. A save holds the players'
unread ones (`mw/waiting`, `mw_saves_bevy/src/waiting.rs`; `EffectCommand::waiting`, `StatCommand::waiting` know where the
tick stopped reading) and they run on the first tick after its load. What waits for another actor's sheet is written into its saved
sheet as done (`mw_rpg_bevy/src/stats.rs` `persist_actor_stats`), as it may not be there to take a command; for its effects it is lost. A load drops the running world's unread
ones before the sections run (`forget_commands`, `bevyrrowind/crates/mw_saves_bevy/src/lib.rs`), so a brew's skill use or a
paid spell does not outlive it; what a section writes stays. State that waits for such a command is reset too
(`Readied::forget_switch`).

## A save that does not load
- `LoadSource::Latest` (this world) and `Newest` (every world) take the newest save that verifies, migrates and decodes
  (`load_newest`, `sf_save_bevy/src/lib.rs`), a `.bak` beside its save included; `LoadReport::passed_over` names what they
  went past, `LoadError::NoneLoads` all of it; the player is told the newest one's name and how many more (`fell_back`). Order: `newest_first` (`sf_save/src/slots.rs`): in a world the
  meta's `sequence` (unreadable: the file number), a save before its `.bak`, never the clock; between worlds the dates.
  A save's kind (`SlotEntry::reason`: the label, F9, rotation) is its meta's too: a manual save over a quicksave's row is
  manual, and F9 then loads that quicksave from its `.bak`.
  `is_damage` / `is_newer`: a newer build's file, or one that could not be read, is refused, not called damaged.
- `VerifyRequest` -> `VerifyDone`: the same read without applying. Continue asks before `Loading` (`main_menu.rs`
  `continue_checked`; any other choice drops the answer, `ContinuePending`); the Load screen asks for every
  choice (`mw_saves_bevy/src/menu.rs` `checked`) and, for a damaged one,
  shows `SaveLoadScreen::offer` with the nearest good save (`LoadError::Corrupt.fallback`). Words: Fluent `saves-*`.
- A bad optional section (the picture) alone damages nothing: `SaveFile::verify_needed`, `verifies`.
- Rotation counts and removes only files that verify; a damaged one goes only when the player deletes it.
- Deleting (`sf_save::delete`, `slots.rs`) removes the save and an older state of it in the `.bak`. A `.bak` that is a save of
  its own stays and takes the row: another kind (the quicksave a manual save was written over, which F9 loads), the good one of a
  damaged save, one nobody can judge now (a newer build's, locked). A save that can't be deleted keeps its `.bak`. Writing over a row
  listed as `<save>.bak` writes `<save>` (`save_of`). One backup only: writing over the same row twice replaces it.
- The list's damage checks (`mw_saves_bevy/src/checks.rs`): one whole-file read at a time, also across closing and opening the
  list again; the one under way is waited for, off the main thread.

## No game, no save
Outside `AppPhase::InGame` the gate refuses every save (`mw_exterior_bevy/src/teardown.rs` `save_only_in_game`): the world is torn down, the last playthrough's session is not. `tear_down` refuses first and calls `abandon_session` (`sf_save_bevy/src/leave.rs`): queued saves, waiting or running loads and unread requests are dropped, a save being written is finished. A fade under way ends with the world, its black node too (`FadeTransition::reset`).

## The round-trip test
`bevyrrowind/crates/mw_exterior_bevy/src/come_back_tests.rs`: leave, Continue in a fresh run, every registered section equal. A new section
gets data in its `play`, or the test names it. The door fade is stood in for; the player's `arrive` is the real one.
`long_life_tests.rs` beside it plays the same evening for 40 rounds of New game, death, menu and Continue; `sf_diag_bevy::Levels` names
what grows (a saved part by its size).

## Known limits
No load-side identity check or mod diff (save.md S3); an open talk is not saved (one a script began opens anew); host `PlayerKey` is
a constant; guest character files (S4) not built.

## Specs
`superfargoth/docs/specs/save.md`, `net.md` ("Saves").
