# Locomotion: intent, trajectory, ground probes, kinematic mover

Status: `sf_controller` built (2026-10-11; ORCA local avoidance 2026-10-12); `sf_controller_bevy` built (player and walker movers in game, ROADMAP 2.1)
Crates: `sf_controller` (Bevy-free: intent, spring motion, trajectory,
`GroundProbe` with terrain and static probes, the kinematic mover's logic, ORCA local avoidance,
path follower, `collision.cook`), `sf_controller_bevy` (to build: schedule,
batching, gizmos, counters in M3; physics controller in M4)

<!-- agent-summary -->
> **Agent summary (2026-10-26).** Status: `sf_controller` built (2026-10-11; ORCA 2026-10-12; traversal, creature modes and context probes 2026-10-12). Player controller works in game (ROADMAP 2.1; PL-1 awaiting owner); 3.1 traversal per R11 open.
> Crates / key types: `sf_controller` (Bevy-free: `GroundProbe`, kinematic mover, ORCA avoidance, path follower, `collision.cook`), `sf_controller_bevy` (`Mover`, `MoveIntent`, `Avoider`).
> Decisions: spring-damped velocity/facing predicts trajectory ("Canonical technique"); animation follows the capsule except `Drive` actions; kinematic ground snap with foot IK on real steps; ORCA lives in `sf_controller` ("Open questions" 4); action layer decides moves ("Action-layer changes").
> Read next: "Ground probes"; "Movers"; "Context probes, traversal and creature modes"; `action.md`.
<!-- /agent-summary -->

## Goal

Move characters, the player and NPCs, so animation can follow them
believably: smooth accelerations and turns that the animation graph can
read ahead of time, ground contact on terrain, stairs and ramps, and
ground probes for foot placement. M3 needs this for NPCs walking the
streets before physics exists (avian3d 0.7 is on Bevy 0.19 as of
2026-10-11). This spec is the first slice of `sf_controller`
(ARCHITECTURE §5.3). M4 replaces only the mover, not the model.

Non-goals: navigation and AI (M7; M3 drives NPCs with an adapter
scaffold), climbing (hooks only), physics pushing. Flying, hovering and
swimming creatures, context probes and traversal are designed in
"Context probes, traversal and creature modes" below.

## Canonical technique

- **Capsule-driven locomotion with an animation-aware trajectory.** Input
  becomes a desired velocity and facing. Actual velocity and facing follow
  through critically damped springs (Holden, *Spring-It-On*, 2021). The
  same springs **predict the trajectory** 0.2/0.4/0.6/0.8/1.0 s ahead,
  which the graph uses (start, stop and turn states, motion matching
  later). This is the controller half of UE's Character Movement plus
  motion-matching trajectories, and of Clavet (GDC 2016).
- **Animation follows the capsule** for locomotion (animation.md, root
  motion `Match`). It **drives** the capsule for actions (`Drive`). Root
  motion deltas are applied by the mover, so one place moves the character.
- **Ground following, kinematic (M3)**: snap to the highest walkable ground
  within a step-up and step-down range, slopes limited by angle, with the
  vertical motion spring-smoothed. That smoothing hides stair steps, and
  the foot IK puts the feet on the real steps.
- **Ground probes** are ray and short sphere casts against terrain heights
  plus static collision. They are batched once per frame for every
  consumer (mover, foot placement).

## Data model

```rust
pub struct LocomotionIntent {          // written by player input, AI, scripts
    pub desired_velocity: Vec3,        // world, horizontal
    pub desired_facing: Option<Dir3>,  // None = face velocity
    pub gait: Gait,                    // Walk | Run | Sprint | Sneak; adapter-defined speeds
}
pub struct Locomotion {                // controller state, saved
    pub velocity: Vec3, pub facing: Dir3, pub angular_velocity: f32,
    pub grounded: Option<GroundHit>,
    pub trajectory: [TrajectoryPoint; 5], // predicted position and facing, +0.2 … +1.0 s
}
pub struct MoverParams { pub halflife_vel: f32, pub halflife_rot: f32, pub step_up: f32, pub step_down: f32, pub max_slope_deg: f32, pub radius: f32, pub height: f32 }
```

The graph parameters fed each frame are speed, direction relative to
facing, turn rate, grounded, and the trajectory's future heading change
(used for turn-in-place and start/stop states).

## Ground probes

```rust
pub trait GroundProbe: Send + Sync {
    /// Batched: one call per frame for all queries.
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]);
}
pub struct ProbeQuery { pub origin: WorldPos, pub dir: Vec3, pub max: f32, pub radius: f32 } // radius 0 = ray
pub struct GroundHit { pub point: WorldPos, pub normal: Vec3, pub surface: SurfaceId, pub walkable: bool }
```

Implementations, composed by taking the nearest hit:
- `TerrainProbe` over `sf_terrain::TerrainHeights` (terrain.md: `raycast`,
  `height`, `normal`).
- `StaticProbe` over a **static query world**: a BVH of the R0 ring's
  static collision shapes, built on the task pool as cells activate
  (streaming.md stage 4). It uses **parry3d** (0.31.1, 2026-09, Apache-2.0,
  Bevy-free), the query library under both avian and rapier, so in M4 the
  shapes and code move into the physics world unchanged. Collision shapes
  come from the model's collision geometry when the importer provides it,
  else from render LOD1 (a `collision.cook` bake step that M4 reuses).
- M4: `PhysicsProbe` (physics engine scene queries) replaces both.

Surface ids give foot-placement and footstep sounds their material
(stone, wood, sand).

**Foot probes (as built; shared 2026-11-11, P-IK1).** `sf_controller_bevy::FootProbes` batches every animated
character's per-leg rays (from `foot_probe_up` above the graph's last `probe_origins` to `foot_probe_down` below,
scaled by the body, in the frame the character is drawn in) into one `GroundProbe` call and writes the samples back
in unscaled character space. The walkers' `feed_animators` and hosts' own feeds (the game's player, a fixed-tick
body at its interpolated root) both use it; a host drops the samples while a scripted move owns the body.

## Movers

- **`KinematicMover` (M3).** Per frame, in `Update` after intents are
  written and before animation (M4's physics controller moves to the fixed
  step with transform interpolation): spring the velocity and facing
  toward the intent, add last frame's root-motion delta for `Drive` states, move
  horizontally, then probe down from step-up height. The character lands
  on the highest walkable hit within step-down, with height smoothed
  (half-life 0.08 s) when stepping up. Unwalkable hits block, sliding along
  the contact. There is no actor-to-actor collision (an action body, the
  player's or a fighter's, is stopped by the others: `sf_action_bevy::OtherBodies`), but a cheap separation
  (radius push) between nearby characters, after ORCA avoidance has steered
  the intents ("Local avoidance (ORCA)"). Named as a stage of the
  controller, not a scaffold: its state and inputs are the M4 controller's.
- **Physics controller (M4)**: the same `LocomotionIntent`/`Locomotion` on
  a physics capsule; `bevy_tnua` or our own (ARCHITECTURE §11). **Decided 2026-10-12 (physics.md
  "Controller"):** the kinematic mover stays, in `Update` at frame rate (not moved to the fixed step), with a
  kinematic capsule body, capped pushes on dynamic bodies and `PhysicsProbe` replacing `StaticProbe`.
  **Required change (R11b + R12 co-op rule 1, 2026-10-19):** movers step on the fixed tick; see
  "Action-layer changes (R11b)" below.

