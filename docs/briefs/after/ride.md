# Handoff: mounts (lane `ride`, branch `claude/after-ride-seat`)

**For the owner:** nothing to see yet. The page with the options: `docs/reviews/sheet-mounts-2026-12-25.html` (two questions). Researched: yes, but Rockstar's own slides are blocked here.
Spec: `superfargoth/docs/specs/mounts.md`. CI never ran.

## Built
- `superfargoth/crates/sf_mount` (no Bevy) and `superfargoth/base/framework/mounts/mounts.toml`: gaits, turning, stopping before a cliff, jump, saddle, sides. 7 tests, clippy green. **Nothing in a game uses it.** All numbers are guesses.

## Next: slice 2, `sf_mount_bevy` and the scene `level-ride` (what the reading found, nothing of it tried)
1. **Body.** An entity with its own `Locomotion`, `MoverParams`, previous and current `TickPose`; a system in `FixedUpdate`, `ActionSystems::Command`, moves it by `KinematicMover::step_batch` against the ground resource
   `G` (generic plugin like `SfActionPlugin<G>`). Set `springs.turn = TurnRates::uniform(wish.turn_rps)`, `halflife_velocity` / `halflife_brake` from the file, `desired_facing: None`; jump by `Locomotion::launch`. `advance_capped` in `sf_controller/src/motion.rs`
   needs a goal over 1e-3 m/s to turn, which is why `Ride::step` never wishes less.
2. **Ground ahead** for `dares`: downward `ProbeQuery`s along the way it goes, out to its stopping distance.
3. **Rider.** `sf_interaction_bevy/src/ladder.rs` is the pattern, line by line: approved use, claim, glide on, `Carried` + `Operated`, `emptied` command, let go when struck, moved, held or lost, `Carried::rest` for the save. `Carried.feet` is the rider's
   feet: saddle minus its hip height. `carry` zeroes the velocity: jumping off at speed must set it after removing `Carried`.
   The rider's stick in `Command` is world x/z already (the camera's turn is in it, see `push` in `ladder.rs`).
4. **To be aimed at**, the mount needs a `PlacementId`, a def with a `Pose` slot (`IndexChange::Insert`, `reanchor` as it moves) and a body the focus ray hits; how a moving object reaches the game's ray (`FocusBodies` in `mw_exterior_bevy/src/level.rs`) was not read. `seat.rs` also answers
   `Pose` slots: keep it off mounts, perhaps by `Occupancy::Attach`, which nothing reads yet as far as I saw.
5. **Not walked through:** `OtherBodies` (the host rewrites it every tick: add the mount after that, before `Move`), `BlockingBodies` for people.
6. **Drawing:** the block animal of `sf_wildlife_bevy/src/stand_in.rs` (it looks along -z, a mount along +z).
7. **Scene:** copy `wildlife.ron`, `wildlife.kit.ron`, `level/wildlife.rs`, the `level-wildlife` entry in `scenes.ron`; `levels/ride.mounts.toml` says which mount stands where. Tunable `mounts.enabled` (off) with its `FeatureSwitch`, crate in `CATALOG` (`mw_devtools_bevy/src/perf/tunables.rs`),
   visual check RIDE-1. New Bevy crate: `cargo hakari generate && manage-deps`.
Then slices 3 to 6 of the spec.

## Lines for others
- ROADMAP: `ride-seat` `[~]`: rules built, body and scene next.
- `interaction-vehicles.md` section 8: mounts are in `mounts.md` now.
