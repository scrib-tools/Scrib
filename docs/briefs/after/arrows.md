# After version 1: arrows that stick (row `arrows`, lane combat)
Branch `claude/after-arrows`; it holds `claude/lane-combat` 00332bb22 (melee, pull request #10). CI never ran on it. All of it is off in the game (`mw.combat.ranged.enabled`).

## What works, headless
- **In walls and ground** (on `main` before): stays at its angle, can be taken, 64 at most.
- **In bodies** (`mw.combat.ranged.stick.bodies.enabled`, off; on in the scene): what a body took unguarded stays on the limb it struck, follows it in life and death, 8 a body and 128 in all.
  A quarter (`fProjectileThrownStoreChance` x `mw.combat.ranged.recover.body_mult`) can be searched from the dead, as worn as it was, never an enchanted one. Until death the pieces wait in the save beside the person's things.
  Engine: `sf_combat/src/lodge.rs`, `sf_combat_bevy/src/lodge.rs`. Game: `mw_rpg_bevy/src/shot_body.rs`. One more kind of projectile needs: a file (`impact: (body: (depth_m: ..))`).
- **Stone, clay, metal and glass turn them away**: they bounce, tumble and can be taken (`impact: (surfaces: {"stone": Bounce(..)})`; engine `sf_combat/src/stuck.rs` `Flung`).
  Only test levels name their surfaces so far. A bounce at 100 m/s that keeps all its speed went through a thin wall in a test; 60 m/s held.

- **In doors, crates and loose things** (`mw.combat.ranged.stick.movers.enabled`, off; on in the scene): it rides what it struck, body and drawn, and falls when that is
  gone. Its place is told from the tick of the hit, so a door that swings on while the model loads is no matter. Game: `mw_rpg_bevy/src/shot_stick.rs`; engine: `sf_physics_bevy/src/rides.rs` (`host_of`, `RideHost::ride`).
  In test levels loose objects and those with a hook are placements to physics now (`level.rs` `place`).

- **Sounds** of a release, a flight and an impact by surface: record `sf.audio.flight` (`base/records/flight_sounds.ron`), engine `sf_audio_bevy/src/flight.rs`, 12 loops at most (`audio.flight.max_loops`).
  The entries ship empty: real sound names need an install, so nothing is heard yet. One more needs: a file.

## How to try it
`bevyrrowind scene level-archery` (CB-26): F, hold and let go LMB at a person, then look at them walk, kill and search them. The switches are on the panel (Insert). Left of the near one: shoot the yellow gate, then open it; shoot the orange box, then walk into it. The wooden wall keeps an arrow, the stone one beside it turns it away.

## Nobody has seen
Any of it. Not tested either: a real save and load between hit and death; real travel; a real ragdoll with something in it (from the code it follows); a dodge; a shot too close to have a look yet; layers on real models.
`cargo hakari` is clean (2026-12-24, 17:50 UTC); `cargo deny` was not run: run it before a merge.
The player, when hit, shows no arrow: in first person one in the head would hang before the eye.

## Next
1. Not checked for riders: the take prompt on one that moved (a take by request works), lifts, a crate carried in the hand, a real door with its real body, a crate broken by a blow in play (removal is tested).
   A piece whose model is still loading hangs in the air where it struck until it is there; the thing may move away under it for those ticks.
2. A surface word for the real game's walls: section E of `docs/research/arrows-stick-and-sound-plan-2026-12-23.md`, slices 1 and 2. Without it nothing bounces there.
3. Sounds: fill `flight_sounds.ron` on an install, by ear. B4 (spells) waits for the magic spec; B5 (what the AI hears of a shot) is open.
   From the code: a loop is cut, not faded, and may click; it plays on in a pause; an arrow on a breakable will sound twice once `audio.impact.enabled` is on.

## Lines to add
CHANGELOG: Arrows, bolts and thrown weapons bounce off stone, clay, metal and glass where a level names them. Arrows, bolts and thrown weapons stay in the bodies they hit; some can be got back from the dead (`mw.combat.ranged.stick.bodies.enabled`, off). ROADMAP: C8b A5 built, not seen. Arrows, bolts and thrown weapons stay in doors and crates and go along with them (`mw.combat.ranged.stick.movers.enabled`, off).
CHANGELOG: Arrows, bolts and thrown weapons can sound as they leave, fly and strike, by surface, from a record file (empty as shipped).

Merges clean with main 01880ee3e.
