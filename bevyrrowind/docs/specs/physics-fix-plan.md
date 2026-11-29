# Physics fix plan (2026-10-26)

Owner, 2026-10-25: fix items moving on room entry, held-object vibration, falls through floors, falls on save load.
Bar: correct across Morrowind's bad assets, efficient, fast; port OpenMW freely. Inputs (read the section a slice
names, not the whole note): [diagnosis of our code](../research/physics-diagnosis-2026-10-25.md) (S1-S4, "Fix
slices", "Systemic gaps") and [OpenMW research](../research/openmw-physics-2026-10-25.md) (OpenMW 4e718b50, Jolt MR
!3919). Backend: rapier3d 0.36.1 (not avian; H4 text is stale).

## Root causes (high confidence, from code reading; each slice's red-first test confirms its own)

- **Collision readiness is blind to un-activated cells.** The scheduler activates placements under a time budget
  (`sf_physics_bevy/src/stream.rs:1208`); `collision_loading` and the item gate see only activated ones. Walkers
  check `covers(.., Level::Active)` (`walkers.rs:500-503`); the player and items don't.
- **New contacts wake sleepers** (rapier `narrow_phase/contacts.rs:363`), including a freshly inserted static: an
  item settles, its table arrives frames later, it wakes and moves (S1).
- **Save load / door arrival:** colliders are re-streamed at the fade cut, the player body is restored the same
  frame and falls during the hold; no gate, no recovery (S4; also a candidate for S3).
- **Fallback collision = render LOD1** (unlocked borders, up to 8 % radius error, sloppy pass drops triangles) for
  2,497 models / 97k placements; OpenMW uses every triangle (S3 class cause).
- **Held item drawn against last frame's camera** in player mode (camera rig runs after carry) (S2).

## What we copy from OpenMW (and what we don't)

- Port: gravity off until the area's static collision exists, skip the first simulation frame after load or
  teleport; two-stage ground find on arrival (shape trace, then ray, place at hit + small offset); interior void
  guard (lowest static AABB per interior, fall below it -> back to the arrival marker); NIF collision selection
  rules (last RootCollisionNode, empty one = no physical collision, skip MRK / editor markers, NC/NCC flags, Switch
  = first child, "Bounding Box" node = actors only); unstuck ladder if overlap recovery is needed.
- Adapt: OpenMW never simulates clutter. We keep physical items (owner's M4 goal) but make them **asleep until
  gameplay disturbs them**: a late static or an NPC capsule re-settles them instead of moving them.
- Skip: OpenMW's per-frame settings (units, 4005 u/s fall cap) unless a slice shows a need; we calibrate in metres.

## Slices (one deliverable + its test each; one physics lane, serial unless marked)

**Status 2026-10-26 (night):** 1-10 done and pushed (30f0d22, b4a12e4, 9ac6bd6, f8adc50, d81117c, be68d1b,
441128f, 750565e, a3e830d, dfb0699); owner check PH-11. Leftovers: drag slow-down only on the free camera
(`carry_feedback`); arrival spot over a hole loops with a warning; fade gate_max 1.5 s may show the frozen body
briefly; overlap deeper than step_up (0.45 m) not recovered; doorless link ends ignore `PlayerMode.paused`;
Balmora insert ms after slice 7 unmeasured (needs `--bench`). 11 waits for the owner.
**Status 2026-11-29 (physics fix pass, `wt/physics`):** 12 and 11 built (owner check PH-18); PH-H diagnosed (no cause
in code, below); holes: diagnosis and slice 13 proposal below.

1. **G1 collision-ready covers un-activated cells**: `stream.rs` `collision_loading` + `apply_inserts` item gate
   use `covers(ws, pos, margin, Level::Active)` + no pending static under the item; fix stale doc `stream.rs:224`.
2. **S4-a player arrival gate**: marker in `sf_action_bevy` that `move_bodies` skips, inserted on `TravelArrived`
   and on save restore, removed when G1 is clear around the feet; fade holds while set; two-stage ground find on
   release. Test: body restored before its floor exists does not fall.
3. **S4-b player safety net**: `last_ground` set on arrival; world `kill_height()`; interior void guard (OpenMW
   `Scene::playerMoved`). Test: body over a hole returns to the arrival spot.
4. **S1-a items asleep until disturbed**: per-body `undisturbed` flag in `sf_physics/src/world.rs`, re-settle on a
   wake caused only by fixed/undisturbed partners. Tests: late static does not wake placed items; a thrown ball
   still knocks the cup.
5. **S3-a cell collision census** (`mw_bake/examples/collision_report.rs`): names the Census Office floor model,
   its source (authored / fallback) and error. Diagnosis only. Can run beside 1-4 (bake side).
   **Result 2026-10-26:** no walkable hole in the office's baked collision (74 authored RootCollisionNode floor/wall
   modules, 9 LOD0 fallbacks, 52 NC-flagged decor; only unreachable tops and ceiling-height reversed winding). The
   owner's fall is most likely the runtime arrival/streaming path (fixed by slices 1-3); recheck with the owner.
   Tool: `SF_COLLISION_CELL="<cell>" cargo run --release -p mw_bake --example collision_report`.
