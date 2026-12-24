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

One more needs: nothing new is content here.

## Tried
Slice 3: green here: clippy on `sf_people_bevy`, `mw_walkers_bevy`, `mw_player_bevy`, `mw_exterior_bevy`; 198 named tests of the
walkers, 22 of the player, 25 of the exterior's levels, 6 of the engine crate; `cargo hakari` (nothing to change). The game's program
itself was not built in this slice.
Slice 2 was green on clippy, 325 named tests and hakari. The tests that need the install did not run. Nobody has seen any of it in the
running game. `cargo deny` was not run (not installed).

## Next, in this order (cuts: `superfargoth/docs/specs/crate-splits.md` section 1, the table "What crosses a group boundary")
4. `errand` alone first (read, not begun). Its edges: `Reaction` is read for one fact, "in a fight" (`Phase::Combat`); `Walker` for
   `release_held_intent` (`Routine::release`) and `driver.walk_speed` (a new `Routine` method); `walker_limits()` in `recipient` becomes the
   recipient's `HandLimits`; `With<Walker>` in `start_errands` becomes `With<Person>`; `GameClock` comes from `sf_ids`.
   Then `standing` (its slot name is `names::slots::FULL`), `activity`, `doing` (`tes3`, `mw_actors`, `WalkerContent`: the game's part stays),
   `body_lost`: `AiPackageExtras`, `AiRuns`, `DirectiveDrive` are the edges to cut.
5. `directive_drive`: the wander (`mw_ai`) becomes a hook the game fills (`Routine` is its beginning).
6. Proof: two made-up people with a routine in `sf_sample`, files only.
Merge `origin/main` before every slice: these files still change for version 1.

## Lines to add
- CHANGELOG: "Engine crate `sf_people_bevy`: who has a person's body, hands that pick up, hold, use, put down and give things, chairs drawn
  out before sitting, stand-ins, using a seat or a bed (out of `mw_walkers_bevy`)."
