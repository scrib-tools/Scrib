# Handoff: mounts (lane `ride`, branch `claude/after-ride-seat`)

**For the owner:** nothing to see yet; the scene is the next step. The page with the options: `docs/reviews/sheet-mounts-2026-12-25.html` (two questions). Researched: yes, but Rockstar's own slides are blocked here.
Spec: `superfargoth/docs/specs/mounts.md`. CI never ran.

## Built
- `sf_mount` (no Bevy): the rules, `mounts.toml`, the tunables `mounts.*` (`mounts.enabled` off). All numbers are guesses.
- `sf_mount_bevy`: `MountPlugin<G>`, `Mount`, `Riding`, `spawn` (blocks). Headless over flat ground with a ditch: get on, walk, get off; stops before the ditch, jumps it when asked; the mount gone: the rider falls; switched off: nothing.
  **No game uses it yet**, and nobody has seen it.

## Next: the scene `level-ride`
1. `bevyrrowind/crates/mw_exterior_bevy/src/exterior.rs`, beside `WildlifePlugin`: `sf_mount_bevy::MountPlugin::<sf_physics_bevy::Physics>::default()`, after the action, interaction and tunables plugins.
2. `level/ride.rs` after the pattern of `level/wildlife.rs`: reads `levels/ride.mounts.toml` (which mount stands where, its colours), calls `sf_mount_bevy::spawn` on `OnEnter(WorldAlive)` after the level's `spawn`; the entities go with the world's root.
3. The record: `bevyrrowind/base/records/mounts.ron` with the verb `ride` ("Ride") and the def `mount/strider` (both are in `sf_mount_bevy/src/tests.rs`, `RECORDS`); the name `object-mount-strider` in `l10n/en/bevyrrowind.ftl`.
4. **Aiming at it** (without it the prompt never shows): `mw_player_bevy/src/lib.rs` `Aimable::actor_shapes` takes `AimBody` capsules: add one per `Mount::circles()`, handle `ScriptHandle(placement.0)`. `update_focus` then looks the placement up in
   `FocusBodies::of`, which only knows things with a physics body: give it a list of placements without one.
5. A gate like `mw_interaction_bevy/src/ladder.rs`: who carries or sits may not get on; a rider uses nothing else; the weapon goes away. The use key reaches the mount through `Command` (`ActionClass::Interact`): check that the game binds it there.
6. `wildlife.ron`, `wildlife.kit.ron`, the `level-wildlife` entry of `scenes.ron` and `wildlife_tests.rs` are the patterns: hills, a ditch 2 m wide, a cliff, a wall; `mounts.enabled` on the panel; `("sf_mount", sf_mount::settings::TUNABLES)` in `CATALOG` (`mw_devtools_bevy/src/perf/tunables.rs`); visual check RIDE-1.
7. Townspeople walk through a mount: add its circles to `BlockingBodies` as `sf_physics_bevy/src/body_block.rs` does. The player and fighters are blocked already.
8. The mount's place is not saved; a rider's save puts it beside the mount.

Then: the sitting pose with hands and feet by IK (the rider stands in the saddle now), leaning with the ground, whistle, people who ride (slices 3 to 6 of the spec).

A cloud session needs `apt-get install libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev` before the first build.

## Lines for others
- ROADMAP: `ride-seat` and `ride-steer` `[~]`: engine half built, scene next.
- `interaction-vehicles.md` section 8: mounts are in `mounts.md` now.
