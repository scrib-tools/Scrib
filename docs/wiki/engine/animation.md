# Animation

## What it does
A data-driven pose graph (state machines, blends, slots, procedural ops) is evaluated per character in
`PostUpdate`, written to bone `Transform`s, then skinned on the GPU as for glTF. The Morrowind humanoid, first-person
and creature graphs are built in code, shipped as RON, and compiled at bake time.

## How it works
- **Schedule** (`superfargoth/crates/sf_anim_bevy/src/lib.rs:8-30,61-104`): `PostUpdate`, before transform
  propagation: `Lod` (tier per character) then `Probe` (host feeds: ground samples, IK and grip targets, velocity)
  then `Evaluate` (`par_iter`, `:565`, deterministic) then `Apply` (`write_bones` `:671`, root motion, events).
  `Probe` is gated off while `Time<Virtual>` is paused (`world_paused` `:312`); Evaluate/Apply skip unless an
  `AnimateWhilePaused` character exists (`:298`).
- **A picture of a character** (`AnimPreview`, requires `AnimateWhilePaused`): animates in real time, sends no event, moves no root;
  systems that read every `Animator` for the world (footprints, `mw_exterior_bevy/src/trails.rs`) leave it out. The stage's double
  (`sf_character_bevy/src/stage_double.rs`, `StageDouble` beside `OnStage`) is one: a second rig, graph and cloth under the root; the
  copies and every entity between a joint and a part have twins there, so the body in the world is only read. `StageReadiness`
  beside `OnStage` gives the stage's held things a readiness of their own (which show, and on which mount); without it, the world's.
- **write_bones** loops characters (posed, or with a `PhysicsPose`) through their `SkeletonBinding` and writes a
  `Transform` only when it changed (`:671-690`); frozen characters' bones are never visited.
- **Post-pose overrides** (IN35, 2026-12-03; `sf_anim_bevy/src/pose_override.rs`): a `PoseOverride` on the animator
  entity slerps listed joints' local rotations over the evaluated pose by weight (Apply, before `write_bones`). The
  held-prop host fills it with the grips' finger poses (`sf.anim.hand_pose` records; no graph layer, any skeleton).
- **LOD tiers** (`sf_anim_bevy/src/lod.rs:12-56`): A0 every frame, full graph and ops; A1 every frame, LOD1 joint
  mask; A2 every `A2_INTERVAL` (2) frames, LOD2 mask; A3 clocks, events and root motion only (pose frozen,
  `posed = lod < 3`, `sf_anim_graph/src/instance.rs:929`). Thresholds in reference pixels at 1440 px:
  120 / 50 / 20, hysteresis 0.15, off-screen to A3 (`AnimLodSettings` `lod.rs:60-85`); an optional per-frame
  `AnimBudget` demotes the least significant first (default `None`: distance only).
- **Graph runtime** (Bevy-free): `sf_anim_graph/src/instance.rs:872` (`GraphInstance::update`), nodes and ops in
  `asset.rs` (nodes `:284-390`, transitions `Inertialize`/`Crossfade` `:407-409`, ops `:624-837`), compile in
  `compile.rs`, inertialization `inertial.rs`. Pose maths, IK, warp, retarget, cook: `superfargoth/crates/sf_anim/src`.
