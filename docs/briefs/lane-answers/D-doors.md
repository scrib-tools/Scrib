# D: scripts turn and slide objects (Rotate, RotateWorld, Move, MoveWorld, SetAngle, SetAtStart). Read at be52a9120; nothing compiled or run. (I) = inferred
Paths: MW=bevyrrowind/crates, SF=superfargoth/crates, FU=SF/sf_interaction_bevy/src/furniture.rs. No Morrowind data here: all claims about `arkn_*`, 90 degrees, 9 s, 23 s are the brief's, unchecked.
**OpenMW 4e718b50 (opened)**, `mwscript/transformationextensions.cpp` unless named:
- Rotate :628 adds degrees x frame time to the reference's own angle. SetAngle :154 replaces one angle and draws in INVERSE order (:170). RotateWorld :654 turns the drawn node only;
  the angles (`GetAngle`) and the save never learn of it (`worldimp.cpp:1297`). SetAtStart :690 = record pose. Move :711 along the object's axes, MoveWorld :757 along the world's, units per second.
- GetAngle :225, GetStartingAngle :194, GetPos :256, GetStartingPos :342: degrees, units; wrapped for actors only (`worldimp.cpp:1187`).
- Bodies: physics and navigator follow every call (`worldimp.cpp:1207-1210`). Actors on it ride along for Move only (:28). Only real doors stop for a person (`rotateDoor`);
  a scripted turn never does. An object of an inactive cell still gets its new position (`worldimp.cpp:1198`, `:1003`).

**What the brief got wrong or left out**
1. `base_targetable` (now `local_scripts.rs:201`, not 172) also decides `UseClass::Holder` (:145 ff.). Adding the moved bases there lets a scripted stone's
   `Activate` always open it. Use a separate set, only in `indexed` (:220).
2. No summing system. ONE `GameRun` serves all scripts of a tick (`global_scripts.rs:445-497`) and reads its own writes. So the run computes the new ABSOLUTE pose; the last op wins.
3. "They stay unbound as today" is impossible: binding is per function, not per object. Signs will run `Rotate` each tick: drop it for a base outside the set, before an op is pushed.
4. "A static cannot be promoted" does not bite in the game: the static scene is the default and turns the precombine off (`exterior.rs:1782-1788`); a scene-drawn static promotes. Only `--off scene` fails,
   for chairs too (BG-208, needs a bake bump). Leave it. An `ACTI` is an entity already.
5. A save in mid-turn: the overlay gets the pose only at rest (`rest`, FU) or unload (`leave`), but the script's timer IS saved. Loaded, the leaf stays wrong for good.
   `snapshot_overlay` (`mw_saves_bevy/src/lib.rs:533`) writes moving items and actors, not furniture. Slices 1, 4.
6. `MoveFurniture` every tick never rests (`this_tick`). `SetAngle Z 0` for ever must send nothing: compare first.
7. `Rotate Z` turns about the object's own Z, but `Rotate X` about the WORLD's X (Z is applied first, `mw_nif/src/coords.rs:86`). Go through the angles.
8. The rest holds. `movable` is `index.rs:204` (used :196, :304), `accept_promotion` `stream.rs:2120`.

**Decisions (for the owner where marked)**
| Open point | Pick |
|---|---|
| Truth | `ScriptPose { at: [f64;3] units, angle: [f64;3] degrees, inverse: bool }` per placement. f64: at 300 000 units an f32 step is 0.03 units; a slow `Move` would stand still. |
| Saved? | Yes: the quaternion loses 270 against -90, and scripts compare `GetAngle`. As an overlay state blob `mw.script_pose` (as `home`): no save format change. |
| Angle convention | Degrees, clockwise-positive, unwrapped. `inverse` set by SetAngle, cleared by the others (OpenMW). RotateWorld: we fold it back into the angles (nearest turn); OpenMW forgets it on load. |
| Pivot | The placement's origin = the mesh's own origin, as OpenMW's node. Riding is built (`sf_physics_bevy/src/platform_tests.rs`). |
| Squeezed player (owner-visible) | The leaf never waits; it pushes. Pausing would part the script's timer from the angle. The engine pushes without tunnelling and keeps a crushed player out of the wall (`platform_tests.rs`: `a_moving_wall_pushes...`, `a_cart_pushing...`). `CharacterCrushed` has no reader in the game: no damage. |
| Cell unloads mid-turn | `leave` writes where it stands. The script may run on (3x3 cells; R0 ends at 192/256 m): the store goes on, the piece jumps to it when listed again. |
| At rest | Stored pose = body pose: no message, the body is fixed, overlay written once. |
| Navmesh | No change. Baked with the authored pose (`is_solid`, `mw_bake/src/nav.rs:190`): NPCs do not walk through an opened stone. Followers within 11 m still use the load door. A line in `docs/bugs.md`. |
| Which bases | (a) every base NAMED by the six calls; (b) a script's own base if it calls one on itself AND (reads `OnActivate` OR another script writes one of its locals). New half: a gate a far lever moves has no `OnActivate`. Signs and boats stay out (I: count, slice 3). |
| Not covered | Actors, player, items, lights and `DOOR` records: `FurnitureHook` does not wrap doors (`index.rs:289`) and a kinematic leaf is `NotStatic`. Logged once. `SetPos` stays unbound (count in slice 3). |

