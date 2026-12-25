# After version 1: arrows that stick (row `arrows`, lane combat)
Branch `claude/after-arrows`; it holds `claude/lane-combat` 00332bb22 (melee, pull request #10). CI never ran on it. All of it is off in the game (`combat.ranged.enabled`).

## What works, headless
- **In walls and ground** (on `main` before): stays at its angle, can be taken, 64 at most.
- **In bodies** (`combat.ranged.stick.bodies.enabled`, off; on in the scene): what a body took unguarded stays on the limb it struck, follows it in life and death, 8 a body and 128 in all.
  A quarter (`fProjectileThrownStoreChance` x `mw.combat.ranged.recover.body_mult`) can be searched from the dead, as worn as it was, never an enchanted one. Until death the pieces wait in the save beside the person's things.
  Engine: `sf_combat/src/lodge.rs`, `sf_combat_bevy/src/lodge.rs`. Host: `sf_shots_bevy/src/body.rs`; the share got back: `mw_rpg_bevy/src/shot_body.rs`. One more kind of projectile needs: a file (`impact: (body: (depth_m: ..))`).
- **Stone, clay, metal and glass turn them away**: they bounce, tumble and can be taken (`impact: (surfaces: {"stone": Bounce(..)})`; engine `sf_combat/src/stuck.rs` `Flung`).
  Walls of real models have a surface by their textures' names (`texture_surfaces.ron`, 10 words, unchecked). On an install: bake, read the unnamed triangles it prints, fix the words, then shoot at a stone and a wooden wall. A bounce at 100 m/s that keeps all its speed went through a thin wall in a test; 60 m/s held.

- **In doors, crates and loose things** (`combat.ranged.stick.movers.enabled`, off; on in the scene): it rides what it struck, body and drawn, and falls when that is
  gone. Its place is told from the tick of the hit, so a door that swings on while the model loads is no matter. `sf_shots_bevy/src/stick.rs`; `sf_physics_bevy/src/rides.rs` (`host_of`, `RideHost::ride`).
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
**2026-12-25, 11:45 (Bangkok): in `claude/after`** (its line in `moves.md`). Conflicts with hosts, fight host, people host, cloth, haze, level edit, trees and upscaler cleared.
A level's loose thing is now named by its worldspace and number (`sf_level_bevy` `prop_id`), so that one placed alone from the console keeps what sticks in it.
The sample obeys `combat.npc.aim.*` and `combat.npc.tokens.ranged` again (`fight.rs` `obeyed`): it has a thrower.
Run on a6bba0e20, Linux, green: whole `sf_sample` (160), `sf_ai_bevy` (248), `sf_combat` (138 + 113 + 8), `sf_combat_bevy` (111), `sf_audio` (59), `sf_audio_bevy` (47), `sf_level_bevy` (9), `sf_level_edit_bevy` (6), `mw_mods` (27), `mw_player_bevy` (321);
named: `mw_rpg_bevy` shots, archers, bolts (120), `mw_walkers_bevy` fights and sight (36), `mw_exterior_bevy` archery and sparring (33). The sample's test that was red here is green. The weather came in after that run: only linted.
Not run: the rest of those three crates, `cargo hakari`, `cargo deny`, CI.
1. **The shot host is done**, all five steps. `cargo run -p sf_sample fling`: a creature throws at you; what misses lies there, E picks it up. All files (`combat/`, `tactics/`, `levels/fling.ron`, its records); `src/shots.rs` is the sample's answer to the engine.
   Nobody has seen it. Not tested there: bounces, a hit on something that moves, shots in bodies, the cap. About half its throws miss at 8 m (`skill: 0.3`). Thrown into a void, a thing rests at the kill height.
   **Next: row `hit-host`**, on `claude/after`. The engine crate is written and **never compiled**: `hit-host-draft/sf_blows_bevy/`. Move it to `superfargoth/crates/`, then:
   a. root `Cargo.toml` `[workspace.dependencies]`, `cargo hakari generate && cargo hakari manage-deps`.
   b. The game: `mw_player_bevy` loses `blow_sounds.rs`, `surface_fx.rs`, and of `hit_feel.rs` `HitSystems`, `wake_on_hits`, `HitsShow`, `add_switch`, `load_rows`, `show_hits`. It keeps the materials, `HitFeelRecords`, `held_word`, and answers `WeaponWords` with it
      (`Param` = `HitFeelRecords`, `Option<LiveRecords>`, `Dressed`, `HeldProps`). A small system in `First` puts changed `LiveRecords` into `BlowRecords`. Tests: only paths change (`tests_idle.rs` names `show_hits::<..>`).
   c. `combat.sound.*` follow by themselves since `sf_combat_bevy/src/tuning.rs`: nothing to do, against what `hit-host-draft.md` says.
   d. Then slice 2, the sample: `hit-host-draft.md`.
   A value saved under an old name `mw.combat.ranged.*` is refused, there is no "renamed from" (from the spec, not tried).
2. A noise nobody can place makes nobody walk to it: `Distraction` (`ai.md` "Perception") is filled and never read by `react` (`mw_walkers_bevy/src/reaction.rs`), for thrown cups as for arrows. Build that first, off in the game.
   Then flights that make noise: loudness by surface as a field of `sf.combat.projectile`, module beside `sf_ai_bevy/src/hearing.rs`; the release names its shooter, a wall hit has no source.
   For the owner: do peaceful people walk to a noise, or only those on watch? Is a bow (10 m) quieter than running (12 m)?
3. Sounds: fill `flight_sounds.ron` on an install, by ear. A loop is cut, not faded, and may click; it plays on in a pause; an arrow on a breakable will sound twice once `audio.impact.enabled` is on (from the code).
4. Not checked for riders: the take prompt on one that moved, lifts, a crate carried in the hand, a real door with its real body, a crate broken by a blow in play.
5. Still without a surface: terrain, shelves (`support.cook`), library rocks.

## Lines to add
CHANGELOG: Arrows, bolts and thrown weapons bounce off stone, clay, metal and glass where a level names them. Arrows, bolts and thrown weapons stay in the bodies they hit; some can be got back from the dead (`combat.ranged.stick.bodies.enabled`, off). ROADMAP: C8b A5 built, not seen. Arrows, bolts and thrown weapons stay in doors and crates and go along with them (`combat.ranged.stick.movers.enabled`, off).
CHANGELOG: Arrows, bolts and thrown weapons can sound as they leave, fly and strike, by surface, from a record file (empty as shipped).

The bake keeps the texture names of collision triangles and prints how many have none. Fixed: a thrown ball or arrow read the surface of the wrong triangle of a mesh.

Shots: what is seen of a flight and what it leaves moved into the engine (`sf_shots_bevy`); its tunables are `combat.ranged.*`.

