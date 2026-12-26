# Physics, collision, items, ragdolls

## What it does

One rapier3d rigid-body world per worldspace behind our own API (rapier types never leave `sf_physics`), stepped at 60 Hz
in `FixedUpdate`. Static collision comes from baked NIF collision meshes and terrain heightfield chunks; placed items
are baked body shapes that sleep until touched; characters are kinematic capsules plus optional per-bone proxies. Ragdolls:
a cooked limp/powered Rapier ragdoll for beasts and creatures, and the optional Delirium active ragdoll for human NPCs.

## How it works

**World** (`superfargoth/crates/sf_physics/src/world.rs:151` `PhysicsWorld`): bodies (`BodyDesc` `body.rs`, `insert` `:275`,
`item`/`held` constructors `body.rs:90,96`), `Layer` bitset (`layer.rs`: static, terrain, prop, debris, ragdoll,
character, projectile, `BODY_PROXY`), interpolated poses (`pose_at` `:444`), events, joints with implicit PD drives
(`joint.rs`), floating origin by whole-cell `rebase`. `PhysicsProbe` answers the controller's ground queries. Carrying:
`carry.rs` (hands as kinematic targets).

**Bevy glue** (`sf_physics_bevy/src/lib.rs`): `PhysicsPlugin` steps the active worldspace's world at `PhysicsParams::hz` (the one rate: `Time<Fixed>` and the body `dt()` = 1/hz both come from it, IN11c2f)
(`:74`), capped by `max_steps_per_frame` (time dilates beyond it). `PhysicsFocus` (the streaming anchor) drives rebases.
`PhysicsBody` entities get interpolated pose written back. Streaming (`stream.rs`): `PhysicsHook` wraps placement
spawners, Active cells queue `Fixed` colliders (one shared mesh per model, built on the task pool) under
`insert_budget_ms` (the game hooks statics, doors, items, containers and, since 2026-11-26, activators: `mw_walkers_bevy/src/physics.rs` `hook`); terrain chunks 64 m at 0.5 m follow the active cells; an item gate waits for the floor.
Characters: `character.rs` (every `Mover`, plus any entity whose host feeds a `CharacterCapsule` after its move, before
`PhysicsSystems::Capsules`: the game feeds every non-no-clip `ActionBody`, the player included,
`mw_walkers_bevy/src/physics.rs` `action_capsules`, fix plan slice 11; a `Holder`'s own body is its capsule, so what
it carries, and what it dropped until it clears it, never touches it; order since IN11b, `:104`: `PhysicsSystems::Step` before `ControllerSystems::Drive`, the
game also before `ActionSystems::Sample`, as UE/Jolt tick the base first; `base_velocities` / `refresh_base_velocity`
re-read the ground body's point velocity after the step; capsules target the feet plus the tick's mover motion;
`TickView` written after the movers; `CharacterFellOut`, safety net). Crush (IN11c2c2): a squeeze past `move.crush.depth_m` gives one `CharacterCrushed` per episode (movers automatic; action-body hosts call `sf_physics_bevy::crushed`); the static world never overlaps the character, the deck may. Lifts into ceilings (IN11c2c1): the ride's vertical part and the snap onto a moving base are swept up (`headroom`, `sf_controller/src/mover.rs:755`), stopping at the skin. Riding (IN11c2b): `refresh_base_motion` (`character.rs:126`) turns the base's pose change since the ground cast (`GroundHit::base_pose`) into the tick's twist, so a dropped physics step rides nothing and a doubled one rides both. Moving contacts (IN11c2a): `PhysicsProbe::contacts`
(`sf_physics/src/probe.rs:272`) finds awake kinematic bodies near each capsule (broad phase grown by this step's reach),
relative shape cast from `c + v·dt` back along -v for the entry face and separation; dynamic bodies never push (the
solver and `PhysicsEvent::Hit` own them). Overlap (IN33b1a): `body_overlaps_at(id, pose, layers)`
(`probe.rs:46`) asks whether a body placed at another pose would overlap a body in `layers` (shape intersection per
collider; a mesh tests its triangles, not its volume); `body_gap_at` (`probe.rs:64`) measures the distance instead: the swing
door's hold test, as the capsule body is 3 cm thinner than its mover; a Kinematic +
Mesh body pushes capsules through `contacts` like a box. `KinematicPlacements` (`sf_physics_bevy/src/stream.rs`,
IN33b1b): a streamed static listed there before its body drains in is inserted Kinematic (door leaves, lifts); read at
drain time only, the owner removes its entry. Body kind switches for furniture (`world.rs`): `set_fixed_kinematic`
(IN6a, a use slides it) and `set_fixed_dynamic` (IN6b: Fixed -> Dynamic on the mesh's convex hull with a given mass or
the insert path's `simulated_mass`, and back with the mesh restored; the owner moves it to `Layer::PROP`, a static
layer meets no static). Proxies: `proxies.rs`. Carry: `carry.rs`.

**Collision from NIF** (`mw_bake/src/collision.rs:1-30`, `collision.cook`): OpenMW `bulletnifloader.cpp` rules (commit
4e718b50): skinned models none; `NC` markers; non-empty `RootCollisionNode` subtree; models `mesh.cook` skips and
markers use the rest-pose geometry; everything else all NIF triangles (not the render LOD). `.glb` derives from LOD0.
`StaticProbe` reads the products. Beside each mesh lies `collision.surface` (`sf_controller/src/surface_sheet.rs` `SurfaceSheet`): its textures'
file stems and one place in them per triangle, after weld and dedupe; a mod's `.sfcol` takes a `.sfsheet`, else it is unnamed where the counts differ. The bake
prints the unnamed triangles by origin (`mw_bake/src/collision.rs` `report`). In play the
shape source gives each name its surface word (`mw_walkers_bevy/src/texture_surfaces.rs`, records `sf.surface.texture`,
`sf_controller/src/surface_table.rs` `SurfaceTable`): one shared number per texture name, which a cast or a contact reads through
`TriangleSurfaces` and a saved file rewrites, so no shape is rebuilt. No sheet, a damaged or an unfitting one: all `default`; so are
`support.cook` meshes, rocks and capsule casts. Generated library rocks (`rockgen/<class>/<index>`) have no cook: the game's shape
source answers them with the variant's convex hull (`mw_walkers_bevy/src/physics_rocks.rs`, RG-P5b). A scaled static
uses a scaled copy of its model's mesh (`MeshShape`, `sf_physics/src/shape.rs`), built off-thread and cached while a
body holds it: `PhysicsWorld::remove` releases it (`release_scale`), so the cache is bounded by the live bodies.

**Items** (`mw_bake/src/body.rs`, `mw_physics/src/lib.rs`): `body.cook` fits per model (`sf_physics/src/cook.rs`: authored
hulls, then a covering primitive, one hull, else V-HACD: `decompose`, resolution 32, at most 8 pieces, none dropped; parry
returns up to twice the hulls asked for, so it is asked for half), `items.check` settles placed items, one after the other, lowest
first (`steps.rs` `settle`; the pages of a bake share the statics' shapes, `CheckShapes`, equal items of a page their hulls). Which placements are items
and mass (`item_mass` from weight): `mw_physics`. Items insert asleep and stay put until disturbed (`undisturbed` flag,
`world.rs`; `disturbs`: a gameplay-touched dynamic body, or a kinematic one faster than `PhysicsParams::standing_speed`;
never a character capsule, which disturbs only through its capped push pass, fix plan slice 12); one whose overlay `physics` blob says it left awake (`ItemMotion`, `sf_physics_bevy/src/stream.rs`) goes
back in awake with its velocities, never held (a spill, a throw across a cell edge). The blob `physics.small` (`SMALL_STATE_OWNER`) puts an item on
`DEBRIS` whatever its size (an arrow that was shot): feet and flights pass it, the focus ray finds it. Cloth rules: `mw_physics/src/cloth.rs`.

**Stumble** (stumble.md; off, `body.stumble.enabled`): a push on a `Mover` is asked of `sf_controller/src/balance.rs` (stands, steps, falls, from
the push, the body's height and the slope); host `sf_physics_bevy/src/stumble.rs` (`Shove` in, `LostBalance` out, the driver's intent put aside per
tick). The game asks in `mw_walkers_bevy/src/physics.rs` `knockdown`: a push the feet take reaches neither Delirium nor the ragdoll.

**Brush** (brush.md; off, `body.brush.enabled`): two bodies whose outlines touch push each other by the speed they met at
(`sf_controller/src/brush.rs`). Host `sf_physics_bevy/src/brush.rs` after both kinds moved: `Brushed` for each of the two (the trunk,
`mw_walkers_bevy/src/brushed.rs`), `Shove` for a mover's feet, once per touch; `Rooted` (a slot has the body) keeps its feet.
An `ActionBody` (the player) takes a share as speed (`body.brush.steered`); whom the player runs into says `bark.hit` (`brushed.rs` `complain`).

**Ragdolls**: `sf_ragdoll` cooks `RagdollDef` (`cook.rs`, `mw_bake/src/ragdoll.rs`: humanoids 75 kg), `RagdollInstance`
(`instance.rs`), powered stable-PD drives (`powered.rs`), reaction machine (`react.rs`). Runtime `sf_physics_bevy/src/ragdoll.rs`;
the time down and the way up (`sf_ragdoll/src/rise.rs`, `sf_physics_bevy/src/knockdown.rs`, ways read from the graph by
`sf_anim_graph/src/exits.rs`; `body.down.enabled`, off; Delirium takes the time too, for walkers);
walkers route deaths and hits through the `RagdollTakeover` hook (`mw_walkers_bevy/src/physics.rs:331`).
**Delirium** (`mw_delirium`, `mw_delirium_bevy`, GPL-3.0-only): builds a character from `Bip01` (`character_from_skeleton`),
`Takeover` (`takeover.rs:176`) from the animated pose, hit pushes with the balancer on (>= 10 N s; forced fall >= 100 N s),
deaths terminal and frozen, per-part proxies; hand-back to the animator as `PhysicsPose`. Step in `FixedUpdate`
(`mw_delirium_bevy/src/lib.rs:119`). It takes walkers (their `Mover` held) and, since BG-168, action characters (the player,
dummies, combat's NPC fighters): combat's knockdowns and deaths ask the hook `placed` (`mw_player_bevy/src/takeover.rs`), the
`ActionBody` gets `sf_action_bevy::PhysicsHeld` (capsule frozen) and at the hand-back is teleported under the body
(`placement`, `place_action`); combat plays the get-up (`Knockout@tail` only, no `knocked_out` flag). A fighter's death is
left to Delirium (`npc_fighters::bury` marks `Dead`, no limp ragdoll); a killing blow on a fighter that refilled is a
knockdown. **Physics tint provider** (AN40b, `mw_delirium_bevy/src/tint.rs`, core `mw_delirium/src/tint.rs`): Delirium's
partial ragdoll (`vendor/delirium/src/partial.rs`, `Mode::Legs`: legs and pelvis keyframed on the clip, upper body held at
Delirium's 14 (`STUMBLE_HOLD`; only non-`Stagger` kinds dip it) and pushed by blows) on human bodies except the player's (`TintCapable`); agents come from a
pool of `anim.tint.cap` per skeleton built on `AsyncComputeTaskPool` (5.75 ms each; a start re-poses one in 4 us), run at
the authored size in the root's sim frame (unscaled model pose, root motion included), stepped one task each on
`ComputeTaskPool` (one inline); a break (`Partial::hit` at `HARD_HIT` 50 N s, or the head drifting off the clip; every body,
action characters too since 2026-12-03) is promoted to a takeover carrying the last blow as a melee hit (`Takeover::melee`:
Delirium's flinch task, `MELEE` set, 70 %, else its balance task; stand-in task settings `mw_delirium/data/taskparams-own.txt`).
Takeovers write `TakeoverStarted` and `PhysicsBodies.takeovers` counts them for the cap. Every landed, unguarded combat blow
on a fighter asks for a `Stagger` with the rules' push (`HitLanded::push`, formula `mw_combat/src/push.rs`: base x mv x weapon x
Strength/skill / footing from Agility and stamina; `mw.tint.hit.scale` 0 = off), `mw_player_bevy/src/hit_tint.rs`
(spec `bevyrrowind/docs/specs/delirium-reactions.md`; reachability: `mw_delirium_bevy/tests/tint_hit.rs`). Every takeover and tint agent starts on its own flat floor of 1 m
squares, 8 m each way (`mw_delirium/src/sim.rs` `FLOOR_HALF_M`; 50 m cost 5.7 ms per start, now 0.2; AN40c), then (D4,
`mw_delirium_bevy/src/ground.rs`, core `mw_delirium/src/ground.rs`) adopts a collision world built off the frame from the static
triangles around its pelvis (`PhysicsWorld::static_triangles`, `sf_physics/src/near.rs`: fixed `Layer::WORLD` bodies in a box, 3 m
each way and up/down), asked again once the pelvis is half a patch away; on it a takeover's floor is the ground under the pelvis.

**Riders:** an item can ride another placement, body and drawn (`sf_physics/src/ride.rs` `PhysicsWorld::ride`; streaming and
save: `sf_physics_bevy/src/rides.rs`). To put one in: `PhysicsStreaming::ride_on(physics, overlay, worldspace, body, pose)` gives
the `Ride`; write it as the item's `physics.rides` blob before it loads. Held, on `DEBRIS`, no contacts, seen by queries; written
only when its host moves (`PhysicsWorld::rides_moved` counts). Host not loaded: it waits; host gone or hidden: it falls and the word
goes; grabbed or given an impulse: it rides no more. `GroundHit::struck` names the body a cast hit also when that never moves
(`body` only one that can). For an item that comes later than the hit: `host_of` at the hit, `RideHost::ride` when its pose is known
(shots: `sf_shots_bevy/src/stick.rs`, `combat.ranged.stick.movers.enabled`, off).

## Bevy features used

`FixedUpdate`, `Time<Fixed>`, observers (`let_go_on_remove`), messages (`CharacterFellOut`, `RagdollGotUp`). Rapier is the
engine; no avian. See [Locomotion](locomotion-and-action.md) for the mover that reads the probes.

## Switches and counters

`--off physics` (`mw_game_core/src/perf.rs:158`); `physics/...` counters under `SfDiagPlugin`; collider wireframes with the
`debug` feature. Delirium is on by default (`apps/bevyrrowind/Cargo.toml:19`); `--no-default-features` leaves it out. A body lying still carries `sf_anim_bevy::PoseAtRest` on its animator (Rapier ragdoll asleep at full weight, removed when it wakes, gets up or ends; Delirium corpse frozen after it lay still, `Takeover::at_rest`, not one blown up or frozen at the time limit); a corpse laid out again in its saved pose spawns its limp ragdoll asleep (`sf_physics_bevy::RagdollAtRest`, `RagdollInstance::spawn_asleep`) or, for Delirium, is its frozen corpse at once (takeover kind `Rest`, `mw_delirium_bevy::rest_reaction`): no fall (BG-343, [Saves](saves.md) "Dead actors").

## Known limits

Delirium is upstream 0.9.3 (`23aea85`) through our fork's `no-game-0.9.3` branch; its ~700 engine numbers come from the
no-game stand-in table, renumbered to 0.9.3's slots by `kv.map` record (`delirium_data::kv::unlock_own`, opened in
`mw_delirium/src/sim.rs:21`): estimates from Delirium's own source, not GTA IV's, so behaviour differs from upstream. One Delirium
character asset per process (`nmrs::set`); many agents built from it run at once. PH-12 floor hole and PH-13 drop-on-load are open (see [ledger](../../ledger/physics.md)).
Static meshes are `ORIENTED` (`sf_physics/src/shape.rs:20`): bodies fall through back-faced (reversed-winding) triangles,
while every probe hits both sides; a static whose shape fails to load is dropped without a log (`stream.rs`
`apply_inserts`). Both are in the fix plan's "Holes in the world" (slice 13 proposal).
The player's capsule (slice 11) has no hit reaction yet: `ImpactOnCharacter` reaches the player's entity; only its damage is read (IN36, `interaction.md`). Its `by` is the body that hit.

## Specs

`superfargoth/docs/specs/physics.md` (Data model, Interfaces, Industry comparison); `bevyrrowind/docs/specs/physics-adapter.md`
(Items, Ragdolls, Cloth), `physics-fix-plan.md`, `character-shapes.md`.
