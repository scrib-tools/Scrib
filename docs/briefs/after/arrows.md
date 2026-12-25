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
**2026-12-25, 08:30 (Bangkok):** `main` 238dcb31e (batch 18) is merged in (bf654c86d). Green after it, on Linux: the shot tests of `mw_rpg_bevy` (90), all of `sf_combat`, `sf_combat_bevy`, `sf_audio_bevy`; clippy on `sf_shots_bevy`, `sf_combat`, `mw_combat`, `mw_rpg_bevy`. Not run: `cargo deny`, `cargo hakari`, CI. Combat's part of the interface pass is in `claude/ui`.
**Merge again** once the pass is in `main`. Trial against `claude/ui` 8a62d90b1: 4 conflicts, `docs/ledger/combat-feel.md`, `docs/wiki/engine/audio.md`, `sf_audio/src/lib.rs`, `sf_combat/src/lib.rs`.
1. **The shot host**: steps 1 to 4 of 5 are done (`c3ddb5bd1`): launch, landing, delivery and the arrow in the hand are in `superfargoth/crates/sf_shots_bevy`; the game answers in `mw_rpg_bevy/src/shot_items.rs` and `shot.rs` `shoot`.
   **Step 5 next, not begun** (read for it 2026-12-25; a proposal, not tried): a creature of the sample that throws at the player.
   - Files only: a `sf.combat.projectile` record, a sheet in `combat/` (`draw` and `loose` as in the game's `movesets/thrown.ron`, a hit with `source: Shot`), a table in
     `tactics/` (`token: Some(Ranged), band: ..`), its slots, a `sample.creature`, a level with it, `combat.ranged.enabled` on in the sample's `tunables.ron`.
   - One field on `Fight` (`fight.rs`): which item it throws and how many it has. The item is a `sample.item`, so the player picks it up as any other.
   - A new `src/shots.rs`: the sample's `ShotItems` over `Items`, `Belongings`, `Laid`, `WorldOverlay` (`items::lay` already draws what the overlay holds; `show` has nothing to do), a
     `Launcher` on who has something left (as `write_launchers` in `mw_rpg_bevy/src/shot.rs`), `SfShotsPlugin`, `SfProjectilePlugin::<Physics>`.
   - To solve: the reach of a thing comes from `PhysicsBodySource` by a path, and the sample's items are shapes without a file; the look comes from a model file, else a stick
     (a stand-in of any shape is missing in `look.rs`); the sample has no `WorldspaceRegistry`, without which no look is drawn at all.
   - The registration of `sf.combat.projectile` in the sample's `Kinds` (`content.rs`). Tests: it hits; a miss lies there and is picked up; one more thrower needs a file; the switch off.
   - The sample changes on `claude/after-hosts`, `after-sample`, `after-water-host` too: keep to files of your own. Then row `hit-host` of `NEXT.md`, on this branch.
   `sf_shots_bevy` has no tests of its own until then, the game's cover it. "As built, step 4", section F of `docs/research/arrows-stick-and-sound-plan-2026-12-23.md`.
   The test that failed at times counted from one frame too late; repaired (20 of 120 runs failed before, 0 of 120 after), no gap in the game.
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