## Slice 1, engine: a piece without a class, and a save while it moves (sf_interaction_bevy)
- FU: `Piece.class` and `Furniture::list(.., class: Option<RecordId>)`. Users: FU:414 (`loosen`: no class = density mass), `seat.rs:228`, `mw_walkers_bevy/src/lead_in.rs:159, 232` (`?`), `index.rs:198`
  (`Some`), and the `list(` calls in five test files.
- `drive`: no `home::store` when `class` is `None`. `index.rs:197` `adopt` likewise.
- `pub fn persist_moving(world: &World, overlay: &mut PlacementOverlay)`: every `Moving` piece's body pose through `move_to`. Call it in `snapshot_overlay` after `persist_moved_items`.
- Tests: `tests_furniture.rs`: copy `a_promoted_chair_slides_rests...` (:164): a class-less piece turns, rests, has no home. Copy `leaving_mid_move_writes_where_it_stands` (:238): `persist_moving`
  writes the mid pose into a copy only.

## Slice 2, the calls (mw_world, mw_script, mw_rpg; copy 5bf7a6262).
- `MW/mw_world/src/convert.rs`: `script_turn(angle: [f64;3], inverse) -> DQuat` (Morrowind axes), `script_transform(at, turn, scale) -> WorldTransform`. Engine quaternion = (x, z, -y, w).
- new `MW/mw_rpg/src/script_pose.rs`: `ScriptPose`, `PoseChange { Rotate, RotateWorld, Move, MoveWorld, SetAngle, AtStart }`, pure `change(self, start, seconds) -> Self`, `encode`/`decode` (as `sf_interaction_bevy/src/home.rs`).
- `interp.rs`: ten `Builtin`s (six + `GetAngle`, `GetPos`, `GetStartingAngle`, `GetStartingPos`), `ALL` 35 -> 45, names, dispatch. `Arg::Axis` first, number second. `Host::move_object(&Target, MoveCall, Axis, f64) -> Option<()>`,
  `Host::placed(&Target, PlaceRead, Axis) -> Option<f64>`, default `None`. Forward in `instances.rs` (`force_greeting`, ~:594). `functions.txt:69-79` is `live` already.
- `api.rs`: `MwWorld::script_pose(ctx, target) -> Option<(u128, ScriptPose, ScriptPose)>` (placement, now, start; `None` = not movable), `MwWorld::script_place(..)` for reads, defaults `None`; `Overlay.poses: HashMap<u128, ScriptPose>`; `GameOp::MoveObject { placement: u128, pose }`, pushed only when the pose changed.
  Seconds = `world_read(SecondsPassed)`. Implement in `script_host.rs` (`bind`) and `runner.rs`. Match arms: `mw_rpg/tests/fargoth.rs:279`, `main_quest_trace.rs:526`, `dialogue.rs:1345` (first `debug!`), the console's target list.
- Trap: key by placement: a script's self (`Ref`) and its name (`Actor`) must agree.
- Tests: `convert.rs`: direct order equals `world_transform` for three odd triples. `script_pose.rs`: `Rotate Z 10` for 60 ticks = 10; past 360 unwrapped; RotateWorld on a tilted pose = the quaternion product; `Move X` after a 90 turn; bad blobs.
  `interp_tests.rs`: copy the `OnActivate...ForceGreeting` test (~:676). `tests_activation.rs`: copy `an_objects_script_forces_a_greeting` with a `Lever`: self and name move one thing, a later read sees it, `SetAngle` to the current angle gives no op.
  `tests_script_host.rs`: copy `a_step_limit_run_leaves_no_ops...` (:135) for the rollback.

## Slice 3, who can be moved, and the reads (mw_rpg_bevy)
- New `dialogue/moved_objects.rs`: `moved_bases(..)` over the parsed scripts with `Script::walk_calls`, in `GlobalScripts::new_game` before `LocalScripts::new` (:268), which hands it to `ScriptRefs::build` (:207). `walk_calls` misses the target of a `Set`: for "another script writes its locals" match `StmtKind::Set` too.
- `ScriptRef` (:135) gets the record's translation and rotation (radians -> degrees). `Rpg.script_poses { poses, changed }`; `View::script_pose` = store, else record; `None` when the base is not in the set. Reads: store, else a walking actor's `place`, else record; an actor's or the player's angle is `None` (logged as today).
- `apply`: store the pose, note the id in `changed`.
- Trap: a base id names a reference only from the second tick on (`local_scripts.rs` ~:1324).
- Tests: copy `a_script_reads_the_moment_and_the_place` (`local_scripts.rs:1297`): a lever turns an unscripted `STAT` by name; a self-swaying sign pushes no op; a lever stays `UseClass::Activator`; a gate whose `open` another script sets is in the set.
- `#[ignore = "measurement: moved bases"]`, real install: print the set by record kind, the number of placements, and the scripts using `SetPos` or moving a `DOOR`. **Run it before slice 4**; hundreds = rule (b) is too wide.