**NPC drivers.** Until `sf_ai` (M7; AI1-AI5 built, AI6 pending), NPC intents come from an adapter
system that follows authored paths. This is the named scaffold
`PathWalkScaffold`, removed when `sf_ai` takes over the intent. The
framework provides the follower: path polyline, arrival radius, wait at
nodes with an idle-variant parameter for the graph. Adapters provide the
paths.

**Player feel (2026-10-27, owner: the 0.27 s springs "drive like a car").** Design: a player wants
a fast speed ramp, a faster stop, and rate-capped turning where the motion follows the facing
(ELDEN RING Combat Rewrite, MIT: run speed in ~0.15 s, 1080 deg/s running, 480 sprinting; a
reversal turns at speed instead of braking through zero). As built, two opt-in `SpringParams`
fields (defaults keep Holden's springs, so NPCs are unchanged): `halflife_brake` (the velocity
half-life while the goal speed is below the current one) and `turn: Option<TurnRates>` (rad/s per
`Gait`). With `turn`, `MotionState::advance` turns the facing toward its goal at the gait's rate
and holds the horizontal velocity as a speed (1D spring, accel or brake half-life) along a
heading that turns toward the goal direction at the same rate; from rest the heading starts on
the facing when the facing goal is the travel direction (no `desired_facing`). Prediction then
sub-steps at 60 Hz (no closed form). A 0 half-life and an infinite rate snap (a future classic
preset). `sf_action` asks for the gait's forward speed whatever the current facing (the body
turns to face the stick). Player numbers: `mw_player_bevy::feel` (visual check PL-4).

**Collide and slide, wall stop (as built 2026-11-05, owner AL-11).** Plain collide-and-slide (Fauerby
2003; UE `SlideAlongSurface`, Unity `CharacterController`) keeps the tangential part of any push, so a
run nearly straight at a wall drifted sideways at sin(angle) of the speed and the facing turned along
it (orient-to-movement `deflect`): the graph played a side step. Fix: Godot's `wall_min_slide_angle`
(`CharacterBody3D`, default 15°): `MoverParams::wall_stop_deg` (default 30°, from head-on; 0 always
slides). A wall-sweep contact within it drops the remainder and the horizontal velocity and sets no
`deflect`, so the body stands at the wall facing its goal; grazing contacts slide as before. Applies to
every character (path walkers hit walls nearly head-on only on a broken path); slopes too steep to climb
keep sliding. 30° rather than Godot's top-down 15° because a third-person stick push "straight" at a
wall is often 15-25° off its normal. Test `head_on_walls_stop_and_grazing_walls_slide`.

## Verification

- Unit tests: spring convergence and no overshoot; trajectory prediction
  matches simulated motion within 1 cm at +1 s for constant intent; step-up
  and step-down; slope limit; batched probe results identical to single
  queries. Done: `cargo test -p sf_controller --all-features` (18 unit
  tests, plus `tests/graph_drive.rs` driving a real `sf_anim_graph` graph:
  SpeedMatch from the controller's velocity, FootPlacement on probed
  ground with the character turned 1 rad, `Drive` root motion fed back
  into the mover).
- Viewer: a walking NPC on stairs, a ramp, and terrain, with trajectory
  gizmos. Screenshot sequence plus the foot metrics in animation.md.
- `sf_diag`: probes per frame and probe time (budget ≤ 0.2 ms for the
  150-NPC crowd scenario, about 3 probes per A0/A1 character).

Moved to [history](archive/locomotion-history.md#as-implemented-in-sf_controller-2026-10-11).

## Context probes, traversal and creature modes (anim-plan, 2026-10-11; traversal and modes built 2026-10-12, see above; context probes built 2026-10-12, see "Context probes as built")

Design for animation.md "Next-gen roadmap" layers 1 and 3 and for
rig-profile.md's creatures.

**Context probes** (M3). Batched like ground probes, on the same
`GroundProbe` implementations (terrain + `StaticWorld`, later
`PhysicsProbe`), so they move into M4's physics world unchanged:

```rust
pub enum ContextQuery {
    /// Capsule sweep along the trajectory up to `range`; on a hit, a column of
    /// down-casts over the obstacle gives its top and depth.
    ObstacleAhead { range: f32 },
    /// Down-cast `reach` ahead of the character from `max_height`, then an up
    /// clearance sweep: a ledge the hands can grab or the feet can step on.
    Ledge { reach: f32, max_height: f32 },
    DropAhead { range: f32, min_drop: f32 },
    WallBeside { side: Side, range: f32 },      // hand-on-wall, cover later
    Ceiling { height: f32 },                    // crouch
}
pub struct ContextHit { pub kind: Affordance, pub point: WorldPos, pub normal: Vec3, pub height: f32, pub depth: f32, pub clearance: f32 }
pub enum Affordance { Step, Vault, Mantle, Climb, Blocked, Ledge, Drop, Wall, LowCeiling } // classified by height × the character's measures
```

They run only at A0, only when the trajectory is blocked or the graph
asks (a state flag), at most 4 per character per update. Results feed
graph parameters, warp targets (`WarpTarget`, animation.md) and IK targets.
Thresholds scale with the rig profile's `measures` (a step for a guar is a
vault for a scrib), following GASP's traversal checks (traces, then height
and depth classified, then a chooser picks the clip and motion warping
aligns it).

**Context probes as built** (probes, 2026-10-12; `sf_controller/src/context.rs`). As designed above,
with these specifics:

- `ContextProbes::run(&[ContextRequest { feet, dir, params, query }], probe, out)`: each request
  is a phase machine; all requests' casts go in one `GroundProbe::probe` call per stage, at most
  four stages. Results are `Option<ContextHit { kind, point, normal, height, depth, clearance,
  landing, room }>`; `point` is the lip (obstacles, ledges), the edge walked off (drops) or the contact.
