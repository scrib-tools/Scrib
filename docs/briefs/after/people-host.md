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

One more needs: nothing new is content here.

## Tried
Slice 2, green here: clippy on `bevyrrowind`, `sf_people_bevy`, `mw_walkers_bevy`, `mw_player_bevy`, `mw_interaction_bevy`,
`mw_devtools_bevy`, `mw_exterior_bevy`; 258 named tests of the walkers, 37 of the player, 25 of the exterior's levels, 5 of the new crate;
`cargo hakari generate --diff` and `manage-deps --dry-run` (nothing to change).
The tests that need the install did not run. Nobody has seen it in the running game. `cargo deny` was not run (not installed).

## Next, in this order (cuts: `superfargoth/docs/specs/crate-splits.md` section 1, the table "What crosses a group boundary")
3. `slot_use`. Read, not begun; the edges and a cut for each:
   - `Walker::release_held_intent` and `w.driver.face(FaceTarget::Yaw(yaw), 0.0)` (end of `drive_slot_uses`): a trait the wander fills
     (`Routine: Component<Mutability = Mutable>` with `release`, `face`), a type parameter as `lead_in::seat_leads::<B: LeadBody>` has;
     `Person` implements it with nothing to do, for a game without a wander.
   - `WalkerActivity::{slot, directive, source}`, only read: a second trait and type parameter. No copied component: it would have to be
     kept in step on every write of the activity.
   - `clear_corridor_goal` (`walkers.rs`) moves along; `ActorSpace` is `sf_physics_bevy::body_block::BodySpace`; `POSE_SLOT` is
     `names::slots::FULL`; `GameClock` comes from `sf_ids`, not `sf_sky_bevy`.
   - `test_bases` is `cfg(test)` and used by three test files of the game: it stays with them.
4. `errand`, `activity`, `standing`, `doing`, `body_lost`: `Reaction`, `AiPackageExtras`, `AiRuns` are the edges to cut.
5. `directive_drive`: the wander (`mw_ai`) becomes a hook the game fills (the trait of 3 is its beginning).
6. Proof: two made-up people with a routine in `sf_sample`, files only.
Merge `origin/main` before every slice: these files still change for version 1.

## Lines to add
- CHANGELOG: "Engine crate `sf_people_bevy`: who has a person's body, hands that pick up, hold, use, put down and give things, chairs drawn
  out before sitting, stand-ins (out of `mw_walkers_bevy`)."
