# Player death (the save-reload family)

Owner default 2026-12-18: no penalty, back to a save. Crates `sf_death_bevy` (the cycle), `sf_ui_screens::death_screen` (the
screen; `sf_death_bevy/src/screen.rs` opens and closes it), game wiring in `mw_player_bevy`, `mw_saves_bevy::death`, `mw_exterior_bevy::pause_menu`. Wiki: `docs/wiki/engine/saves.md`.

## Goal
When the local player's health reaches 0 the death plays out, the screen offers a save to go back to, and nothing can save a dead
player. Before this, `CombatantDied` was written and nothing followed.

## Reuse check
- Bevy: nothing (no game-state flow for death). Our own: `CombatantDied`, the takeover (ragdoll / death clip, never handed back),
  `PlayerCamera::set_view`, `SaveGate`, `LoadRequest::latest`, the screen stack and `pause_menu.rs` patterns, `OpenSaveLoad`.
- Crates and GitHub: none fits (a death screen is game UI over our own stack). OpenMW is the behavioural reference (below).

## Industry comparison
- OpenMW: `character.cpp:870-876` `playRandomDeath` -> `useDeathCamera()` (third person forced; "first-person animations do not
  include death"); `actors.cpp` ~1865-1885 `killDeadActors` -> for the player `askLoadRecent()` after the death animation;
  `statemanagerimp.cpp:119` `askLoadRecent`: no save -> main menu, else "The most recent save is '{save}'. Load it?"
  (`en.yaml:15` `AskLoadLastSave`). Ours: same flow, a screen with three entries instead of a Yes/No box.
- Skyrim: reloads the last save a few seconds after death (stepmodifications.org SkyrimPrefs; autosave on travel/rest/wait,
  default on). Cyberpunk 2077: game-over screen, load latest or choose, regular autosaves, no penalty (gamepressure
  `death-and-its-consequences`). Witcher 3: load recent / load / main menu. Dragon's Dogma 2: death screen, last save or last inn
  rest. Ours matches the Cyberpunk / Witcher entries.
- Unreal `AGameMode::RestartPlayer`: a new pawn is spawned, the dead one is not healed. Ours: `respawn_dead`. `MinRespawnDelay`
  has no documented default; our beat is a `Guess`.
- Xbox Accessibility Guideline 116: no timed auto-dismiss on non-core prompts: the screen waits for a choice. Game Accessibility
  Guidelines: autosave plus manual saves.
- A return without a save: the screen offers it (`DeathChoice::Respawn` in `DeathScreenModel::offers`, 2026-12-22), the game carries it out
  (`sf_sample/src/death.rs`). Not built, optional later setting: Elden Ring (drop currency + checkpoint) and RDR2 (respawn with a cost), the other family.

## Design
1. **Who.** `DeathCycle` marks the local player's combatant (the game puts it on the body it spawns); `Dead` marks it while dead.
2. **Death.** `CombatantDied` for it with health still 0 when `Update` reads it (a bout that refills in the same fixed step never
   counts). Input: `ContextActivity::<PlayerControls>` off (camera input is on the same context). View: third person, the old view
   restored on revive. Saves: `SaveGate::refuse(DEAD_REFUSAL)`, so an autosave of a dead player is impossible.
3. **Beat, fade, screen.** `PlayerDeath { phase Alive|Beat|Fade|Screen }`: `death.beat_s` then `death.fade_s`; the backdrop's cover is
   `PlayerDeath::fade()`; no timeout on the screen.
4. **Screen.** Entries Load most recent save (only with a save; a muted line names it: place and the usual save subtitle), Choose a
   save (`OpenSaveLoad(Load)` on top), Main menu. `sf_death_bevy/src/screen.rs` `DeathWindow` keeps it (opens when fading starts, reopens after a
   failed load cleared the Menu layer, stays shut while any load asked while dead, "Choose a save" too, is on its way:
   `PlayerDeath::loading`, closes on Alive); `mw_saves_bevy::death` hands it the entries and the save's line; Main menu is `mw_exterior_bevy` (it owns the app phases).
5. **Load and revive.** `LoadMostRecent` -> `LoadRequest::latest(None)` (the newest save of any reason). The load's arrival on a
   `Dead` body (`TravelArrived::reload`; a door travel that arrives after a death in its fade-out carries the corpse and changes
   nothing) replaces it with a fresh body (`mw_player_bevy` `respawn_dead`, ordered before `DeathSystems`); the cycle ends when the
   dead body is gone: saves are allowed, view and input are the fresh body's.
6. **D2.** `AutosaveTrigger::Travel` on a `TravelArrived { reload: false }` (`mw_saves_bevy` `autosave_on_arrival`; while dead the
   gate holds it and the load drops it); the switch `save.autosave.on_travel` decides. Rest: no producer exists (no rest UI), so `on_rest` has no writer yet.
7. **Owner check.** Sparring kit panel switch "Next hit on me is lethal" (no key): `LethalNextHit` holds the player's health at 1 and
   skips the bout's refill; the partner's next landed hit kills through combat's real death.

## Tunables
`death.beat_s` (s, 0..15, `Guess` 2.5), `death.fade_s` (s, 0..10, `Guess` 1.5); both in the game catalog, bound to `DeathTiming`;
override test `sf_death_bevy` tests, and `mw_exterior_bevy` reach test sets them through `SetTunable`.

## As built (2026-12-18)
`sf_death_bevy/src/lib.rs`, `src/screen.rs` (2026-12-25, both games); `sf_ui_screens/src/death_screen.rs`; `mw_saves_bevy/src/death.rs`; `mw_exterior_bevy/src/pause_menu.rs`
(`host_death_main_menu`, labels from `death-*` in `bevyrrowind.ftl`); `mw_player_bevy/src/dummy.rs` (`LethalNextHit`).
Tests: `sf_death_bevy` (6), `mw_player_bevy` `the_armed_lethal_blow_kills_the_player_and_is_not_refilled`,
`a_load_arriving_on_a_dead_body_respawns_a_fresh_one`; `mw_exterior_bevy` `a_dead_player_reaches_the_death_screen_and_loads_the_most_recent_save`,
`the_lethal_row_arms_the_blow_and_confirms_each`; `mw_saves_bevy` `a_door_travel_arrival_asks_for_an_autosave_but_a_load_does_not`.
Not proven live: the full loop in the running game (death in `FixedUpdate`, screen, real load, fresh body), awaiting the owner (CB-24).
