# Handoff: mounts (lane `ride`, branch `claude/after-ride-seat`)

**For the owner:** `bevyrrowind scene level-ride`. Two plain block animals stand ahead of you. Walk to one, press Use at "Ride", push the stick, tap Sprint for a faster gait, Sneak for a slower one, Jump over the ditch; Use again gets you off. It must stop by itself before the ditch and at the edge of the grey block. Insert opens the panel with the switch "Mounts" (`mounts.enabled`: on in the scene, off in the game). The rider **stands** in the saddle: there is no sitting pose yet. Two questions still wait on `docs/reviews/sheet-mounts-2026-12-25.html`.
Spec: `superfargoth/docs/specs/mounts.md`. Check: RIDE-1 in `bevyrrowind/docs/visual-checks/interaction.md`. CI never ran.

## Works (headless, over the scene's real ground, record, texts, focus ray and interact key)
- On foot towards the mount, the prompt "Ride / Strider", up, no prompt while riding; it stops before the ditch, jumps it when asked, goes up the ramp, stands at the cliff's edge, the rider gets off beside it and on again.
- Written and compiled, without a test of their own: who carries, sits or climbs may not get on (with a reason on the screen); the weapon goes away.
- Mended on the way: a mount went down a steep bank in small steps, and sideways over an edge while turning.

## Nobody has seen or tried
The look, the camera on a mount, the real keys (the test writes the rider's stick, sprint and jump itself; only the use key goes the game's way), the cost. Every number is a guess.

## Next
1. The rider sits: an existing sitting clip, after the pattern of `mw_player_bevy/src/ladder_climb.rs`; hands and feet by IK (slice 3 of the spec).
2. A word on the screen when no side is free to get off (`RideStep::NoRoom` is only a message).
3. Townspeople walk through a mount: its circles into `BlockingBodies`, as `sf_physics_bevy/src/body_block.rs` does.
4. The mount's place is not saved; a rider's save puts it beside the mount.
5. A mod cannot change `mounts.toml` yet: `MountFile::shipped` reads the framework's folder, not `sf_vfs`.
6. Leaning with the ground, whistle, people who ride (slices 3 to 6).

One more mount in the scene: a `[[stands]]` in `bevyrrowind/base/levels/ride.mounts.toml`. One more kind: a `[[mount]]`, a def in `records/mounts.ron`, a name `object-mount-<kind>`.
`cargo hakari` and `cargo deny` did not run; `sf_mount` now depends on `sf_base`.

## Lines for others
- ROADMAP: `ride-seat` and `ride-steer` `[~]`: scene built, awaiting the owner.
- `interaction-vehicles.md` section 8: mounts are in `mounts.md` now.