6. **S3-n NIF collision rules parity** with OpenMW `bulletnifloader.cpp:110-326`: unit tests per rule in `mw_bake`
   / `mw_nif`, fix any rule we break. Bake side, after 5.
7. **S3-b fallback = full LOD0 triangles** (bump rules version so the bake re-runs); measure Balmora insert ms and
   memory (expect ~373k -> ~750k triangles, +9 MiB). Middle path if too costly: collision-only simplification,
   locked borders, no sloppy pass, ~1 cm error cap.
   **Result 2026-10-26:** full triangles shipped (`Source::AllGeometry`, rules version 3; `.glb` fallback LOD0).
   Whole install: fallback 326,579 -> 475,411 triangles (2,334 models), all collision 9.1 -> 10.8 MiB; Balmora
   (-3,-2) cell 19.0k -> 21.0k collision triangles. Insert ms not measured (needs the windowed bench).
8. **S2-a held item drawn after the camera rig** (`PhysicsSystems::HeldPoses` in PostUpdate after the rig).
9. **S2-b hand from the character's tick pose**, holder on the player body.
10. **S3-c sweep starting inside a floor recovers** (test first; overlap recovery only if red).
11. Owner decision first: **player physics capsule** (spec says every character has one; ours has none, so thrown
    items pass through the player and the carry exclusion is dead code).