## Slice 4, the stone moves (one commit, then the look)
- `MW/mw_scripts_bevy/src/lib.rs`, beside `LiveStatics`: `#[derive(Resource)] ScriptMoved(Arc<HashSet<String>>)`, inserted by `global_scripts::add` (both game crates depend on it).
  `index.rs`: `movable` -> a small enum: a base in `ScriptMoved` counts, class `None` unless it binds one; items stay out.
- `moved_objects.rs`, `FixedUpdate`, `.after(tick_global_scripts).before(FurnitureSystems::Drive)`: (1) `changed` -> blob into `WorldOverlay`; (2) for EVERY stored pose whose piece is in `Furniture` and has a body (`PhysicsStreaming::body`; asking earlier writes a refusal per tick):
  compare with the body's pose (`const` noise: 0.1 mm, 0.0001 rad); differs -> `PromoteFurniture` if `state.body()` is `None`, and `MoveFurniture` in the same tick (`drive` promotes first). It thus also covers load, re-entry and a late body.
- Load: rebuild `Rpg.script_poses` from `overlay.states_of("mw.script_pose")` in `load_global_scripts` (`mw_saves_bevy/src/lib.rs:517`, order 600, after overlay 100 and rpg 300), in BOTH arms.
- Traps: a container or listed breakable also gets a `LiveRoot`; if that lies OUTSIDE the `FurniturePivot`, `follow` turns it twice. The two `PostStartup` hooks have no order: test one, order them if it fails.
  The model arrives a frame or two after the promotion (I). The far view keeps the closed gate (I).
- Tests: `mw_interaction_bevy/src/tests_furniture.rs`, copy `a_bound_static_spawns_under_a_pivot...` (:62): a `STAT` in the set has a pivot and no class, a sign has none.
  `mw_rpg_bevy`: app as `script_uses_tests.rs` `app()` (:138) with the bodies of `sf_interaction_bevy` `tests_furniture.rs` `app()` (:96): press the lever, after 9 s the stone's body stands 90 off, later back, then no message for 60 ticks; leave R0 mid-turn and return;
  save and load mid-turn (as `mw_saves_bevy/src/lib.rs:2487`): the final pose equals the run without a save. Real install: both `arkn_door0*` resolve, are in the set and no `DOOR` records.
- **Owner look:** Arkngthand, E on the crank: do both leaves open, stay, close? Stand in the gap: are you pushed aside, not stuck? Save half open, load: does it finish? Check first that E does not reach the load doors through the stone.

**One more needs:** a script line. **Docs:** both wiki pages, `scripting-adapter.md`, ledger `dialogue-quests.md`, ROADMAP DQ-7, `docs/bugs.md`.
**D-disable** touches the same `api.rs` and `interp.rs` lines: not at the same time.

## State, 2026-12-23: slices 1 and 2 are built, nothing moves in the game yet. For slices 3 and 4:
- Built: `Piece.class: Option`; ten builtins -> `MoveCall` / `PlaceRead` -> `mw_rpg/src/script_pose.rs` `ScriptPose` -> `GameOp::MoveObject` (`Rpg::apply` only logs). No
  `PoseChange`: `MoveCall` serves. `persist_moved_furniture` was there already.
- The table above is wrong on OpenMW: `World::rotateObject` defaults to the inverse order, so `Rotate` and `SetAtStart` draw X first too. Ours: `Rotate` keeps the order,
  `SetAtStart` is the record's pose, so an object tilted on two axes does not jump. (decided by the agents, owner to confirm)
- `first_unbound` still names the ten (`Builtin::places`), or a door would lose its default use while nothing moves. Slice 3 lifts that only for a script whose targets can
  move; `DOOR` records never do. A thing outside the set logs once and pushes no op.
- Slice 3 implements `View::script_pose` and `View::script_place`. Unscripted things a script calls something on have a name now (`names_in`, `ScriptRefs::build`).
- Slice 4: `script_transform(at, pose.turn(), scale)`; blob = `ScriptPose::encode` / `decode`; `index.rs` still lists only pieces with a class. Batch 6 (#33) changes `furniture.rs`
  and `index.rs` (`motions`, `MotionPivot`, `hand_over`): merge `main` first if it is in, and look whether `MotionPivot` serves better than `FurniturePivot`.
