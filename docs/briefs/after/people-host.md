# people-host: state (row of `NEXT.md`, taken by lane tools)

Branch `claude/after-people-host`, from `main` 01880ee3e. After version 1: no pull request, CI never ran.
Trial merge with `ci/batch18` (2026-12-25): 2 conflicts, `mw_walkers_bevy/src/walkers.rs`, `sf_people_bevy/src/slot_use.rs`.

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
Merge `origin/main` before every slice: these files still change for version 1.

## Lines to add
- CHANGELOG: "Engine crate `sf_people_bevy`: who has a person's body, hands that pick up, hold, use, put down and give things, errands, chairs
  drawn out before sitting, seats and beds, activities and the schedule windows that pick them, walking to places, following and leading (out
  of `mw_walkers_bevy`). `mw.ai.travel.*` and `mw.ai.view.*` are now `ai.travel.*` and `ai.view.*`."