12. **S1-b character capsules disturb only through their push pass** (diagnosis PH-D, 2026-11-28; ROADMAP 3.3 "props
    jump on room entry"; code read only, not reproduced in game). Cause: `PhysicsWorld::disturbs`
    (`sf_physics/src/world.rs:566-576`) counts any kinematic body faster than `STANDING` 0.05 m/s as gameplay, so
    `settle_quiet_wakes` (`:869-903`) releases the placed items it touches, and an infinite-mass kinematic then shoves
    them. On room entry every NPC capsule moves in its first ticks: movers wake from `Dormant` at the record feet
    (`mw_walkers_bevy/src/walkers.rs:531-547`), the capsule goes in after that tick (`sf_physics_bevy/src/character.rs:
    323-336`), then the ground find drops it onto the floor (owner report PH-13). A snap of only 0.83 mm per 60 Hz tick
    already passes 0.05 m/s. The capsule is inset 3 cm (`character.rs:10-11, 71`) precisely so it never shoves what the
    mover rests against, but `disturbs` lets it. The push pass is gameplay's real disturbance: it is capped at
    `push_force * dt`, horizontal, and goes through `apply_impulse`, which disturbs (`character.rs:134-183`), as UE
    CMC's push forces and Jolt `CharacterVirtual`'s max strength do. Not the cause: late statics (slice 4 re-settles
    them); body proxies (only while Delirium holds a body, `mw_delirium_bevy/src/lib.rs:738`); the player (no capsule,
    slice 11). Fix: `disturbs` returns false for `Layer::CHARACTER` kinematics. Other kinematics (door leaves, the
    carry hand, body proxies) keep the speed rule, and `STANDING` becomes a tunable. Test, red first: a placed item
    resting on a floor, a `BodyDesc::character` capsule inserted 5 cm into it, then moved down 1 cm per step for 5
    steps with no `push` call: the item stays within 1e-5 m of its pose and asleep. Today it moves. The existing
    `npc_capsule_overlap_does_not_launch_items` (`sf_physics/src/tests.rs:279`) walks its capsule by target alone. Its
    second half now also calls `w.push(..)` with the walk velocity, as `sf_physics_bevy::character::capsules` does, and
    still pushes the item more than 0.2 m. PH-13 (place actors on the ground on activation, OpenMW's arrival ground
    find) is a separate row and removes the drop itself.
    **Built 2026-11-29 (physics fix pass):** `disturbs` returns false for `Layer::CHARACTER` kinematics; the speed
    rule reads `PhysicsParams::standing_speed` (tunable `physics.kinematic.standing_mps`, 0.05, Guess, in the dev
    catalog). Red first: `settling_character_capsule_leaves_items_asleep` moved the item 0.65 mm, now < 1e-5 m, no
    `Woke`, asleep after; `npc_capsule_overlap_does_not_launch_items` walks with the push pass and still pushes.

## Slice 11 design: the player physics capsule (2026-11-29)

Owner 2026-11-29: the player collides with objects. Player-facing behaviour: falling, thrown and rolling bodies hit
the player and bounce off (no more passing through); walking into light clutter pushes it by the same capped push
NPCs use (a cup takes the player's speed, a 60 kg crate blocks the mover and yields to sustained pushing); entering a
room or standing still never shoves anything (slice 12); the item the player carries never collides with the player.

**Reuse check (CONTRIBUTING 0-3).** Bevy 0.20 has no physics or character controller (rendering, ECS and maths
only). Crates: rapier's `KinematicCharacterController` (`apply_impulse_to_dynamic_bodies`, a character mass) and
`bevy_tnua` (floating dynamic capsule) would each replace our batched `KinematicMover`, which physics.md
"Controller" keeps (root motion, ORCA, 150 characters in 0.1 ms); nothing to adopt for the capsule itself, which is
one rapier kinematic body our NPC path already builds. Ours: the NPC path (`sf_physics_bevy/src/character.rs`
`capsules`), opened to any host-fed character. **Industry:** UE `CharacterMovementComponent`: the character's
`UCapsuleComponent` is a kinematic collider simulated bodies hit; CMC pushes what it walks into with
`PushForceFactor` / `TouchForceFactor` (`bEnablePhysicsInteraction`), never by the capsule's own contact; carried
objects are kept off the holder by per-actor ignores (`MoveIgnoreActors`) or channel responses. Jolt
`CharacterVirtual`: a virtual character plus an optional **inner body** (`mInnerBodyShape`, kinematic, follows the
character after each update) so other bodies collide with it; pushes bounded by `mMaxStrength`; contacts filtered
per pair (`CharacterContactListener`, group filters). OpenMW: every actor, the player included, has a Bullet
collision object (box or cylinder from the "Bounding Box" node or the actor's half extents); projectiles hit it;
no simulated clutter, so no push. Ours matches Jolt's inner body exactly; push = CMC/Jolt capped force.

**Design.**
- **One character path.** `sf_physics_bevy::character` gets a public component `CharacterCapsule { feet, lead,
  shape, intent }` (feet after the tick, this tick's motion to lead by, mover radius/height, intended velocity). The
  `capsules` system (now in `PhysicsSystems::Capsules`, `FixedUpdate`, after the movers) treats each entity with one
  exactly like a `Mover`: same `Capsules` map, inset capsule (`BodyDesc::character`), target led by one tick, push
  pass, `ImpactOnCharacter`, removal when the component goes or the worldspace changes. The framework never names
  the player: the game's adapter (`mw_walkers_bevy::physics`, beside `action_bases`) writes it for every
  `ActionBody` (the player, training dummies, later remote players) after `ActionSystems::Move`, from the body's tick
  poses and its command's intent; a `NoClip` body has none (a ghost). An `AwaitingGround` body keeps a standing
  capsule (no lead, no push).
- **Push rule (slice 12).** The capsule never disturbs by contact; only its push pass (`PhysicsWorld::push`,
  `min(m dv, push_force dt)`, horizontal, 400 N) wakes what the player walks into. Its own mover never sees it
  (`GROUND_LAYERS` has no `CHARACTER`).
- **Holder exclusion.** A `Holder` whose entity has a capsule gets `Carrier::holder_body` = that capsule, set each
  tick after `Capsules` (`Carrier::set_holder_body`: an active grab moves its pair exclusion to the new id). The
  carried body is excluded from its holder's capsule per pair (physics.md "Carry and throw"). On a drop or throw the
  pair stays excluded until the body no longer overlaps the holder's capsule, then collides again (a body dropped at
  the feet is not shoved out by an infinite-mass kinematic; a thrown one never hits its thrower on the way out).
- **Thrown at the player.** The solver contact deflects the body; first contact reports `Hit` on the capsule and an
  `ImpactOnCharacter` for the player's entity. A player hit reaction is gameplay (later); the walkers' knockdown only
  takes NPC bodies.
- Defaults: the NPCs' (`PushParams`: 400 N, 4 cm reach, 3 cm inset; impact 1 N s). No new tunable.

**As built 2026-11-29:** `sf_physics_bevy::CharacterCapsule` + `PhysicsSystems::Capsules` + `holder_bodies`
(`character.rs`); `Carrier::set_holder_body` / `clearing` and `PhysicsWorld::bodies_overlap` (`sf_physics`); game
feed `mw_walkers_bevy::physics::action_capsules`. Tests: `sf_physics_bevy` `capsule_tests` (thrown ball stops at
the capsule + impact; walking push moves a 0.5 kg item, every push <= 400 N x dt; held item inside the holder's
capsule untouched, dropped one stays excluded until clear), `mw_walkers_bevy` `action_bodies_get_the_movers_capsule`.

## PH-H: "carrying pushes the capsule through the floor" (diagnosis 2026-11-29, code read, slice 11 in place)

No code path lets a carried item move the player. The carried body is `HELD`: the movers' ground and wall casts see
`GROUND_LAYERS` (static, terrain, prop), never `HELD` or `CHARACTER`; the camera's collision reads the same probe;
the player's capsule is kinematic (the solver cannot push it) and pair-excluded from what it holds; the hand is a
collision-free kinematic body. Before slice 11 the player had no capsule at all. Leading hypothesis (not reproduced):
**grabbing what you stand on**. A crate or sack (`PROP`) under the feet is the mover's ground; the grab turns it
`HELD`, the ground vanishes and the player drops into the floor space it held, while the hand lifts it through the
player (now: through the player's own capsule, excluded). The pick ray can hit it when looking down. Industry:
Half-Life 2's grab lets go of an object the player stands on (Source player pickup, against "prop flying").
Proposed fix slice (after the owner's answer): `Carrier` refuses or drops the body the holder's mover is grounded on
(`grounded.body`, fed with `CharacterCapsule`). A second, render-only candidate: looking down fast while carrying,
the item is drawn in holder space against the frame's view and can dip under the floor for a frame before the
tick catches up. Owner question kept (below), asked in PH-18.

## Holes in the world (diagnosis 2026-11-29; slice 13 proposal)

Slice 5's census (Census Office) found no walkable hole in the *baked* collision, so a hole the player meets is one
of these runtime or content classes (code read 2026-11-29 plus one headless probe):

1. **Static dropped without a shape, silently.** `sf_physics_bevy/src/stream.rs` `apply_inserts`: a placement whose
   shape load returns `None` (no `collision.cook` in the profile manifest for that model, a failed cook, bytes that
   don't decode, or a mesh parry rejects in `StaticShape::new`) is removed from the queue with no log or counter. The
   census bakes its own products, so it would not see a manifest that lacks one at runtime.
2. **Streaming while walking.** Only arrival (slices 1-3) and walkers (`covers(.., Level::Active)`) wait for
   collision; a player walking or running into an active cell whose statics are still queued (0.5 ms insert budget)
   can step where nothing is inserted yet. The arrival gate checks the feet's surroundings only, so a large interior's
   far side can still be inserting for a moment. Mostly exteriors.
3. **Authored collision that doesn't cover the visible floor** (`RootCollisionNode` content): the census's floor-gap
   column measures it per cell; OpenMW has the same hole (vanilla behaviour), so it is a content fix or a bake rule.
4. **Back-faced triangles are one-sided for bodies.** `MeshShape` uses `TriMeshFlags::ORIENTED` (`sf_physics/src/
   shape.rs:20`). Headless probe 2026-11-29: a 0.1 m box dropped on a floor quad wound downward falls through (0.5
   -> -8.5 m in 1.4 s, then the kill-height recovery), wound upward it rests at 0.1 m; ray, sphere and capsule casts
   hit both windings, so the **player** stands on it but **items, corpses and thrown things** fall through reversed
   floors and shelves. The census lists reversed winding (office: ceiling height only).
5. **Terrain chunks wait for every height sample** (`stream.rs` `missing == 0`): a chunk over partly resident heights
   is skipped, so bodies fall through there; the player's ground is the analytic `TerrainProbe` and is not affected.
6. **Scaled statics wait for their scaled copy** (built off-thread): a short window with no collision at that spot.
7. **Mover leftovers** (slice 10): an overlap deeper than `step_up` (0.45 m) is not recovered.

**What the owner should report** at a hole: the F1 overlay coordinates and the cell; whether the player or an item
fell; right after arrival or load, or after walking a while; repeatable after a reload or not; and whether `G`
(collider wireframes, debug build) draws collision at the spot (none: classes 1-2, 6; drawn but fell: 3-4, 7).

**Slice 13 proposal (S3-d, runtime collision completeness; owner go needed):** (a) a `physics/statics_without_shape`
counter and one log line per model whose placement got no shape (class 1); (b) a headless real-install test over the
office and a few Seyda Neen and Balmora interiors: the game's shape source answers every `MOVER_SOLID` placement
whose bake source is not `None` (class 1), and the census floor gap stays under 5 cm on walkable floors (class 3);
(c) count reversed-winding floor-facing triangles per cell in the census (class 4) and decide orientation per model
at bake (flip, or build that model two-sided) from the numbers; (d) only if (a)-(c) are clean on the owner's spots:
the player's streaming gate while walking (class 2), as the walkers' `covers` check.

Tests follow the look-and-feel rule: sanity asserts (doesn't fall through, comes to rest, no NaN); tuned numbers are
printed `#[ignore = "measurement"]` tests. Owner checks after 1-4 land: PH-4 carry, SV-1 load, a room entry with
clutter (Census Office), and the floor hole once 5-7 land.

## Open owner questions

- S2 "carrying pushes the capsule through the floor": first or third person, did the view sink or the drawn
  capsule, and were you standing on what you picked up? (Diagnosis "PH-H" above; asked in PH-18.)
- Exact spot of the Census Office hole (F1 overlay coordinates) if the census doesn't find it.
- Slice 11: give the player a physics capsule now or in Phase 3? **Answered 2026-11-29: now** (owner: the player must
  collide with objects). Built by the physics fix pass, with slice 12 and the held-object fix.
- Holes in the world (owner 2026-11-29: "there are also holes in the world"), after slices 5-7: still seen; places
  to collect, then the S3 collision census over them.
