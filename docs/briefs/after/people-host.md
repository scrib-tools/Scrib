# people-host: state (row of `NEXT.md`, taken by lane tools)

Branch `claude/after-people-host`, from `main` 01880ee3e. After version 1: no pull request, CI never ran.
**Holds `main` 238dcb31e and `claude/ui` fd8925491** (25th, 09:45 Bangkok): both conflicts cleared, none left. What `main` had added to the moved code was ported by hand: activities, `Do` windows, errands, walking,
and facing the leader stand still with `ai.run off` (`AiThinkSystems`, now set where the engine adds these systems); a seat in use goes on.

## What works
Engine crate `superfargoth/crates/sf_people_bevy`, moved out of `mw_walkers_bevy`, behaviour meant to be the same. Module docs say how.
- 1, 2: `performer`, `held_host`, `stand_in`, `names`, `npc_hold`, `lead_in`, `footing`. `Person` marks who the AI moves, `HandLimits` its strength.
- 3: `slot_use` (`add::<W: Routine, A: SlotOrder>`). 4: `errand` (`add::<W, F: Fights>`).
- 4b: `activity`, `doing`, `standing`, `body_lost`; hooks `DirectiveEnds`, `PersonFacts`, event `BodyLost`.
- 5: `directive_drive`, `follow`, `in_view` (whom a player sees), `run_ops`, `mesh_memo`: walk to a place, investigate, lead, follow, wait at a
  door while seen. `directive_drive::add::<R: Routines>`: `R` is all a game hands in (stack rules, wander, extras, locks, its player, what
  scripts read); `()` is a game with none of it. Morrowind's is `MwRoutines` in `mw_walkers_bevy/src/directive_drive.rs`. Order against it
  with the set `DirectiveSystems`. Tunables renamed, values the same: `mw.ai.travel.*` is `ai.travel.*`, `mw.ai.view.*` is `ai.view.*`
  (an override under an old name no longer applies).
Tests of the engine crate have made-up people only: seat, box, workshop, two places in a row, a follower.
One more needs: nothing new is content here.

## Tried
On the merge above, green here: 23 tests of the engine crate, 206 named ones of the walkers (activity, slot, errand, directive, follow, door, lead, greeting, drive, performer, think), 16 of the dev tools
(tunables, catalog), clippy on `sf_people_bevy`, `mw_walkers_bevy` with their tests and on the game's program, the censuses, wiki refs. Not run on it: `mw_exterior_bevy`'s and `mw_player_bevy`'s tests, CI.

Slice 5, green here: clippy on `sf_people_bevy`, `mw_walkers_bevy`, `mw_devtools_bevy`, `mw_player_bevy`, `mw_exterior_bevy`; 23 tests of the
engine crate, 287 named ones of the walkers, 10 of the player (`company`), 14 of the dev tools (`tunables`), 269 of the exterior (`level::`).
Two lines of game tests follow the renames; their assertions are unchanged.
Not run: the ignored tests (install), `cargo deny`, CI. `cargo hakari generate --diff` (0.9.36) wants two old lines out of the workspace-hack;
it said the same before this slice, so nothing was changed. The game's program was not built. Nobody has seen any of the slices in the game.
**Open, found by a test in slice 4b, not explained:** in the made-up workshop a held body lets go, gets free and starts afresh; the box lies
under its feet (0.06 m) and its second pick-up stood still for 60 s. Not known whether the game has it too.

## Next
6. Proof: two made-up people with a routine in `sf_sample`, files only (`sf_sample/src/people.rs` has standing figures today; look at
   `claude/after-sample` and `claude/after-hosts` first, both change the sample). They need a navmesh of the level, `Mover`, `NavCorridor`,
   `DirectiveDrive`, and the `add`s of this crate.
   Gap to close there: `impl Routines for ()` does nothing under a `StayNear`, so a person without a wander stands where the order finds it
   and does not walk back to its post.
From 16:00 on the 25th no new slice (`AFTER-V1.md` 3): merge `origin/main` once the interface pass is in it, compile, run the tests below.

## Lines to add
- CHANGELOG: "Engine crate `sf_people_bevy`: who has a person's body, hands that pick up, hold, use, put down and give things, errands, chairs
  drawn out before sitting, seats and beds, activities and the schedule windows that pick them, walking to places, following and leading (out
  of `mw_walkers_bevy`). `mw.ai.travel.*` and `mw.ai.view.*` are now `ai.travel.*` and `ai.view.*`."
