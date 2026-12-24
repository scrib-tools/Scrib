# people-host: state (row of `NEXT.md`, taken by lane tools)

Branch `claude/after-people-host`, from `main` 01880ee3e. After version 1: no pull request, CI never ran.

## What works
New engine crate `superfargoth/crates/sf_people_bevy` (slice 1). Moved out of `mw_walkers_bevy`, behaviour meant to be the same:
- `performer`: `Part`, `WalkerBody`, `HostSystems`, `hands_ask` (who has which part of a body). The game keeps the systems that
  ask for hands and slots, and their order (`mw_walkers_bevy/src/performer.rs`).
- `held_host`: hands that take, hold and use things, for people and the player. `stand_in`: moves without a clip.
- `names`: the slots, parameters and IK targets a body's graph must offer. A test holds them equal to `mw_graphs::names`.
- `Person` (the game's `Walker` brings it and takes it away) and `Scripted` replace the host's look at the game's `Walker`.

One more needs: nothing new is content here.

## Tried
Green here: clippy on `bevyrrowind`, `sf_people_bevy`, `mw_walkers_bevy`, `mw_player_bevy`, `mw_devtools_bevy`, `mw_exterior_bevy`; 187 named tests
of the walkers (hands, seats, activities, errands, greetings, follow, doors), 12 of the player, 14 of the devtools, 5 of the new crate, 28 of the exterior's levels.
The tests that need the install did not run. Nobody has seen it in the running game, and `cargo deny` and `cargo hakari` were not run (not installed;
a new crate and new manifest lines, so run `cargo hakari generate --diff`).

## Next, in this order (cuts: `superfargoth/docs/specs/crate-splits.md` section 1, the table "What crosses a group boundary")
2. `footing`, `lead_in`, `npc_hold`: no game crate but `mw_physics::holder_limits` (npc_hold). `With<Walker>` becomes `With<Person>`.
3. `slot_use`: `POSE_SLOT` is `names::slots::FULL`; `Walker::release_held_intent` needs an engine component for the held intent.
4. `errand`, `activity`, `standing`, `doing`, `body_lost`: `Reaction`, `AiPackageExtras`, `AiRuns` are the edges to cut.
5. `directive_drive`: the wander (`mw_ai`) becomes a hook the game fills.
6. Proof: two made-up people with a routine in `sf_sample`, files only.
Merge `origin/main` before every slice: these files still change for version 1.

## Lines to add
- CHANGELOG: "Engine crate `sf_people_bevy`: who has a person's body, hands that hold and use things, stand-ins (out of `mw_walkers_bevy`)."
