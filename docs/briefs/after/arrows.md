# After version 1: arrows that stick (row `arrows`, lane combat)
Branch `claude/after-arrows`; it holds `claude/lane-combat` 00332bb22 (melee, pull request #10). CI never ran on it. All of it is off in the game (`mw.combat.ranged.enabled`).

## What works, headless
- **In walls and ground** (on `main` before): stays at its angle, can be taken, 64 at most.
- **In bodies** (`mw.combat.ranged.stick.bodies.enabled`, off; on in the scene): what a body took unguarded stays on the limb it struck, follows it in life and death, 8 a body and 128 in all.
  A quarter (`fProjectileThrownStoreChance` x `mw.combat.ranged.recover.body_mult`) can be searched from the dead, as worn as it was, never an enchanted one. Until death the pieces wait in the save beside the person's things.
  Engine: `sf_combat/src/lodge.rs`, `sf_combat_bevy/src/lodge.rs`. Game: `mw_rpg_bevy/src/shot_body.rs`. One more kind of projectile needs: a file (`impact: (body: (depth_m: ..))`).

## How to try it
`bevyrrowind scene level-archery` (CB-26): F, hold and let go LMB at a person, then look at them walk, kill and search them. The switch is on the panel (Insert).

## Nobody has seen
Any of it. Not tested either: a real save and load between hit and death; real travel; a real ragdoll with something in it (from the code it follows); a dodge; a shot too close to have a look yet; layers on real models.
`cargo hakari` and `cargo deny` were not run (`mw_rpg_bevy` has `sf_anim` as a new dev-dependency): run both before a merge.
The player, when hit, shows no arrow: in first person one in the head would hang before the eye.

## Next
1. At work since 2026-12-24 19:30: stone turns them away (a bounce in the projectile's record).
2. Doors and loose things: an arrow falls off them today; it should move with them.
3. Sounds, B2 to B5 of `docs/research/arrows-stick-and-sound-plan-2026-12-23.md`.

## Lines to add
CHANGELOG: Arrows, bolts and thrown weapons stay in the bodies they hit; some can be got back from the dead (`mw.combat.ranged.stick.bodies.enabled`, off). ROADMAP: C8b A5 built, not seen.
