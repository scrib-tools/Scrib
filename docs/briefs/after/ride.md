# Handoff: mounts (lane `ride`, branch `claude/after-ride-seat`)

**For the owner:** `bevyrrowind scene level-ride`. Three plain block animals stand ahead of you; the big grey one is slow, turns wide and kneels to let you on. Get off, walk away and press H (on a pad hold D-pad left): the one you rode last comes and waits. Walk to one, press Use at "Ride", push the stick, tap Sprint for a faster gait, Sneak for a slower one, Jump over the ditch; Use again gets you off. It must stop by itself before the ditch and at the edge of the grey block. Insert opens the panel with the switch "Mounts" (`mounts.enabled`: on in the scene, off in the game). **New, only on the branch `claude/after-ride-seat`, after the last cut for `main`:** the rider sits, hands on the reins and feet in the stirrups; run `bevyrrowind bake` first, else the feet hang as on a chair. In `claude/after` it still stands. Your answer of 15:19 is built: option B, each kind its own speed, turning and way of getting on, a key and a pad button for the whistle.
Spec: `superfargoth/docs/specs/mounts.md`. Check: RIDE-1 in `bevyrrowind/docs/visual-checks/interaction.md`. CI never ran.

## Works (headless, over the scene's real ground, record, texts, focus ray and interact key)
- On foot towards the mount, the prompt "Ride / Strider", up, no prompt while riding; it stops before the ditch, jumps it when asked, goes up the ramp, stands at the cliff's edge, the rider gets off beside it and on again.
- Written and compiled, without a test of their own: who carries, sits or climbs may not get on (with a reason on the screen); the weapon goes away.
- Mended on the way: a mount went down a steep bank in small steps, and sideways over an edge while turning.

- Whistle: it comes from anywhere within `mounts.call_m`, stops beside its caller, stops at a ditch and says that it cannot come. A tap or a hold of the shared pad button.
- The player is told when there is no room to get off, no mount to call, or that it does not hear or cannot come.

## To confirm by the owner
All pad buttons are taken, so the whistle shares D-pad left with the next spell (tap: spell, hold: whistle), only while mounts are on. H stands in the key list of the game also while mounts are off.

## Nobody has seen or tried
The look, the camera on a mount, the real keys (the test writes the rider's stick, sprint and jump itself; only the use key goes the game's way), the cost. Every number is a guess.

## Next
1. Merge the sitting rider (`mw_player_bevy/src/ride_pose.rs`) into `claude/after`, after a bake on the laptop and a look: the clip is a chair's (`seat.chair.b48.loop`, no human rider clip exists), so
   see whether the legs go through the animal's sides and whether the hands turn right on the reins (they keep the clip's turn). First person was not looked at. The graph of all people got two more
   leg IK steps (`mw_humanoid.animgraph.ron`), skipped without a target. Only the player sits; other people have no riders yet.
2. The path along a navmesh was not tried: the tests have none, there it comes straight. No whistle sound.
3. Townspeople walk through a mount: its circles into `BlockingBodies`, as `sf_physics_bevy/src/body_block.rs` does.
4. The mount's place is not saved; a rider's save puts it beside the mount.
5. A mod cannot change `mounts.toml` yet: `MountFile::shipped` reads the framework's folder, not `sf_vfs`.
6. Leaning with the ground, following a road, people who ride.
7. `level-hosts-home` (`direction.md` 17:50): the host `mw_exterior_bevy/src/level/ride.rs` needs of `mw_*` only `PlayerBody` (`mw_game_core`) and `FocusBodies` (`mw_player_bevy`), and `super::file_text`.

One more mount in the scene: a `[[stands]]` in `bevyrrowind/base/levels/ride.mounts.toml`. One more kind: a `[[mount]]`, a def in `records/mounts.ron`, a name `object-mount-<kind>`.
`cargo hakari` and `cargo deny` did not run; `sf_mount_bevy` now also depends on `sf_nav`, `sf_nav_bevy`, `sf_controller_bevy`, `sf_ids`.
Tests of the sitting rider, 25 December 20:42: `sf_mount` and `mw_player_bevy` by name (hips, hands and feet reach on both kinds, bodies 0.9 to 1.1; off again; no clip), the shipped graphs in `mw_graphs`. Clippy: nothing
in its crates; two old findings in `sf_sky_bevy` (`night.rs`:143, `sun_glare.rs`:79) stop `-D warnings`, lane `minds` has them. Run at 21:47 on this branch, all
pass: `sf_mount_bevy` (7) and `level::ride` (3); the five design, tunables, content and wiki checks too. Not run: the real skeleton, CI.
Tests before it, 2026-12-25: all of the mount crates, controls and interaction; all of player and rpg before the last merges; of the level tests all pass but `level::human` (`all_walk_on_the_ground...`), which needs the Git LFS clips the cloud lacks.

## Lines for others
- ROADMAP: `ride-seat` and `ride-steer` `[~]`: scene built, awaiting the owner.
- `interaction-vehicles.md` section 8: mounts are in `mounts.md` now.