- `ContextParams::from_mover` scales thresholds with the capsule (GASP mannequin ratios): vault
  ≤ 0.7 h and ≤ 0.33 h deep with a lower far floor and ≥ 0.9 h clear run-out past the lip (`room`,
  two rays over the top and the far floor, scanned to 1.6 h; action.md "As built (B2 vault)"),
  mantle ≤ 1.5 h with ≥ 0.6 h room on top,
  climb ≤ 2.5 h (the column's start), crouch 0.6 h, hang 1.15 h below the lip, one radius off the face.
- `ObstacleAhead`: capsule sweep from a quarter step up to the head (lower is a curb), then three
  down-casts from the climb limit at 5 cm, 15 cm (flat top, not a ramp: a rising top behind a
  walkable contact normal is the mover's) and 1.5 vault depths past the face, then a clearance
  ray on top, a mid-face ray (only when the sweep touched above it; a miss is an overhang: an
  underside ray gives `LowCeiling` if a crouch fits under, else the slab is mantled) and a back
  ray that measures the depth exactly. A top below the sweep's contact means the column started
  inside a taller wall: `Blocked`.
- `Ledge`: down-cast `reach` ahead plus a ray at `max_height` (a wall there: no ledge), then a face
  ray just under the top (lip, normal) and a clearance ray. `ContextHit::hang_point` gives the
  hanging root and yaw; `warp_target(inset)` the root on top (mantle, step) or the landing (vault).
- `DropAhead`: four down-casts over `range` plus a wall ray; a drop is a fall between samples
  steeper than `step_down` plus the slope limit's rise (stairs and walkable slopes are not drops),
  continued while the samples keep falling (a cliff slope spans several); a back ray finds the edge.
- `WallBeside`: a chest-height ray; walls are |normal.y| < 0.3; `wall_tangent(dir)` is the run
  direction. `Ceiling`: an upward sphere cast from a step up. Cover is not built.
- Verified: classification table (0.3–5 m boxes, several depths), no room on top, ramp ignored,
  ledges at 1.5/2.0/2.4 m (lip ≤ 1 cm, hang point), stairs (step up, no drop down), overhangs
  (duck, mantle, ignore), walls, drops off boxes and a 70° terrain cliff (20° walked), batched =
  single; `graph_drive.rs`: a probed mantle target drives the `y=warp` window and the feet land
  ≤ 2 cm from it. Timing (release, town of `crowd_step_timing`): 150 blocked obstacle probes
  0.79 ms single-thread, 150 × 4 queries 1.1 ms; over the 0.2 ms budget unless gated (A0, blocked
  only: 40 × 5.3 µs ≈ 0.21 ms). Next: chunk over the compute pool in the plugin, cache per target.

**Traversal flag** (M3 with warping, used by M4 actions; built as
`RootMotion::traversal` rather than on `MoveInput`, since it qualifies the
root motion it travels with). `MoveInput` gains `traversal: bool`, set while a `y=warp` warp window is open: ground
snap and gravity are suspended and the full root delta, vertical included,
is applied (today `mover.rs:251` zeroes it), then the character
re-grounds with the normal probe. Collision stays on (the capsule may be
shrunk by the clip's curve, UE-style, if mantles clip through edges).

**Mover modes** (M3 for creatures). `MoverMode { Ground, Fly { hover:
Option<f32> }, Swim }` per character. `Fly` takes a 3D desired velocity
(intent's Y is used), no ground snap, an optional hover height kept by a
spring above the ground probe (floating creatures), and reports bank and
pitch for the graph. `Swim` is the same inside water volumes, with a
surface clamp (water queries come with M6; until then an adapter-given
water height). Long-bodied creatures use an upright capsule of half their
body length in M3; M4's physics controller adds a horizontal capsule
(rig-profile.md "Mover by template").

**Interaction points** (M4, `sf_interaction`): authored or generated slots
`{ transform, tag, approach: WarpTarget, claim }` on objects (benches,
doors, levers, counters), as UE Smart Objects. The path follower walks to
the approach point, the graph plays the tag's clip, warping aligns it.

Verification: classification table tests (boxes 0.3–2.5 m, ledges with
and without clearance, drops) per measures; batched = single; a warped
mantle onto a 1.2 m box in `tests/graph_drive.rs` style (final feet within
2 cm of the top, no penetration of the box by the capsule); a hovering
creature holds its height within 5 cm over terrain at 6 m/s.

Moved verbatim to [orca.md](orca.md#local-avoidance-orca-orca-2026-10-12) (current design, own file).

Moved to [history](archive/locomotion-history.md#bevy-integration-sf_controller_bevy-as-built-walkers-2026-10-12).

## Action-layer changes (R11b, 2026-10-19)

Draft, awaiting owner review. The action layer ([action.md](action.md)) now decides every move and
owns jump, air and traversal timing. Only what the owner's decisions change is here; the rest of
this spec stands.

**Fixed tick.** Movers step on the fixed tick (60 Hz, the physics rate) with transform
interpolation for rendering, not in `Update` at frame rate. Reason: the chooser runs on the fixed
tick, and co-op prediction replays gameplay ticks from commands (action.md "Co-op readiness"). For
action moves the root delta comes from `sf_action` (baked root track at the action clock) on the
same tick, which removes today's one-frame root-motion handoff. Far tiers (A2/A3) may step every
second or fourth tick. This is required by the co-op net-ready rules (`../research/coop/README.md` §4 rule 1)
and supersedes physics.md "Controller" on this point; physics.md itself is a follow-up (not edited here).

**Jump and air** (R1 spec gap). Jump is set by height: launch speed from the wanted apex (mode
profile × stat band, action.md). Air control steers and brakes but never exceeds the launch's
horizontal speed (R5 adopt 9). Landing classes by fall speed (normal, roll, hard, lethal) are action
rules. Coyote time and jump buffer are action-layer timers in ticks.

**Launch** (as built 2026-10-21). `Locomotion::launch(speed)` sets the vertical speed and clears
`grounded`; `sf_action`'s `ActionOutput::launch` maps onto it one to one. While an airborne body
rises (`vertical_speed > 0`) the mover never snaps it to the ground (`rise_ballistic` in
`mover.rs`): gravity integrates exactly, a capsule sweep up stops the head and zeroes the upward
speed, and ground the step's own cast finds above the feet only keeps them out of it (a ledge met on
the way up). It lands through the normal airborne cast once descending. This is the common
controller rule: Rapier snaps to ground only when not moving up, UE `LaunchCharacter` enters
falling mode, Unity KCC `ForceUnground`. No time window is needed because snapping only runs while
`grounded` is set. Tests in `src/tests/launch.rs` cover the arc, apex and air time, a running jump,
a head bump, and a jump onto a 0.8 m box. `Locomotion` (with `GroundHit`, and `RootDelta` through a
remote derive) is serde data and round-trips through postcard.

**Momentum mover mode** (R1 adopt 9; the player in the FreeRun profile). A ground mode beside the
springs: speed builds up toward sprint along a curve instead of a spring, momentum carries through
landings and vaults (each rule's exit velocity), the turn rate falls with speed (view-turn damping),
and back-to-back jumps lose some speed (hop tax). Holden springs stay for NPCs and for the Normal
and Sneak profiles. Tuned on `flat-slopes` and `ledges`.

**Correction springs** (R8 adopt 2, Holden's "Code vs Data Driven Displacement"). The gameplay
capsule is the truth; the render body's root may sit off it while the clip catches up. The offset
decays toward zero with a halflife (position ~0.1 s, rotation slower), is **velocity-limited** (at
most ~0.5× the character's own speed, so feet don't skate at plants, starts and stops) and
**clamped** (a maximum distance and angle). Separate position and rotation dials. The same spring
hides co-op reconciliation corrections. Bevy-free math in `sf_controller`; applied to the render
transform by the Bevy shell, never fed back.

**Docked mover mode** (R5 adopt 5; ledges and ladders). `MoverMode::Docked { edge, s, side, offset }`:
- the character is on an `sf_interaction` edge chain (a ledge, or a ladder's vertical chain) at
  parameter `s`;
- gravity, ground snap and pushes are off; collision stays on;
- input inside a side cone moves `s` at the docked speed (from the clip's root distance, scaled by
  the stat band); edge ends and corners are probed ahead and stop or turn the move;
- the hang offset (hand joints vs root) comes from the clip at bake, not a constant;
- leaving is an action rule: climb up (Warp), let go (Air), drop to the ground, ladder exit.

**Context probes** (needed by action rules, built in the phases that use them): speed, vertical
speed and time-to-contact gating (R1 adopt 4, 8); a `WallAhead` query; back-ledge and landing
targets for vaults (R7 §5); state-gated probes when a rule asks; the player polled every airborne
tick. NPC gating (A0, blocked only) stays.

## Turns, starts, stops and pivots: what the wiring needs (2026-12-07; turns in place built 2026-12-08, awaiting owner ANIM-22, the rest design only)

**As built, turns in place** (`sf_controller` `body_turn.rs`, `BodyTurn`; played by `sf_controller_bevy` `interpolate`): when a standing
mover's facing goal is `anim.turn.min_deg` (60) or more from the drawn yaw, the graph state whose clip's root yaw is nearest plays once
and the drawn yaw follows that clip, scaled to the angle. The offset is in `Mover::drawn` only (so in the root `Transform`, the foot
probes, the look and hand targets), never in the tick state. It is given up, and settles with a half-life of
`anim.turn.settle_halflife_s`, when the body walks, a montage starts, the stance changes, the graph leaves the clip, or the goal moves
more than `anim.turn.slack_deg`. A turn starts only from the states the adapter lists (`TurnClipNames::from`). `Mover::turning` tells a
host to hold a gesture back, or a hand or a seat that needs the body to face something. `anim.turn.on` switches it. The offset sits on the
root, not on the body child: a ragdoll hand-back restores the child's transform, which would leave a child's offset behind.
*One turn, one clip.* A turn counts from the frame its goal is given, also while no clip may play. If the body is at most `anim.turn.slack_deg`
into it when one may, the whole turn's clip plays; further on, or after its clip was given up, it turns without one to the end. What is
left of a half turn is never a 90 (BG-254). A goal that moves by more than the slack is a new turn.
*A turn without a clip* (`TurnSteps`): the graph is fed a turn rate, which starts its turn loop, only while the body stands (it does not
move and is not told to) and the whole turn, from where it last stood still to its goal, is `anim.turn.step_deg` or more: the 20 degrees a planted
foot of the humanoid graph stays down for (`unplant_angle`). Lyra counts an angle too, its Root Yaw Offset [1], not a rate. On the rate
alone every stop a few degrees off its goal and every start of a walk played 0.1-0.2 s of the loop (BG-263). `drive.turn_rate` is as before.
*A mover that goes mid-turn* (a fight takes the body): an observer on its removal (`end_turn`) puts the graph's parameter back to 0, which
nobody else writes, and lets the feet go; the action body is drawn on from the same yaw (`ActionBody::drawn_at`) and settles by its `RenderCorrection`.
*At objects no turn clip plays* (`Mover::turns_at_once`, set by the walkers' `npc_hold::turn_at_once` during an activity, an errand, a slot use
past its search, a held prop or a use): a clip takes longer than the mover, so the hands reached from a body still 40 degrees behind. A
turn from before settles first: the reach, the lead use and the seat entry wait for `!Mover::turning`.
*Angles between the clips.* The clip nearest by ratio plays, up to `anim.turn.max_stretch` (1.55 either way); further off (a body with
only the 90s asked for a half turn) the body turns without a clip to the end. With a 90 and a 180, every angle from 60 to 180 has one.
*Planted feet.* What the clip doesn't cover goes into the planted leg, and the next step takes it out (`sf_anim_graph` `FootPlacement`,
the one owner of the feet). The controller tells the feet two things, only while a turn clip plays:
- `UpdateInputs::clip_yaw`, the clip's own turn: a planted foot pivots as the clip has it, and only the turn beyond it counts against the
  lock, up to `FootGuards::hold_angle` (35 degrees; at the worst angle, 127 degrees, the clips need 32).
- `UpdateInputs::hold_feet`, through the switches into and out of the clip: a lock goes on, place and heading, when the next state stands that
  foot within `FootGuards::hold` (0.2 of the leg) and `hold_angle`, instead of sliding to the new stance in the blend. The foot then rests
  a few centimetres off the idle's stance until its next step, through gestures too (`SlotRequest::keep_feet`, set by the mannerisms). Any
  other montage (a seat, a use, an attack) and a gait let it go, and so does a turn given up (`UpdateInputs::release_feet`).
The limits are live tunables (`anim.graph.foot.*`, over each graph's own guards when set). Nothing else sets the inputs, so the player, the walk and the small turns are as before.
*Measured* (`mw_walkers_bevy` `measure_turn_slides`, `measure_turns_in_a_row`, real clips): a planted ankle moves at most 1.2 cm at any angle from 60
to 180, both ways, joins included (was 5.4-9.1), over 200 turns in a row too; the hips are lowered by up to 1.6 cm for it. The clips' own foot pivots stay
(up to 27 degrees at left 130). Without a clip the same feet travel 24-51 cm. The female and beast skeletons have all four clips (at most 1.3 cm).
`r/skeleton.nif`, `r/dremora.nif` and `r/liche_king.nif` lack right 180 (the cook refuses the take: 12.4 cm, limit 12.0) and turn that way as
before the clips; the mirror of left 180 cooks there but slid a foot 22 cm at its join, so it is not used.

For roadmap row B4, once the owner has chosen clips. The clips, the distance curve (B1), distance-matched playback (B2a) and the stop and
pivot predictor (B2b) exist; no graph state uses them.

**Facing.** Gameplay yaw stays the mover's and turns at once; the drawn body lags it by a yaw offset, which the turn clip
pays back along its own cooked root yaw, so the offset is zero when the clip ends. This is Unreal's Lyra pattern: the
actor follows the controller, a Rotate Root Bone node counter-rotates the mesh by a Root Yaw Offset, accumulated while
idle, held during a start, blended out when moving [1]. The other way, root motion (`Drive`) turning the capsule, makes
the animation own gameplay yaw, against our rule that presentation never feeds gameplay. The offset goes in before the foot
placement op: its lock lets go past a yaw angle (animation.md "Procedural pass and IK") and must see the drawn yaw, not the
mover's. Angles between the clips' 90 and 180 degrees scale the clip's yaw ("As built").

**Stops.** The distances differ per mover, so there are two cases:
- *Path walkers:* the arrival plan stops a 1.5 m/s walk in 0.6 m and 0.9 s (`ArrivalParams`, `path.rs`). A stop entered on the
  foot-down frame travels 0.4-0.5 m (measured 2026-12-07 on the one-step takes; the 1.13-1.16 m of the `starts1` takes was
  their recipe's 1 s ramp). Measured takes are 0.41-0.46 m, so started with the braking they cover 0.68-0.77 of the mover's
  0.6 m: mostly under the 0.75-1.25x playback clamp. Started on the foot-down nearest to where the clip's own distance is left,
  the mover is at 1.24-1.31 m/s, 0.83-0.88x if both brake evenly from 1.5 m/s: inside the clamp (computed, not tried).
- *A player mover with a 0.05 s brake half-life:* 12 cm from 1.6 m/s (`2v/y`). No playback rate turns 0.4 m into that, so
  no stop clip: the step rule below puts the feet under the body. The alternative, a brake half-life near 0.18 s (0.42 m by
  the same formula), changes how the game handles: the owner's call.
Unreal adjusts play rate by distance on starts, stops and landings [1]; its page gives no clamp and no rule for a clip that
is far too long [2], so both answers above are ours.

**Graph.** New one-shot states: start, stop on the left foot, stop on the right foot, pivot, and turns by angle (a game's idle turn
states may exist already, but as loops on a turn rate). Plain transitions are enough, with no walk-turn blend node: a
small change of direction stays in the walk. Missing pieces: a transition condition on a sync marker (`down.<foot>`; `ConditionSpec::Event`
only sees clip events), fed parameters for stop distance, pivot distance and turn angle, and the walk entered at
the phase where the start ends. The other design is a motion-matching database that holds loops, pivots and stops
together [3]; it needs far more clips than we have (animation.md "Motion matching").

**Clip or step rule.** Overgrowth has a stepping rule we can learn from ([4], read 2026-12-07). In its stance, each foot has a planted
spot and a target. Past 0.1 m apart a foot lifts and travels there, `max(2, 1.5 v + 1)` steps per second, and the other may
lift only when it lands. Two things in that code matter here: the target moves with the velocity only, so a body that turns on the spot
never steps, and the foot that leads along the motion lifts first. Recommendation:

| Move | Use |
|---|---|
| Turn in place 90 and 180, walk start, path-walker stop, pivot | a clip: hips, shoulders and arms carry the move, a foot rule moves none of them |
| Turn under about 60 degrees, shuffles and small alignments, the 12 cm player stop | the step rule, with a yaw trigger added; it works from any phase of the walk |

*Sharing the feet:* one owner, `FootPlacement`. Today a lock past its unplant distance or angle is let go, and the foot
glides to the animated spot over `release` (`LegState::offset`, `sf_anim_graph/src/procedural.rs`). The step rule would be
another way to let go: the lock travels on a low arc to the animated foot's spot and plants again, one foot at a time. It is on only in idle
and stance states; a start, stop, turn or pivot clip switches it off and its contact curves decide, as now. The `Lean` op has lateral
acceleration and ground grade; it needs a forward / back acceleration term to sell a short stop. *Its biggest risk:* feet that step
under a still trunk look like a puppet's; the pelvis must shift over the standing foot, and only the owner can
judge that. Try it on one small turn in a test level first.

**Biggest risk of the clips: the pivot.** A mover with capped turn rates (`SpringParams::turn`, the player) swings its velocity round at speed
and never slows through zero, so `pivot` returns nothing and a pivot clip, which brakes, plants and leaves the other way,
has no motion to follow. It needs a mover that brakes and reverses past some angle, which is a change of feel. Spring movers (path walkers)
do pass through zero. So build in this order: turns in place, walker stops, starts, the step rule, then pivots.

Sources (opened 2026-12-07): [1] https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-in-lyra-sample-game-in-unreal-engine ;
[2] https://dev.epicgames.com/documentation/en-us/unreal-engine/distance-matching-in-unreal-engine ;
[3] https://dev.epicgames.com/documentation/en-us/unreal-engine/motion-matching-in-unreal-engine ;
[4] Overgrowth (Apache-2.0) commit 245fe48, `Data/Scripts/aschar.as` `HandleFootStance` (11746), `HandleAccelTilt` (7921).

## Hips, lean and spring (Overgrowth pass) (2026-12-08; slices 1, hips, and 2, lean, built, both on by default; 3-5 not built)

Three ideas from Overgrowth (`docs/research/overgrowth-2026-12-08.md`; commit 245fe48, Apache-2.0), checked against our ops. All of it
runs on the drawn pose, after the graph: no capsule, intent, speed, camera or hit shape changes. Read in the code unless marked *guess*
or *computed* (arithmetic on the springs, not run in the game). Files: `procedural.rs`, `instance.rs` = `sf_anim_graph/src/`.

| Idea | Verdict | Why |
|---|---|---|
| Hips follow the feet | **adapt**: a share on `FootPlacement` | ours drops the hips to the lowest foot, all the way; theirs keeps each leg's length, with no limit on reach |
| Lean with acceleration | **adopt, adapted**: new op `BodySway` | we have only a side roll of the trunk, at gain 0; theirs turns the whole body, feet included, and would pull planted feet off their locks |
| Lean with speed | **reject** | the walk, jog and sprint clips already carry the posture of their speed; more of it feeds the "hunched" complaint (ledger 2026-11-12, BG-256) |
| Spring for landing | **adopt, adapted**: a spring in the graph, kicked by the impact | a landing looks the same from any height, and a run cuts it at once |
| Spring for crouching | **reject the mechanism, take the timing** | our joins already keep speed and can be cut at any moment; only their time (0.15 s) is short |
| Spring for standing up | **reject** | seats, knockdowns and get-ups have clips; the settling joins fixed their ends (BG-257) |

### 1. Hips

**Today** (`procedural.rs:1005-1069`, humanoid `body: Lower`). Each leg's need is how far the ground moves its foot. The hips take the *lowest*
need, never rise, and are capped so every leg reaches, swinging ones too; a 0.08 s critical spring smooths it. So the lower leg keeps its length
and the upper one folds for both. Measured before the gait set (`ik-feel-diagnosis-2026-11-11.md` §7): hips 12 cm down walking up 20 degrees, 16 at 30,
28-31 running down stairs. The owner saw that as "legs spreading" (PL-7). `body: Fit` (creatures) already takes the mean.
**Theirs** (`mo.cpp:2726-2801`): hip height = mean over both legs of "where this leg has its animated length", x and z kept, 113 ms
smoothing; a hip tilt of at most 0.2 rad that is gone at 1 m/s, with the chest kept upright.

**As built** (2026-12-08, `sf_anim_graph/src/body.rs`, `procedural.rs` `foot_placement`): the design below, behind `anim.body.hips` (**on** since the owner's check, ANIM-23, 2026-12-08), with three changes the measurements forced.
- `land` (leg lengths, default 0.15, humanoid 0.3): a cap from the planted legs only made the hips jump 13-26 cm in the frame a foot landed downhill. A swinging leg's limit now
  comes back over the last `land` of its way down (the contact curve and the plant still count it in full).
- `rise_halflife` (s, default 0 = `pelvis_halflife`, humanoid 0.3): the mean of the legs moves with every step, so the hips rise slowly and drop as fast as before.
- Two springs per girdle: today's runs unchanged, the raised one beside it, and the hips take the higher of the two. One slow spring sat *lower* than today downhill.

*Measured* (`mw_graphs` `slope_walk::hips_over_the_feet`, player mover, gait clips, 60 fps; mean hip offset from the clip and bob of the body, cm, off -> on):

| | hips walk | bob walk | hips jog | bob jog | hips sprint | bob sprint |
|---|---|---|---|---|---|---|
| up 10 | -5.4 -> -4.0 | 0.96 -> **1.41** | -7.4 -> -5.1 | 1.34 -> 1.33 | -7.4 -> -3.6 | 1.17 -> **1.62** |
| up 20 | -9.8 -> -7.6 | 1.14 -> **1.51** | -14.8 -> -10.4 | 2.60 -> 1.78 | -14.8 -> -8.8 | 2.27 -> 2.28 |
| up 30 | -13.5 -> -10.5 | 1.34 -> **1.59** | -23.3 -> -16.4 | 4.21 -> 2.46 | -22.8 -> -14.7 | 3.84 -> 2.54 |
| down 20 | -7.9 -> -7.7 | 5.39 -> 5.26 | -7.6 -> -7.5 | 5.62 -> 5.53 | -10.2 -> -10.0 | 4.13 -> 3.99 |
| stairs up | -4.8 -> -2.6 | 2.05 -> **2.19** | -0.5 -> -0.3 | 1.14 -> 1.21 | 0 -> 0 | 0.90 -> 0.90 |
| stairs down | -21.8 -> -21.6 | 8.98 -> 8.89 | -30.3 -> -30.1 | 8.08 -> 8.16 | -31.5 -> -30.9 | 0.89 -> 0.84 |

Foot slide, unplants and knee flips (0) are the same in every row, the flat too. The stance knee is straighter uphill (walk up 20: 64.7 -> 57.4 degrees), the fastest knee up to 4.4 degrees a frame
faster (jog up 30). So it helps uphill and hardly downhill, where the long trailing leg is what holds the hips down. The clip's own bob is 1.2-1.3: walking uphill (and sprinting up 10 degrees) the body bobs more
than now, by 2.5-4.5 mm, so the condition of slice 1 was **not met** and the switch stayed off until the owner's look: passed on 2026-12-08, on since. Less `rise_halflife` raises the hips more and bobs more (0.0: -5.7 and 2.46 at a walk up 20);
0.6 bobs like the clip (1.23) and gains 0.7 cm.

**Design.** Two fields on `FootPlacement`, both defaulting to today's behaviour:
- `keep_length` (0-1, default 0): how far the hips go from today's goal to the new one. New goal = the mean height at which each leg has its
  animated length, under a cap from the **planted** legs only (a swinging foot that is too far is pulled in by the clamp at `:1098`).
- `stretch` (0-1, default 1, full reach): the share of what a planted leg has left to straight that it may use. Without it the knee
  snaps straight at each push-off. Same meaning as `guards.extension`, for the stance leg.

The new goal is never below today's (`max` of the two), so the hips can only come up from where they are now. The humanoid sets
`max_rise: 0.0`: hips never above the clip's, so a sitter whose feet rest on something is not lifted off the seat, and flat ground stays
as now but for a lock that pulls a leg to its full length. *Where it will show:* slopes, stairs, sneaking, any bent-knee pose. *Where it won't:* a person standing straight
with one foot on a lower step, whose long leg has nothing left to give.
**Foot locks** are untouched (hips are fitted after the targets are chosen). **Trunk IK** runs later and pins the placed feet, so it starts
from better hips; BG-262 is neither helped nor hurt on flat ground. Straighter legs come closer to BG-264's knee flip: the slice counts flips.
**Hip tilt** is its own later slice (`tilt: (share, max, fade_from, fade_to, counter)`): the existing `roll` turns the trunk along and has no
counter for a biped, and its 0.6 rad limit is a literal (`:1047`) that becomes a field then.

### 2. Lean

**As built** (2026-12-08, `sf_anim_graph/src/body.rs` `body_sway`, `AnimDrive::sway` in `sf_anim_bevy`): the design below, behind `anim.body.lean` (**on** since the owner's check, ANIM-23, 2026-12-08), strength `anim.body.lean_scale`. Changes:
- An NPC's graph is never told `on_ground`, so its mover takes the lean away (`AnimDrive::sway` 0) while it falls, swims or flies.
- Only **standing** feet are kept. A foot in mid-swing goes with the body and comes back to its place over the last `land` (share of the leg, default 0.15) of its way down, or by its contact curve:
  keeping all of them pulled the hips down 4.0 / 6.9 cm at a jog / sprint start (now 0.7 / 0.5).
- `max` and `accel_halflife` have no default in the code: a graph that leans has to say them.
- In a steady bend the lean points a little forward of inward, because its two filters lag behind the turning body (28 degrees at a turn of 115 degrees a second).

*Measured* (`mw_graphs` `slope_walk::sway::lean_into_starts_stops_and_turns`, player mover, gait clips, flat, 60 fps; peak lean in degrees, the rest off -> on):

| | lean | hip jolt, cm | fastest knee, degrees a frame | slide, cm/s |
|---|---|---|---|---|
| walk start | 1.8 forward | 0.25 -> 0.25 | 13.9 -> **14.7** | 19.0 -> 19.0 |
| walk stop | 1.9 back | 0.29 -> 0.29 | 15.9 -> 15.9 | 18.6 -> 18.6 |
| jog start | 3.8 forward | 0.63 -> 0.63 | 14.5 -> **15.8** | 51.9 -> 51.9 |
| jog stop | 3.9 back | 0.75 -> 0.74 | 14.1 -> 14.0 | 19.6 -> 19.6 |
| jog, bend of 60 / 120 degrees a second | 2.1 / 3.0 inward | 0.71 / 0.70, same | 10.1, same | 14.3 -> 14.3 / 40.1 -> 39.7 |
| jog, straight back | 4.3 | 0.65 -> 0.65 | 10.1 -> 10.1 | 61.5 -> **62.4** |
| sprint start | 4.4 forward | 0.90 -> **1.16** | 20.1 -> 20.0 | 95.5 -> 83.6 |
| sprint stop | 4.4 back | 0.46 -> 0.48 | 11.3 -> **12.0** | 25.4 -> 25.4 |

Steady speeds: no lean, nothing changes. The head keeps at most 0.4 degrees; knee flips (0) and unplants are the same. "Off" is bit for bit the graph without the op (tested).
The sprint start: the jolt is one frame (0.23 s), as the trailing foot leaves the ground with the hips further forward. It is not the op's own drop (with `max_drop: 0` it is 1.17).
At the next step (0.62 s) the foot locks one frame *earlier* with the lean, so it stands up to 59 mm from where it stands without: it slides less, not more.
Not found: a setting without the jolt. "On only if nothing gets worse" was not met, so it stayed off until the owner's look: passed on 2026-12-08, on since. The cost (`anim/evaluate_cpu/ms`) is not measured.

**Today** (`procedural.rs:608-621`). `Lean` rolls chest, upper chest and neck by side acceleration (`gain`) and pitches them by the slope. Nothing
looks at forward or back acceleration. The gain went to 0 with the slope lean: the builder says "No turn roll (gain 0)" with no test behind it
(`mw_graphs/src/build.rs:1239` before 19daf5c6; now `gain: 0.0` in `mw_humanoid.animgraph.ron:570`), and no ledger line says it was tried and refused. What was refused is the *slope* pitch, too strong and with the head hanging
(PL-7), now small and confirmed (PL-10): it stays as it is. The op runs after the feet and may not turn the hips, as the thighs hang off them.

**A clean acceleration.** Both hosts feed the mover's spring state (`avatar.rs:347`, `sf_controller_bevy/src/lib.rs:1146`): a value per tick, with
peaks over 30 m/s² at a jog start (*computed*), read once per frame, so part of a push is missed at 30 fps. The op ignores it and uses
the drawn velocity it already gets: `a = k (v - v_slow)`, with `v_slow` a low-pass of `v` at rate `k`, turned by `moved.yaw` each update. That is exactly
the low-passed acceleration Overgrowth computes, without a difference of two frames, the same at any frame rate, and the same for
player, NPC and creature. A steady speed, also of a ship underfoot, gives 0.

**Design: op `BodySway`, after `StrideWarp`, before `FootPlacement`.** It moves and turns the root girdle, then solves the legs back to where the
feet were, so the locks and the ground see unchanged feet. Feet stay and the body leans over them, which next to the feet is the same
picture as their turn about the centre of mass. `pivot` says where: 0 the ground, 1 the hips (trunk only). The angle saturates softly (`max · tanh(gain · a / max)`), so a
hard start never hits a wall. Hips that move forward ask more of the trailing leg: the drop goes through `StrideWarp`'s held need (no bob per step).
The head is turned back like `Lean`'s `counter`.
The goal is 0 in the air (`gate`), and while a montage plays in an **unmasked** slot (attack, roll, seat, chair, use): that clip owns the body. A drink in the
upper slot keeps the lean. In first person the host feeds `AnimDrive::sway` 0: the eye is fixed, and a leaning chest would come into it.
*Computed* with the numbers below: jog start 3.8 degrees, peak after 0.3 s; walk start 1.8; jog stop 3.9 back; jogging round a bend at 60 / 120 degrees a second
2.1 / 3.5; an NPC starting or stopping a walk about 1. Overgrowth's own numbers would give 11 at our jog start, since our player speeds up faster.

### 3. Spring

**Landing today.** `jump` / `fall` go to `land` (Morrowind's `Jump@tail`) over 0.1 s on any touchdown, a run leaves it at once and other states when it ends
(`mw_humanoid.animgraph.ron:475-480`). The rules have impact bands (`sf_action/src/base_rules.ron:38-55`) but no look per band. So a 1 m hop and a 4 m drop
look the same, and a running landing shows nothing. Overgrowth snaps to a full crouch whatever the fall; ALS keeps the fall speed "for the landing strength" [5].
**Design.** A `springs` table in the graph, next to `params` and `joins`: one damped value each, with a `goal` (number or parameter), `frequency`, `damping` and an
optional `impact` kick. Its value reads like a Float parameter of that name anywhere a `ValueSpec` goes (a blend space, a layer weight, an op). `BodySway` takes
one as `drop`: hips down by that share of the leg, feet kept, plus `bend` radians of trunk per unit. It works over any clip, the run included, so
it adds to the landing clip instead of replacing it. Below 0 (the rebound) the hips rise only as far as the legs reach.
The impact is a new one-shot input, `AnimDrive::impact` (m/s, kept until an update takes it). The player's feed sets it when its debounced `on_ground` comes back, from
`ActionState::body.air_vspeed` (`sf_action/src/state.rs:75`): no second landing rule, none in water, none for a step-down miss. Fighters promoted from NPCs share that feed. Plain
walkers never leave the ground in their graph (nobody feeds them `on_ground`), so they have no landing to soften.
*Computed*, 0.88 m leg: drop from 1 m (6 m/s) 7 cm, at 9 m/s 12, at 12 m/s 14, deepest after 0.10 s, gone in about half a second.

**Crouch today** is a state switch, `idle` to `sneak_idle`, by the `gait` join of 0.15 s. Driving it by the spring as a blend coordinate would play both poses' clips all the
time and split the sneak from the state machine that owns stances, for a 7 % overshoot. A `crouch` join of 0.3 s gives the ease (*guess*; their spring
first reaches the crouch after about 0.27 s, *computed*). The game's crouch itself stays instant. A crouch pose on a spring stays possible in data: `goal: "sneaking"`.

### Data

Everything is in the body's graph file (`bevyrrowind/base/animation/graphs/mw_humanoid.animgraph.ron`); a dev build reloads it on save (the animation restarts), a mod
replaces the file. All numbers are *guesses* for the owner to judge, except frequency (Overgrowth's 1.74 Hz).

```ron
springs: { "land_dip": (goal: 0.0, frequency: 1.74, damping: 0.8, impact: Some((over: 2.0, gain: 0.5, max: 4.0))) },
joins: { ..., "crouch": (time: 0.3, settle: false) },
procedural: [ SpeedMatch(..), StrideWarp(..),
  BodySway(pelvis: Rig("hips"),
    lean: Some((forward: 0.0087, back: 0.0087, side: 0.0087,  // rad per m/s2 (0.5 degrees)
                max: 0.087, pivot: 0.0, accel_halflife: 0.113, halflife: 0.06,
                by_speed: [(0.0, 1.0)])),                     // (m/s, share): a stronger or weaker lean per gait
    drop: Some((value: "land_dip", max: 0.25, bend: 0.6)),
    counter: [(Rig("head"), 0.9)], gate: Some("on_ground"), max_lod: 1),
  FootPlacement(.., keep_length: 1.0, stretch: 0.5, land: 0.3, rise_halflife: 0.3, guards: (.., max_rise: 0.0)), Lean(..), .. ]
```

| To change or add | Edit, no compile |
|---|---|
| Strength, limit, time of any of the three | the line above in the graph file |
| More lean in the sprint than in the walk | `by_speed` |
| Lean or landing dip for creatures | a `BodySway` line in `mw_creature.animgraph.ron` (`side` only for four legs); `hips` and legs come from the rig. Every creature shares that graph: one species alone needs its own graph |
| A crouch, bow or flinch on a spring | a `springs` entry and a node or op that names it |

New fields have serde defaults that leave other graphs as they are; `springs` defaults to empty. The compiled format number goes up, so one bake. Live switches for the
scene, over every graph, as `FootPlacementTuning` does: `anim.body.hips`, `.lean` (bool, on), `.dip` (bool, not built) and `.lean_scale`, `.dip_scale` (0-2, default 1); `Dev`, `Presentation`, in the
catalogue, registered beside `add_foot_tunables`. No content name in Rust.

**What the graph's notation must be able to say** (crouch only; the rest is ops and one table): no new state, two transitions that win over the general
ones, with the same conditions: from `idle`, `turn_left`, `turn_right` to `sneak_idle`, and back, with `blend: Join("crouch")`. Plus the top-level `springs` map.

### Slices (each a commit with its test; one builder, one context)

1. **Hips (built 2026-12-08, on by default):** `keep_length`, `stretch`, switch, humanoid numbers, and the level, kit and scene below. Tests: defaults bit-identical; never below today's hips, never over the
   planted legs' limit. Measured with `slope_walk player_ik_vs_walkers`, off / on. It ships on only if the hips come up on slopes or stairs without more foot
   slide, knee flips or bob per step; else it stays behind its switch, with a ledger line.
2. **Lean (built 2026-12-08, on by default):** `BodySway` with `lean`, `AnimDrive::sway`, switch. Tests: toward the acceleration on all four sides, 0 at steady speed, same at 30, 60 and 150 fps, standing feet (contact over 0.99) kept to
   1 mm on the flat, 0 under a full-body montage, the mover's state identical on and off.
3. **Landing (not built; a later session, owner 2026-12-08):** `springs`, `AnimDrive::impact`, `drop`, switch. Tests: the dip grows with the impact, one kick per touchdown at any frame rate, none under `over`, in water or on stairs;
   a made-up spring name drives a blend space.
   → **owner's look** at 1 and 2 comes first, rough; then at 3.
4. **Crouch join (not built; same session as 3):** data only, once transitions are written by hand in the graph file.
5. *After the look, if 1 passed:* hip tilt for standing on uneven ground; then creatures (one data line and a look).

Cost: one more two-bone solve per leg while the sway is not 0, none standing still; still unmeasured (`anim/evaluate_cpu/ms`).

### The owner's check: scene `level-body-lab`

Built with slices 1 and 2: the level, Alt+5, Alt+6, the lean's slider and questions 1, 2 and 4 (ANIM-23). Alt+7, its slider and question 3 come with slice 3.

Level `body-lab.ron`, the player only, noon, clear, no scene camera, so it starts as the player in third person: a flat 40 m floor, a 20 degree ramp, comfortable stairs (0.15 / 0.30), platforms of 1, 2 and 4 m
to jump from. Kit `body-lab.kit.ron`, keys already free in other kits (TK-6 tests them): **Alt+5** hips, **Alt+6** lean, **Alt+7** landing; sliders for lean and landing strength in the
panel. One line on screen names what is on. A headless test proves that each switch changes the drawn pose and that the player gets up and off the platforms. Questions:
1. Up and down the ramp and stairs: with Alt+5 on, does the walk look less crouched, with the feet still on the ground?
2. Start, stop and turn at a jog: with Alt+6 on, does the body lean into it without looking drunk or stiff?
3. Jump down from 1, 2 and 4 m, standing and running: with Alt+7 on, does the landing carry weight, and more from higher up?
4. Do the controls feel exactly the same with everything on and off?

**Not settled:** whether the dip doubles the landing clip's own bend (look at question 3 from a standstill); sway on a moving ship (the player's velocity is of the drawn root, base included);
Unreal's pelvis modes (all legs, planted legs, front leg uphill) are known from a search excerpt of Epic's `EPelvisHeightMode` page only, whose text did not load.
Source: [5] ALS-Community (`main`, opened 2026-12-08) `ALSCharacterAnimInstance.cpp:668`; its sister ALS-Refactored b754d6f `AlsAnimationInstance.cpp:829-917` leans by acceleration over its maximum, forward and side, clamped and damped, with no speed term on the ground.

## Industry comparison

J9 (industry-audit.md), 2026-10-12, docs research only (`.sessions/j9m3.md`).

| Technique | What shipped engines do | Us | Verdict |
|---|---|---|---|
| Capsule mover | UE Character Movement Component: floor finding, step-up, walkable slope, root motion from montages applied by the component; Unity `CharacterController` (slope limit, step offset); Creation Engine: Havok character proxy (unverified detail); OpenMW: its own movement solver over Bullet shapes (collision shape type: axis-aligned box by default, rotating box or cylinder) | `KinematicMover`: probe-based ground snap, step up/down, slope limit, slide with a head-on wall stop (Godot `wall_min_slide_angle`) | **match**; M4 swaps in a physics capsule as planned |
| Animation-aware trajectory | Clavet (*For Honor*), UE GASP and Pose Search trajectories, Holden's spring-damper prediction | five predicted points from the same springs | **match** |
| Root motion handoff | UE: the movement component consumes the montage's root motion next tick; Unity `OnAnimatorMove` | the mover consumes last frame's `Drive` delta | **match** (one frame latency, the norm) |
| Turn toward movement | OpenMW "turn to movement direction" (lower body turns on side and diagonal moves, head follows the view) and "smooth movement"; UE orientation warping | `desired_facing` + `OrientationWarp` (animation.md) | **match** |
| **Local avoidance between characters** | UE: **RVO** avoidance inside the Character Movement Component (agents only, no navmesh) or the **Detour Crowd** manager (adaptive RVO sampling plus path-corridor optimization, navmesh-aware, slower); use one, not both. Unity: `NavMeshAgent` avoidance with quality levels (`obstacleAvoidanceType`) and `avoidancePriority` 0–99 (default 50; an avoiding agent ignores lower-priority agents). OpenMW: "NPCs avoid collisions" (evasion maneuvers, default off) and "NPCs give way" (standing NPCs step aside for moving ones, default on) | ORCA on the intent's desired velocity before the springs (`sf_controller::avoid`, from the paper), player non-reactive, idle NPCs give way, opposing pairs yield by priority or a heading rule, keep-right bias, per-frame spatial hash; the radius push stays as the overlap fallback | **match (G2 resolved 2026-10-12, M3-b)**: head-on passes with a 4.3 cm gap; 4 + 4 agents swap through a 1.5 m doorway in 13.2 s; 150 agents 0.054 ms (street) to 0.087 ms (dense square) single-thread. `dodgy_2d` 0.5.5 evaluated, not taken (glam 0.29 + rand 0.9 duplicates, random tie-break, per-call allocation, slack split by responsibility): "Local avoidance (ORCA)". Not built: Detour-Crowd-style path-corridor optimization and wall segments in the solver (navmesh, M7). `landmass` stays an M7 candidate |
| Movement LOD | UE: distant AI can walk on the navmesh instead of sweeping collision (`NavWalking`, unverified detail); Creation Engine process levels; OpenMW stops AI, animation and physics past "actors processing range" | open question 1 (A3 walkers on terrain height only) | **match** in plan |
| Stop and pivot prediction | UE's locomotion library predicts the ground-movement stop location from the movement component's braking (feeds distance matching; unverified function name) | trajectory points only | **GAP (P2)**: the springs give the stop point in closed form (a critically damped spring's remaining displacement; `PathFollower` arrival uses it since R3-2); the animation side needs it only with distance matching (animation.md open question 5). Open question 4 |
| Batched ground probes | UE sweeps per character on the game thread; Mass batches by processor | one batched probe stage per frame for every consumer | **match**, ahead of per-character sweeps |

Sources (checked 2026-10-12):
- UE avoidance (RVO vs Detour Crowd): https://dev.epicgames.com/documentation/en-us/unreal-engine/using-avoidance-with-the-navigation-system-in-unreal-engine ; https://dev.epicgames.com/documentation/unreal-engine/API/Runtime/AIModule/FCrowdAvoidanceConfig
- `dodgy_2d`: https://lib.rs/crates/dodgy_2d ; https://docs.rs/dodgy_2d ; RVO2: https://gamma.cs.unc.edu/RVO2/documentation/2.0/whatsnew.html ; `landmass`: https://docs.rs/crate/landmass/0.9.2
- (orca, 2026-10-12) `dodgy_2d` 0.5.5 manifest and `src/lib.rs` (glam 0.29.1, rand 0.9.1, `rand::random()` for zero-length relative positions, `Vec<Line>` per call): https://docs.rs/crate/dodgy_2d/0.5.5/source/ ; Unity `avoidancePriority`: https://docs.unity3d.com/ScriptReference/AI.NavMeshAgent-avoidancePriority.html ; `obstacleAvoidanceType`: https://docs.unity3d.com/ScriptReference/AI.NavMeshAgent-obstacleAvoidanceType.html ; ORCA paper: van den Berg, Guy, Lin, Manocha, "Reciprocal n-Body Collision Avoidance", Robotics Research (ISRR 2009), Springer STAR 70, 2011, pp. 3-19
- OpenMW game settings (processing range, turn to movement direction, NPCs avoid collisions, give way, collision shape type): https://openmw.readthedocs.io/en/latest/reference/modding/settings/game.html
- UE Motion Warping and Distance Matching: see animation.md "Industry comparison"

**Unverified**: UE `NavWalking` behavior and the stop-location prediction
function name (from memory); Unity `obstacleAvoidanceType` levels (only "quality vs cost" documented);
Havok character proxy in Creation Engine games.

## Open questions

1. Whether R1 visual-only NPCs (frozen per streaming.md) should keep
   walking short loops for life at distance (cheap: A3 tier, no probes,
   terrain height only), or stand.
2. Collision shapes for legacy models without collision geometry: LOD1
   triangles or convex decomposition (M4 decides; M3 uses triangles).
3. Sliding down steep slopes and pushing between characters: M4's physics
   controller, or the kinematic mover if M3's crowd shows the need.
4. Local avoidance: **resolved** 2026-10-12 (M3-b, "Local avoidance (ORCA)" above): it lives
   in `sf_controller` (UE puts RVO in the movement component), on the intent's desired
   velocity, with a per-frame spatial hash of the characters. Stop and pivot points: **built 2026-11-26 (B2b)**,
   `sf_controller/src/stop.rs` (`stop_offset` = a/y² + 2v/y with the brake half-life, `stop_time`, `pivot`; the
   rate-capped mode has no pivot: it turns at speed).
