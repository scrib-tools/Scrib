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

One more needs: nothing new is content here.

## Tried
Slice 4: green here: clippy on `sf_people_bevy`, `mw_walkers_bevy`, `mw_exterior_bevy`, `mw_player_bevy`; 163 named tests of the walkers, 8 of
the engine crate; hakari. Not run: the exterior's and the player's tests, `cargo deny`, the 4 ignored ones. The program was not built.
Slice 3: green here: clippy on `sf_people_bevy`, `mw_walkers_bevy`, `mw_player_bevy`, `mw_exterior_bevy`; 198 named tests of the
walkers, 22 of the player, 25 of the exterior's levels, 6 of the engine crate; `cargo hakari` (nothing to change). The game's program
itself was not built in this slice.
Slice 2 was green on clippy, 325 named tests and hakari. The tests that need the install did not run. Nobody has seen any of it in the
running game. `cargo deny` was not run (not installed).

## Next, in this order (cuts: `superfargoth/docs/specs/crate-splits.md` section 1, the table "What crosses a group boundary")
4b. `standing`, `body_lost`, `doing`, `activity` in one slice: they name each other. Read for it, nothing written. Cuts:
   - The directive's end (`cancel_where` / `finish`, `Renewing`, `record_runs`, `follow_renewals`: 3 places in `drive_activities`) becomes a trait
     over a `SystemParam` with a static function, taken as `StaticSystemParam`; the game's holds `AiRuns`, `DirectiveDrive`, `AiPackageExtras`; `()` for
     a game without them uses `ModernPolicy`. `With<DirectiveDrive>` then leaves the two body queries.
   - `Walker` is only `Routine` (`release`, `face`, `walk_speed`).
   - `standing`: the pace is a pure function of the actor's key (`mannerism::Person::new(key, 0).pace(&habits)`), so `Mannerisms` is not needed;
     the slot name is `names::slots::FULL`.
   - `body_lost` removes the game's `MannerismRun`: trigger an entity event, the game observes it. Its IK names are in `names::params`.
   - `doing`: `ActorFacts` (class, faction, rank; `tes3`, `WalkerContent`) stays the game's, behind the same kind of trait: facts of one actor, and its name
     for the log. `world.hour` is the engine's.
   - `LifeProps` is saved in the world overlay under "props": `sf_people_bevy` then needs `sf_world_bevy`. The name must not change.
5. `directive_drive`: the wander (`mw_ai`) becomes a hook the game fills (`Routine` is its beginning).
6. Proof: two made-up people with a routine in `sf_sample`, files only.
Merge `origin/main` before every slice: these files still change for version 1.

## Lines to add
- CHANGELOG: "Engine crate `sf_people_bevy`: who has a person's body, hands that pick up, hold, use, put down and give things, errands with a thing, chairs drawn
  out before sitting, stand-ins, using a seat or a bed (out of `mw_walkers_bevy`)."
