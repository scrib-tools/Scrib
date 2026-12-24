# people-host: state (row of `NEXT.md`, taken by lane tools)

Branch `claude/after-people-host`, from `main` 01880ee3e. After version 1: no pull request, CI never ran. Merges clean with main 01880ee3e.

## What works
Engine crate `superfargoth/crates/sf_people_bevy`. Moved out of `mw_walkers_bevy`, behaviour meant to be the same:
- Slice 1: `performer` (who has which part of a body), `held_host` (hands that take, hold and use things), `stand_in`, `names`.
  `Person` (the game's `Walker` brings it and takes it away) and `Scripted` replace the host's look at the game's `Walker`.
- Slice 2: `npc_hold` (pick up, put down, use, give, from where the own arm reaches; `npc_hold::add` registers it), `lead_in` (a chair
  drawn out before the seat), `footing` (where a body stands free beside a slot). `HandLimits` is a person's strength: the game sets it
  on `Walker` from its default Strength, without it an average holder's. `turn_at_once` stayed in the game's `performer.rs`: it
  asks for the game's activity, errand and slot use.
- Slice 3: `slot_use` (a person walks to a seat or bed, gets in, stays, sleeps, gets out). `slot_use::add::<W, A>` registers it. `W: Routine`
  is what the person goes on with (let go, face a way): the game's `Walker`; `Person` does nothing there. `A: SlotOrder` names one slot
  before the directives do: the game's `WalkerActivity`; `NoOrder` for a game without activities. A test of the engine crate has a
  made-up `Person` sit on a made-up stool and get up, with nothing of the game (no navmesh: it starts at the entrance).

- Slice 4: `errand` (fetch a thing, carry it, put it down or hand it over). `errand::add::<W, F>`: `W: Routine` (now also
  `walk_speed`), `F: Fights` says who is in a fight (the game's `Reaction`; `NoOrder` in a game without fights). A recipient without a
  carrier is judged by its `HandLimits`. Two tests of the engine crate, nothing of the game in them: a made-up person takes a box to its
  place; a box is handed to somebody strong enough and not to somebody too weak (no navmesh: all is in reach).

- Slice 4b: `activity`, `doing`, `standing`, `body_lost` (perform an activity record; a `Do` window picks one by what a place offers; clips
  at a spot; what ends when a fight or physics takes the body). Hooks a game fills: `DirectiveEnds` (what it keeps beside a stack; the game's
  `PackageEnds` in `directive_drive.rs`; `()`: nothing), `PersonFacts` (what an offer's `when` may read; the game's `RecordFacts` in `doing.rs`),
  event `BodyLost` (the game ends its gesture). The saved name "props" is the same. Tests of the engine crate: only a made-up potter works a
  pot at a made-up workshop, a smith does not; a taken body ends the activity.
  Repaired with it: somebody without a walk speed of its own got slower every tick while carrying (errand, activity); not Morrowind's people.

- Slice 5: `directive_drive`, `follow`, `in_view` (whom a player sees), `run_ops`, `mesh_memo`. A person walks to a place, investigates, leads,
  follows, waits at a door while seen. `directive_drive::add::<R>`: `R: Routines` is all a game hands in (stack rules, wander, extras, locks,
  its player, what scripts read); `()` is a game with none of it. Morrowind's is `MwRoutines` in `mw_walkers_bevy/src/directive_drive.rs`.
  Order against it with the set `DirectiveSystems`. Tunables renamed, values the same: `mw.ai.travel.*` to `ai.travel.*`, `mw.ai.view.*` to
  `ai.view.*` (an override under an old name no longer applies). Two tests of the engine crate over a made-up navmesh: two places in a row; a follower.

One more needs: nothing new is content here.

## Tried
Slice 4b: green here: clippy on `sf_people_bevy`, `mw_walkers_bevy`, `mw_exterior_bevy`, `mw_player_bevy`; 11 tests of the engine crate, 172 named
tests of the walkers, 275 of the exterior (levels, places; 16 ignored), 44 of the player; hakari. Not run: `cargo deny`, the ignored ones, CI. The
program was not built; nobody has seen it in the game.
**Open, found by a test, not explained:** in the made-up workshop a held body lets go, gets free again and starts afresh; the box lies under its feet (0.06 m)
and its second pick-up stood still for 60 s. Not known whether the game has it too. Seen with `Held` put on and off by hand.
Trial merge with `ci/batch18` (2026-12-25): 2 conflicts, `mw_walkers_bevy/src/walkers.rs` and `sf_people_bevy/src/slot_use.rs`.
Slice 4: green here: clippy on `sf_people_bevy`, `mw_walkers_bevy`, `mw_exterior_bevy`, `mw_player_bevy`; 163 named tests of the walkers, 8 of
the engine crate; hakari. Not run: the exterior's and the player's tests, `cargo deny`, the 4 ignored ones. The program was not built.
Slice 3: green here: clippy on `sf_people_bevy`, `mw_walkers_bevy`, `mw_player_bevy`, `mw_exterior_bevy`; 198 named tests of the
walkers, 22 of the player, 25 of the exterior's levels, 6 of the engine crate; `cargo hakari` (nothing to change). The game's program
itself was not built in this slice.
Slice 2 was green on clippy, 325 named tests and hakari. The tests that need the install did not run. Nobody has seen any of it in the
running game. `cargo deny` was not run (not installed).

## Next, in this order (cuts: `superfargoth/docs/specs/crate-splits.md` section 1)
6. Proof: two made-up people with a routine in `sf_sample`, files only. A person without a wander stands where a `StayNear` finds it and does not walk back to its
   post: `impl Routines for ()` has nothing for that yet, the routine needs it (or a `GoTo` before each window).
Merge `origin/main` before every slice: these files still change for version 1.

## Lines to add
- CHANGELOG: "Engine crate `sf_people_bevy`: who has a person's body, hands that pick up, hold, use, put down and give things, errands with a thing, chairs drawn
  out before sitting, stand-ins, using a seat or a bed, activities and the schedule windows that pick them, walking to places, following and leading (out of `mw_walkers_bevy`)."