- **Ops** (`procedural.rs`, listed in `OpSpec`): `SpeedMatch` (play rate from measured speed), `StrideWarp`,
  `BodySway` (lean over the feet), `FootPlacement` (probes, plant/lock, pelvis, turn unplant), `Lean`, `LimbIk`, `ChainIk`, `LookAt`, `FullBodyIk`,
  `HandIk`, `HitReact`, `SpringBones`, `OrientationWarp`, `SpineBend`,
  `AimPitch` (the host's own trunk bend, `AnimDrive.aim_pitch`; `aim_sink` lowers the hips with it, feet kept: a leaning swing). `max_lod` per op skips them at lower tiers.
  `LookAt` (humanoid since AN8, after `Lean`, A0 only) aims chest/upperChest/neck/head at `AnimDrive.look_target`
  (limits 8/10/30/60°, total 80°); it lets go past `release` 120° from the animated aim and rejoins under 105°, so a
  target behind never flips sides. Nothing in the game sets a target yet (AN8b).
- **Humanoid graph** (`bevyrrowind/base/animation/graphs/mw_humanoid.animgraph.ron`, written by hand since 2026-12-08; words:
  spec animation.md "Short notation", `sf_anim_graph/src/expand.rs`): base `locomotion` state
  machine (idle, walk, run, turn left/right, sneak, jump, swim, reactions), each state with its conditions (`enter`),
  about 24 transitions between groups of states; a `Switch` on the weapon stance (`hh`, `1h`, `2c`, `2w`) per movement;
  the code's side (parameters, slots, states it looks at) is `mw_graphs/src/names.rs`; `upper` and `full` slots; torch arm layer; above both slots, 24 attack accent `Additive` nodes (`upper` mask, one-frame `<G>@<s>.antic|.over` key poses, params `accent.<group>.<section>.*`, default 0; AN34b, driven by `mw_player_bevy` from the playing Morrowind section clip).
  Op stack order: `SpeedMatch` (0.5-2.2, `rate_share` 0.5, `gate speed_match`), `StrideWarp` (max 1.2, `gate
  stride_warp`), `BodySway` (the lean, 0.5 degrees per m/s², max 5, `gate on_ground`; counts only with `anim.body.lean` on, the default), `FootPlacement` (unplant 20 deg, `gate on_ground`; `keep_length` 1, `stretch` 0.5, `land` 0.3, `rise_halflife` 0.3 count only with `anim.body.hips` on, the default), `Lean` (grade up 0.3, max 0.15 rad, rise with speed 0.2-1.2 m/s (none standing); trunk chest .45, upperChest .4, neck
  .15, then `counter` head .9 and upper arms .85 turned back toward their pre-lean pose, `GRAPH_FORMAT` 12 then, 24 today (`compiled.rs`); `gate lean`), `LookAt`, `FullBodyIk` (hands onto `hand_l`/`hand_r`, weights
  `hand_body_l`/`_r`, feet pinned, A0; an object use's host raises them past the arm's reach, 2026-12-07), `HandIk` x2,
  then `HitReact` and `SpringBones` (not in first person).
- **Gait set** (A3, 2026-11-12; nodes `walk.none.gait`... of the graph file): humanoid free
  movement in `walk` and `run` (sheathed and spell stances) is one `BlendSpace1D` over `speed` (`params::SPEED`, fed by
  `mw_player_bevy/src/avatar.rs:281` and walkers' `AnimParamNames.speed`, `mw_walkers_bevy/src/walkers.rs:738`) of the
  slots `loco.walk|jog|sprint.cycle` at 1.6 / 4.5 / 7.0 m/s (`sources.ron:120`, Kimodo loco1 takes, `loop_cut` at defaults,
  `root: Match`: the take's heading drift is never applied). Both states' sets are in sync group `gait`;
  `rate_clamp` 0.8-1.25 (`sf_anim_graph/src/asset.rs:320`, `instance.rs:1560`) replaces `SpeedMatch`'s 0.5-2.2 on its
  lanes. A `Blend` on `strafing` fades to the Morrowind directional set while locked on (`walk.none.directional`).
  Without the library the slots drop and the Morrowind sets play; weapon stances, sneak and swim keep them.
  **Since 2026-12-09 (owner) the shipped graph plays Morrowind's walk and run there too**: the cases `none` and `spell` name the
  `directional` nodes, so the `.gait` nodes above are in the file but unused. The idle and turns in place stay generated. Tests: `mw_graphs/tests/it/gait_set.rs`; A1 tables `slope_walk player_gaits` (`A1_CLASSIC=1`: Morrowind).
- **New gait set behind a switch** (BG-38, 2026-12-25; off): `walk`/`run` `.none` and `.spell` play through a `.set` state machine:
  Morrowind's directional node, or `gait.new` (slots `loco.new.<gait>.cycle`, Kimodo loco3, cooked `symmetric` with their own
  `foot_lock_rule`) while the parameter `new_loops` is on and nothing is locked on; 0.2 s inertialized, the step's phase not matched.
  Nobody sends `new_loops`: a `Bool` parameter with `switch: Some("<tunable>")` follows that tunable on every character
  (`sf_anim_bevy/src/param_switch.rs`: on a tunable's change, and as an `Animator` is inserted; `rebind` carries it over).
- **Hub idle** (BG-192, 2026-12-03; node `idle.none` of the graph file): the humanoid's unarmed idle plays `loco.stand.cycle` (a Kimodo loop on the `stand.idle` hub, cooked
  `in_place`), and fidget n (`idle_variant` + `fidget`, fired by greetings, and by the AI wander under Classic, on a body without `life.*` clips or with a torch in the hand: `interaction.md` "Everyday gestures") plays slot `idle.fidget.<n>`,
  a generated action on the same hub, so every standing action joins the idle with no stance change. Free-standing
  `life.*` actions cook `in_place` too (their sway stays in the pose). Fallbacks without the library and Classic:
  Morrowind's `Idle`. Weapon stances keep their Morrowind idles. Measure `level::life_joins_measure_tests`.
- **Turns in place** (2026-12-08; locomotion.md "Turns, starts, stops and pivots"): humanoid states `turn_left_90`,
  `turn_right_90`, `turn_left_180`, `turn_right_180` (`mw_graphs` `gaits::TURNS`, slots `loco.turn.<side>.<deg>`, `yaw_only: true`: the
  root track is the heading alone) play once while the param `turn_clip` asks (place + 1). `sf_controller_bevy` sets it for walkers
  and draws the body along the clip's root yaw (`sf_controller` `BodyTurn`); the mover's yaw is untouched. Unarmed stance, turns of
  60 degrees or more; else, and on a body without the clip, the `TurnLeft` / `TurnRight` loops as before. The player never sets the param.
  One turn is one order (`BodyTurn`'s `Order`, from the frame its goal is given): its own clip once, or none if the body is already
  `anim.turn.slack_deg` into it or the clip was given up; never a smaller clip for the rest (BG-254).
  A turn without a clip steps (the turn loop) only when the body stands and the whole turn is `anim.turn.step_deg` (20) or more
  (`sf_controller` `TurnSteps`, BG-263); a body that stops or sets off turns over its feet. For every `Mover`; the player has none.
  Tunables `anim.turn.*`. In-between angles stretch or shrink the clip nearest by ratio (`anim.turn.max_stretch`).
  Planted feet stay put, also through the switches with the idle: the controller feeds `clip_yaw` and `hold_feet` to `FootPlacement`
  (guards `hold`, `hold_angle`), which holds a lock's place and heading until the next step, a gait, a montage without
  `SlotRequest::keep_feet` (gestures set it) or a turn given up (`release_feet`); nobody else sets them. The seven `anim.graph.foot.*`
  tunables are live (`FootPlacementTuning`, bound by `walkers::add_foot_tunables`): one off its default goes over every graph's own guard.
  No clip plays while the walker is at an object (`Mover::turns_at_once`); uses and seats wait for `!Mover::turning`. A `Mover` removed
  mid-turn resets the param (`end_turn`) and the fighter's body settles from the drawn yaw (`ActionBody::drawn_at`).
  Test on the real clips: `mw_walkers_bevy` `turn_clips_real_tests`; scene `level-turns` (ANIM-22, awaiting owner).
- **Joins** (BG-257; spec "Joins"; `sf_anim_graph/src/join.rs`): transitions name a kind of the graph's `joins` table
  (in each `*.animgraph.ron`: `gait` 0.15 s, `stand` 0.15 s, `air` 0.2 s, `fidget` 0.3 s).
  `stand` (turn clip to idle), `fidget` and the walkers' uses, seats and gestures (`SlotRequest::settle_in`, `settle_out`) *settle*: the
  further apart the poses, the longer the blend, up to `anim.join.settle_max_s`, so no joint goes much over `anim.join.settle_mps`;
  shorter when the body is cut in mid-move (`JoinTuning::settle`). Only on a body whose `Mover::settles` is set (`walkers.rs`) and with
  no gait on either side; the player's times are exact. Per clip it is data: `settle: (enter, leave)` of a `sf.interact.use` or
  `sf.interact.mannerism` record, `settle: (enter, hold, exit, leave)` of a `sf.interact.clip_family` record (`seat`, `seat.chair`;
  `bevyrrowind/base/records/interaction.ron`), e.g. `patch(kind: "sf.interact.use", id: "cup.pick_up", set: { "settle.leave": false })`.
  Seats without a clip and urgent exits are always on time. The movement machine a full-body montage hid catches up unseen (`unseen`).
  Tunables `anim.join.*` (`AnimJoins`, bound by `walkers::add_join_tunables`). Other transitions (hits, deaths, landings, stances) still
  carry their own `Inertialize(t)`. Measure: `joins_measure_tests` (ignored).
  A switch that cuts a blend short (`inertial.rs` `Channel::carry`) lets the old blend's speed come to rest in the time that one had
  left, for every body with a graph (the player too); only the rest of the motion takes the new time.
- **Sync groups across states** (`instance.rs:1489-1503`, `join` `:1611`): a member entering alone (an inertialized
  switch stops the old state at once) joins the last update's leader by markers or phase (UE sync groups keep their
  position across updates); with no member for an update the group forgets.
- **Hips over the feet** (`keep_length` > 0 and `anim.body.hips`; `sf_anim_graph/src/body.rs`, 2026-12-08): off, the hips go down to the lowest foot's need. On,
  a second spring goes to the mean height at which each leg keeps its animated length, capped by the legs that carry the body, and the hips take the higher of the two. Live resource `AnimBody`
  (`sf_anim_bevy`), bound by `walkers::add_body_tunables`. On by default since the owner's check (ANIM-23, 2026-12-08). Numbers: spec locomotion.md "Hips, lean and spring". Scene `level-body-lab`.
- **Lean into starts, stops and turns** (op `BodySway` and `anim.body.lean`, on by default; `body.rs` `body_sway`, 2026-12-08): the body turns about the ground under the hips toward its low-passed
  acceleration, read from the drawn velocity (`v - slow(v)`), so it is the same at any frame rate and 0 at a steady speed. Standing feet are solved back to their places, a swinging one goes along, the head
  stays level. None in the air or under a montage in an unmasked slot. `anim.body.lean_scale` (0-2) is its strength; `AnimDrive::sway` (0-1) is the host's share: the player's feed gives 0 in first person,
  an NPC's mover 0 while it falls, swims or flies (an NPC's graph is never told `on_ground`).
  Runs before `FootPlacement`. The landing dip (`springs`) and the crouch join of that spec are not built.
- **Parts of a gait** (`superfargoth/crates/sf_anim_graph/src/instance/parts.rs`, no game graph uses them yet): a start or stop state is a distance-matched clip; `WayFits` lets it in
  only when the way fits, `PhaseNear` at the right foot, and `at` on a transition says where in its cycle the loop takes over (foot-steps.md "Design of 3"). The humanoid graph has them
  as `walk_off.*` / `walk_out.*` behind `anim.steps.clip_parts` (off); the metres come from `superfargoth/crates/sf_controller_bevy/src/way.rs`, for walkers and the player.
  A walker that knows its stop (`LocomotionIntent::stop`) changes its strides by up to `anim.steps.fit_pace` so that the last step's feet fit (`superfargoth/crates/sf_anim_graph/src/instance/parts.rs` `fit_strides`).
- **Settle steps** (`superfargoth/crates/sf_anim_graph/src/foot_steps.rs`, off: `anim.steps.on`): in a switch into a stance (both contact curves up, no gait, no montage of its own
  footwork), and when a stance lock lets go, each leg of `FootPlacement` has a `Step` instead of a lock: it stands on its spot, swings to its place in the new pose (led by the braking) one at a
  time, then becomes a steady lock. Anything else ends it into the common release at the foot's own speed. Bound by `walkers::add_step_tunables`; `FootStats::stepped` counts them.
- **Start on the right foot** (`superfargoth/crates/sf_anim_graph/src/instance/starts.rs`, off: `anim.steps.start_phase`): a looping gait's player entered with no gait and no sync group leader before it, while a foot
  stood, starts at the point of its cycle nearest to the drawn feet (32 samples, once), and the foot that swings is lifted until it lands. A sync join keeps its phase; a player under a `Mirror` starts as before.
- **Foot IK** (`FootPlacement`, `procedural.rs`): needs ground samples; without them its weight is 0, so no lock, no
  pelvis drop and no grade. NPCs: `sf_controller_bevy::FootProbes` via `feed_animators` (which resolves its five parameter names once per graph and writes a dormant mover's constant feed once per animator, not every frame: perf pass 2026-12-06); player:
  `bevyrrowind/crates/mw_player_bevy/src/avatar.rs:213-289` (drawn root frame, dropped under Warp/Clip moves and with
  `ControllerSettings::foot_probes` off, key K). Creatures (MQ25, 2026-12-03): the creature graph runs it too
  (`mw_creature.animgraph.ron`: legs from the creature's rig profile, `Rig("hips")` = the first girdle
  with support legs, mapped in `mw_bake/src/anim.rs` `add_skeleton`, `body: Fit`); a body with no support legs
  compiles the op to nothing (`sf_anim_graph/src/compile.rs` `ops`). A `Held` body keeps its samples only with
  `HeldGrounded` (test-level `feet: true`).
- **Clip sources and bake**: `bevyrrowind bake` (`bevyrrowind/crates/mw_bake/src/anim.rs:5,155,169`) runs
  `skeleton.cook`, `rig.profile`, `anim.cook` (Morrowind `.kf` groups, `Group@head/@tail` sections) and
  `anim.retarget` (library clips onto the humanoid rig; a `rig: Native` source's files are written on one game
  skeleton, named per file, and cook straight onto it by joint name, MQ25 creature clips) and `animgraph.compile`. The manifest
  `bevyrrowind/base/animation/sources.ron` maps slots to `source:clip` chains; only the CC0
  Quaternius UAL1/UAL2 packs ship (LFS). The game reads the last bake.
- **Content as data** (MQ21, 2026-12-02): the manifest is the VFS file `animation/sources.ron` (the
  base folder `bevyrrowind/base/` is the bottom layer, read at run time); a mod or loose file at that path replaces it
  whole, as for graphs and poses (no merge). The bake reads it through the VFS (`AnimSources::local_from_vfs`,
  `mw_bake/src/sources.rs`), and `MwAnimRules` answers `GraphRules::data_clips` (`sf_anim_graph/src/steps.rs`): each
  template's manifest slot chains are merged into its graph before `animgraph.compile` (same-named clips replaced, slot
  names added; a key param). So a slot in the manifest alone plays by name (`graph.slot_clip`: step lists, seat aliases)
  with no graph-RON edit, and a changed slot recompiles only its graphs. A bake that would drop the library clips the
  last bake used because the library folder is missing fails before writing (BG-178; an empty folder = no libraries).
- **Dev hot re-bake** (`--features dev`): the base folder is watched, the library folder too
  (`hot_reload.rs`, `animsrc/<path>` changes). A change to a graph, a pose, the manifest or a file it names re-bakes animation on a worker thread (`mw_bake/src/anim_hot.rs`: warm store, only
  changed products run, profile manifest saved), then swaps each changed graph into the character cache and rebinds
  its `Animator`s (`mw_exterior_bevy/src/anim_hot.rs`; the instance restarts, a step list goes on with its next piece),
  and shows `reloaded N clips`. Not swapped: the player's own slot table (read at start).
- **Adding a clip, no Rust build**: put the take in the library folder (`<library>/generated/<batch>/...`); in
  `bevyrrowind/base/animation/sources.ron` list it under the source's `files` and add or change the slot
  (`"<slot>": (graph: "humanoid", candidates: [(source: "generated", file: Some("<path>"), clip: "<stem>")], ...)`);
  save. A running dev build re-bakes and swaps it in; otherwise run `bevyrrowind bake` (a non-dev exe reads the file
  only from a mod or `Data Files` at `animation/sources.ron`). Play it by its slot name.
- **Key-pose moves** (AN37, 2026-12-01): a graph clip `pose:<name>` is a `sf_anim::PoseSeq` RON at
  `animation/poses/<name>.pose.ron` (shipped in `mw_graphs::builtin_source`, `mw_graphs/src/poses.rs`), cooked on each
  actor skeleton by the `mw.anim.pose` step from Morrowind base clips (`Idle1h`, `WeaponOneHand@thrust.strike`...).
  Nine combat moves (backstep, parry, riposte, kick, held 1H/2H/shield guards, parried recoil, jumping attack) fill
  humanoid slots (`dodge.backstep`, `guard.*.hold`, ...). Bip01 joints: +Z forward, limbs flex about local Y.
  `level-sparring` J previews them on the player (`mw_player_bevy/src/move_preview.rs`, full-body slot, in place).
- **Distance curve** (B1, 2026-11-26): `ClipRules::distance: Some((curve: Start|Stop|Pivot))` makes the cook append a
  `distance` curve (`sf_anim/src/distance.rs`): path length of the root's XZ travel, from frame 0 (Start), minus the distance
  left to rest (Stop), signed from the slowest interior frame (Pivot); steps under `anim.cook.distance.rest_speed_mps` (0.05)
  add nothing. Retargeted clips re-measure it on the target root (`apply_distance` in `anim.retarget` and
  `mw_bake/src/anim.rs` library cooks, B1b). A `Clip` node with `distance: Some((value: <param>))` plays by it
  (B2a, `sf_anim_graph/src/distance.rs`): the playhead moves to where the curve reaches the param, never backwards,
  0.75-1.25x the normal advance (UE5 `AdvanceTimeByDistanceMatching`); one-shot, unsynced clips only; a stop at 0
  holds its rest frame and never finishes (the state machine leaves on distance). Where the mover will stop or pivot: `sf_controller::{stop_offset, stop_time, pivot}`
  (`stop.rs`, closed form from the springs, B2b). No shipped state uses either yet (B4).
- **Loop cutter** (`superfargoth/crates/sf_anim/src/loop_cut.rs:1-39`, rules `:53` `LoopCutRules`, cut `:199`): opt-in
  `ClipRules::loop_cut` (`cook.rs:242`; a slot's `loop_cut: Some((...))` in `sources.ron`, `mw_graphs/src/sources.rs:187`)
  turns a non-periodic take (Kimodo ramps up, holds, slows) into a seamless loop: Kovar 2002 transition-point search
  between same-foot touchdowns (the unlooped cook's `down.<foot>` markers) inside the steady part (within 10% of the
  median stride-averaged speed), joint position + velocity distance in a stride-smoothed character frame, fewest strides (1-2) on
  ties; trims to `[a, b]` and fades the last 0.12 s (4 frames at 30 Hz) into the frames before `a` moved by one cycle,
  so the last frame is exactly the first moved by the loop's root delta. `cook_clip_report` (`cook.rs:341`) returns
  `LoopCut` (window, strides, seam errors before/after the fade, speed, turn) or a `LoopCutError` (clip left
  unlooped); `mw_bake::anim::cook_library_clip_report` (`anim.rs:157`). Rule absent: byte-identical cook. Used by
  the gait slots (below). `anim.cook` step version 12. Measure: `mw_bake/tests/it/loop_cut.rs` (loco1 keep/maybe cycles). Preview:
  `clip-preview --browse` cooks `*.cycle.*` takes with the cut (`clip_preview/cook.rs` `cook_report`), loops them in the slot
  (`LOOP_FOREVER`, no re-blend), overlay = `cut_text`, L = raw take A/B (`clip_preview/live.rs`).
- **Retarget pose** (`superfargoth/crates/sf_character/src/align.rs:1-35`, rule at `:213`): auto-align turns limbs to the
  canonical T-pose (arms ±X, legs −Y, feet turned about up to the pelvis forward, pitch kept: toe-out is the motion's,
  never the reference stance's, 2026-12-15) but the trunk (hips, spine, neck, head) keeps each rig's own rest curvature
  (UE5's matched retarget pose, 2026-11-12), so a clip carries the source's change from rest onto Morrowind's bind;
  a trunk bone > 45° from up is straightened. The retargeter (`sf_anim/src/retarget.rs:1-40`) copies model-space
  deltas from that pose (`D = qS · Rs⁻¹`, `qT = D · Rt`). `anim.retarget` step version 6.
- **Retarget-pose offsets** (`sf_character/src/align.rs:268` `PoseOffset`, `:293` `offset_retarget_pose`; UE5 "Edit
  Retarget Pose", 2026-11-12): after auto-align a rig may rotate a limb bone and its subtree (canonical frame, left
  side given, right mirrored: `raise_deg` about forward, `forward_deg` about up). Data in `bevyrrowind/base/animation/sources.ron`:
  a source's `pose_offsets` (Kimodo `generated`: clavicle −10.5°, upper arm +10.5° to keep the arm at T: its walks hold the
  clavicles that low) and `target_pose_offsets` for the Morrowind humanoid (upper arm +4° abduction, every source:
  bulky arm and chest meshes). Applied in `mw_bake/src/anim.rs:96` `library_rig` and `:109` `humanoid_target_map`.
  Measure: `mw_bake/tests/it/generated_arms.rs` (`measure_generated_clavicle_offset` sets the source value).
- **Generated clips** (Kimodo, MotionBricks) come in through the clip factory (`specs/motion-generation.md`). Furniture
  hold loops (wall, counter, bench, bed edge) are Kimodo takes pinned at both ends on the key pose their MotionBricks
  enter ends on (scrib-motiongen `life-furniture-holds.toml`, `pose:<id>` ends, `snap.py` makes the ends exact; BG-201).
  Object-use clips (`use.carry.<class>` looping, `use.pick_up.cup`, `use.put_down.cup`, `use.drink.cup`,
  `use.pull_out.chair`, `use.push_in.chair`; OU5) are Kimodo takes pinned on key poses whose wrists sit on the game's grips
  (motiongen grip IK through `bevyrrowind data export object-use`), mid-take keys by `pose_keys` tables and `snap_keys`; their
  marks (`attach`, `contact.<hand>`, `release`, `tilt`) are slot `events` in `sources.ron` (`ClipRules::events`).
- **Held `Play` steps end on whole passes** (`sf_level::Step::play_done`): `hold` rounds up to whole loops, so the next
  piece starts on the loop's pose.
- **Step lists** (MQ19): a level actor may run `steps` (walk, play a slot clip at a spawn, wait; the list repeats;
  `sf_level::Step`). `mw_exterior_bevy/src/level/steps.rs` plays each clip in the full-body montage slot with the root
  held by the script (`Held`), logs one `life steps: ... join` line per join (largest joint rotation, root and yaw jump)
  and shows a red `missing: <clip>` label for a slot with no baked clip (no stand-in). Scene `level-life`.
- **Slot `contacts: false`** (`sources.ron`): the piece cooks without foot contacts and the retarget pins no leg
  (`Retargeter::clip_post`, `frames_pinned`). For pieces whose feet rest on furniture: a still pose otherwise reads
  every still foot as planted and the pin bends its legs away from its neighbours (the bed loop, 30 deg at the knee).
- **Cook foot lock** (BG-193, `sf_anim/src/foot_lock.rs`, rule `ClipRules::foot_lock`, tunables `anim.cook.foot_lock.*`):
  in `anim.retarget` after the pelvis fit, before the mirror. Gaussian jitter smoothing (ends exact on one-shots), contact
  runs per foot by height over its floor (Schmitt 3/5 cm, runs >= 0.1 s, loops wrap) without the swings at their edges
  (BG-200: frames where the foot overtakes the body at >= 1 m/s, then brakes to slow; a slide keeps its speed, so it stays
  in the run and is rejected) and without the steps inside them (slow, over 1 m/s, slow again; slower low steps are still
  refused, BG-252), each run locked in the ground
  plane (first frame's spot, last's, else the mean; a one-shot foot that never lifts slides first->last spot), smoothstep
  fade over 0.17 s (inside the run where it would move a one-shot's end frame over 5 mm), two-bone leg IK. Verdict `FootLockStats::rejection`: end gap > 2 cm, correction > 12 cm or IK miss
  > 1 cm, or a travelling loop with a foot that never plants, fails the product with `sf_anim::steps::REJECTED`; the graph compile treats a reference whose product fails
  as missing (`sf_anim_graph` `StepSource::available` -> `sf_bake` `RunCx::product_builds`, a failure is a traced
  input), so the slot plays its next candidate or fallback, and the bake prints `rejected:` lines (not failures). On
  for the `generated` source (`Source::foot_lock`), off for `contacts: false` and `foot_lock: false` slots (loco
  cycles). `max_drop_m` (off by default) lets the body sink smoothly where a locked foot is out of the leg's
  reach; starts and stops need it, and a slot asks with `max_drop_m`. Survey: `mw_bake/tests/it/foot_lock_survey.rs` (all
  skeletons; `FOOT_LOCK_SURVEY_OUT` / `_BASE` compare two revisions bit for bit).
- **Pose matching** (BG-265, `sf_anim/src/pose_match.rs`, rule `ClipRules::pose_match`, limits `pose_match` in `sources.ron`): last in
  `anim.retarget`, after the mirror. A slot of `sources.ron` names the slot it starts from and the one it ends on (`starts_from`,
  `ends_on`, own limit `max_gap_m`); `MwAnimRules::pose_products` gives what that slot plays on the body (candidates, then its
  fallback), the first that builds is the reference. The difference fades inwards with the body's own movement (25 % of its speed), a
  planted foot gets one offset per stance, changed in the swing. Refused (`REJECTED`, next candidate, then fallback): gap over
  15 cm, more than 1 cm left, a body that moves too little. A loop is entered at its first frame and left from its loop start, a one-shot is
  left at its last frame. Users: `loco.turn.*`. Survey: `mw_bake/tests/it/clip_match_survey.rs`.
- **Physics tint** (`specs/physics-tint.md`, AN40a/b): a short physics-shaped give over the clip. `sf_anim::tint` (envelope,
  gate, cap, `TintBook`, tunables `anim.tint.*`) and `sf_anim_bevy::tint::TintPlugin` (FixedUpdate Admit / Provider /
  Advance). The root is the `Animator` entity; `TintTarget` = `GraphOutput::animated` (the pose before the physics stage,
  `sf_anim_graph/src/instance.rs`); the provider's `PhysicsPose` blends per joint as the graph's last stage, root motion
  keeps running under `ActiveTint` (`apply_root_and_events`). Provider: Delirium's partial ragdoll (wiki physics). A refused
  request with a blow kicks the graph's `HitReact` springs (`tint::play_fallback`, Admit). Asked by combat's Medium and
  Large hits on fighters (AN41a, `mw_player_bevy/src/hit_tint.rs`; `mw.tint.{medium,large}.*`, never the player).

## Bevy features used
Skinning and transform propagation only; graph, IK and LOD are ours (Bevy's `AnimationGraph` has no
inertialization, ops or LOD budget). See [characters](characters.md).

## Switches and counters
`anim/evaluate/ms`, `anim/evaluate_cpu/ms`, `anim/characters|evaluated|a0|a1|a2|a3/count` (`lib.rs:628-649`);
`AnimStats.feet` guard counts. Key K: foot probes off. Perf `--off walkers` / `actors`.
Walk A/B ladder (WALK-0, player only, live): console `off speed_match` (clips at rate 1), `off stride_warp`,
`off foot_placement` (= K, walkers too), `off lean`, `off side_lanes` (free movement feeds `move` = forward,
`mw_graphs::names::lane_direction`); `on <name>` restores. `mw_game_core::player::LocoAb` -> avatar feed -> the humanoid
graph's gate params `speed_match`/`stride_warp`/`lean` (default 1; `SpeedMatch` raises its rate factor to the gate, `Lean`
scales its goals, `StrideWarp` its weight).

## Known limits
- Free movement plays generated walk/jog/sprint loops (A3, WALK-1 awaiting owner); still no start/stop/pivot clips (turns in place since 2026-12-08),
  and the sprint take is a "maybe" (retimed free sprint next) ([animation ledger](../../ledger/animation.md)).
- Slope ops over-correct on steep ramps and at speed (head pitch, pelvis drop); P-IK3/P-IK4 not built.
- Nothing is signed off on the player's walk: AL-2, AL-3 awaiting owner, PL-7 partial, PL-8 awaiting.

## Specs
[animation.md](../../../superfargoth/docs/specs/animation.md), [animation-layers.md](../../../superfargoth/docs/specs/animation-layers.md),
[animation-plan.md](../../../superfargoth/docs/specs/animation-plan.md),
[animation-sources.md](../../../bevyrrowind/docs/specs/animation-sources.md)
