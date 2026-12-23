//! Level step lists (MQ19 capability scene, `docs/specs/test-levels.md` "Step lists"; spec
//! `bevyrrowind/docs/specs/motion-quality.md` MQ19): a level actor with `steps` runs them in order,
//! back to back, then again from the first (`sf_level::Step`): walk to a spawn, play a graph slot clip
//! on the whole body, stand.
//!
//! - **Walk** (fixed tick, after the reactions and the corridor as `actors::drive`): a one-node
//!   `PathFollower` to the spawn, standing `wait` seconds there facing the spawn's way.
//! - **Play** (each frame, after the animation's `Evaluate`): the clip is the humanoid graph's slot
//!   clip of that name ([`slot_clip`]), played once (or looped for `hold` s) in the full-body montage
//!   slot. The actor is `Held` while it plays: the clip's root track moves it, no walker, no ground
//!   probe (a bed's collider would lift it), its root `Transform` written here. The root starts on
//!   the step's spawn (`at`) or where the actor stands, and follows `anchor * root_at(t)`
//!   ([`root_pose`]), scaled by the body. Generated takes are re-based on their first frame's hips at
//!   the cook (`root_from_pelvis`), so a piece's start is where the previous piece ended; a level
//!   places furniture from the first piece's start (proven per level by a headless test).
//! - **Joins.** Each piece starts the frame before the previous one ends (one frame's lead), so no
//!   frame of anything else plays between them. One log line per join ([`join_line`]): the largest
//!   joint rotation between the outgoing pose and the incoming clip's first frame, and the root jump
//!   when `at` places the actor (`life steps: <actor> join <from> -> <clip>: ...`).
//! - **Feet** (`feet: true` on the actor, MQ25 creature lab): the held body keeps its ground
//!   samples (`HeldGrounded`) and each frame's root move goes into the animator's `moved`
//!   ([`root_moved`]), so foot placement locks planted feet in the world while the clip's root
//!   carries the body (one frame behind the placement: a frame's change of speed, sub-millimetre
//!   at a steady walk).
//! - **Missing clip.** A name the graph has no clip for: a log warning, a red label above the actor
//!   naming it (until the list comes back to that step and finds it), then `hold` seconds standing
//!   and the next step. Never another clip in its place.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::Arc;

use bevy::gizmos::config::GizmoConfigStore;
use bevy::prelude::*;
use sf_anim::{Clip, LocalPose, RootDelta, RootMotionMode};
use sf_anim_bevy::{AnimSystems, Animator};
use sf_anim_graph::slot::LOOP_FOREVER;
use sf_anim_graph::{MontageClip, MontageId, SlotId, SlotRequest};
use sf_character_bevy::Characters;
use sf_controller::{Gait, LocomotionIntent, MotionState, PathFollower, PathMode, PathNode};
use sf_controller_bevy::{ControllerSystems, Held, HeldGrounded, MoveIntent, Mover};
use sf_coords::WorldPos;
use sf_level::{Level, Step, next_step};

/// Height of the missing-clip label above the feet, metres (above a standing head).
// tunables: const (layout: dev-only label placement in a test level, not gameplay)
const LABEL_LIFT_M: f32 = 2.2;
/// Text height of the missing-clip label, metres.
// tunables: const (layout: dev-only label size in a test level, not gameplay)
const LABEL_TEXT_M: f32 = 0.14;

/// Where a clip's root starts: a feet position and a mover yaw (0 faces +Z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub pos: WorldPos,
    pub yaw: f32,
}

impl Anchor {
    /// A level spawn's anchor: its point, and the yaw a character spawned there faces (the spawner
    /// turns the placement by the content's `turn`, as `actors::LevelActorSpawner` does).
    #[must_use]
    pub fn of_spawn(spawn: &sf_level::Spawn, turn: Quat) -> Self {
        Self { pos: WorldPos::from_f64(spawn.at.as_dvec3()), yaw: Mover::yaw_of(Quat::from_rotation_y(spawn.yaw.to_radians()) * turn) }
    }
}

/// The root at clip time `t` of a piece started on `anchor`: the clip's root track (`root_at`, in
/// the frame the character faces +Z in at frame 0) turned by the anchor's yaw and scaled by the body.
#[must_use]
pub fn root_pose(anchor: Anchor, scale: Vec3, (offset, yaw): (Vec3, f32)) -> Anchor {
    Anchor { pos: anchor.pos.offset(Quat::from_rotation_y(anchor.yaw) * (offset * scale)), yaw: anchor.yaw + yaw }
}

/// The graph's slot clip named `name` and its index, if the bake has one.
#[must_use]
pub fn slot_clip(animator: &Animator, name: &str) -> Option<(u16, Arc<Clip>)> {
    let index = animator.asset.graph.slot_clip(name)?;
    Some((index, Arc::clone(animator.asset.clips.get(usize::from(index))?)))
}

/// The largest joint rotation between two poses, degrees, and its joint index.
#[must_use]
pub fn largest_rotation(a: &LocalPose, b: &LocalPose) -> Option<(f32, usize)> {
    (0..a.len().min(b.len()))
        .map(|j| (a.get(j).rotation.angle_between(b.get(j).rotation).to_degrees(), j))
        .max_by(|x, y| x.0.total_cmp(&y.0))
}

/// The join log line (module docs).
#[must_use]
pub fn join_line(actor: &str, from: &str, clip: &str, pose: Option<(f32, &str)>, root_m: f32, yaw_rad: f32) -> String {
    let pose = pose.map_or_else(|| "pose not evaluated".to_owned(), |(deg, joint)| format!("pose {deg:.1} deg max ({joint})"));
    format!(
        "life steps: {actor} join {from} -> {clip}: {pose}, root {:.1} cm, yaw {:.1} deg",
        root_m * 100.0,
        wrap(yaw_rad).to_degrees().abs()
    )
}

/// How the root moved from `from` to `to`, in `from`'s character frame and the unscaled body's
/// units (the animator's `moved`: what keeps foot locks planted in the world).
#[must_use]
pub fn root_moved(from: Anchor, to: Anchor, scale: Vec3) -> RootDelta {
    let world = from.pos.delta_f32(to.pos);
    let local = Quat::from_rotation_y(-from.yaw) * world / scale;
    RootDelta { translation: local, yaw: wrap(to.yaw - from.yaw), tilt: Vec2::ZERO }
}

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(2.0 * PI) - PI
}

/// The level's spawns, by lower-case name.
#[derive(Resource, Clone, Default)]
struct StepSpawns(HashMap<String, sf_level::Spawn>);

impl StepSpawns {
    fn anchor(&self, name: &str, turn: Quat) -> Option<Anchor> {
        self.0.get(&name.to_ascii_lowercase()).map(|s| Anchor::of_spawn(s, turn))
    }
}

/// A clip playing (a `Play` step).
struct Playing {
    montage: MontageId,
    slot: SlotId,
    clip: Arc<Clip>,
    anchor: Anchor,
    hold: Option<f32>,
    elapsed: f32,
    prev_t: f32,
    /// Where the root was placed last frame (the `moved` of a body with its feet on).
    placed: Anchor,
}

enum Phase {
    /// Begin step `index` (a `Walk`/`Wait` on the next tick, a `Play` on the next frame).
    Start,
    Walk(PathFollower),
    /// Standing this many more seconds (`Wait`, or a missing clip's `hold`).
    Stand(f32),
    Play(Playing),
}

/// A level actor's step list and where it is in it.
#[derive(Component)]
pub struct StepScript {
    steps: Arc<[Step]>,
    actor: String,
    index: usize,
    phase: Phase,
    /// The label of the step that ran last (the join's "from").
    last: String,
    /// Clips found missing, shown above the actor until their step finds them.
    missing: Vec<String>,
    /// Whether this script holds the body (`Held`, asked through commands).
    held: bool,
    /// Foot placement stays on while held (the actor's `feet`).
    feet: bool,
}

impl StepScript {
    #[must_use]
    pub fn new(steps: Arc<[Step]>, actor: String) -> Self {
        Self { steps, actor, index: 0, phase: Phase::Start, last: "spawn".to_owned(), missing: Vec::new(), held: false, feet: false }
    }

    /// Keeps foot placement on while a `Play` step holds the body (the level actor's `feet`).
    #[must_use]
    pub fn with_feet(mut self, feet: bool) -> Self {
        self.feet = feet;
        self
    }

    /// The clips shown missing.
    #[must_use]
    pub fn missing(&self) -> &[String] {
        &self.missing
    }

    /// The step running now.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    fn step(&self) -> Option<&Step> {
        self.steps.get(self.index)
    }

    fn advance(&mut self) {
        if let Some(s) = self.step() {
            self.last = s.label();
        }
        self.index = next_step(self.index, self.steps.len());
        self.phase = Phase::Start;
    }
}

/// Adds the step runner when one of the level's actors has a step list.
pub fn add(app: &mut App, level: &Level) {
    if !level.actors.iter().any(|a| a.steps.is_some()) {
        return;
    }
    let spawns = level.spawns.iter().map(|s| (s.name.to_ascii_lowercase(), s.clone())).collect();
    app.insert_resource(StepSpawns(spawns))
        .add_systems(
            FixedUpdate,
            walk_and_stand
                .in_set(ControllerSystems::Drive)
                .after(sf_nav_bevy::NavSystems::Corridor)
                .after(mw_walkers_bevy::reaction::ReactionSystems::Apply),
        )
        .add_systems(PostUpdate, play.after(AnimSystems::Evaluate).before(TransformSystems::Propagate))
        .add_systems(
            PostUpdate,
            draw_missing.after(TransformSystems::Propagate).run_if(resource_exists::<GizmoConfigStore>),
        );
}

fn turn(characters: Option<&Characters>) -> Quat {
    characters.map_or(Quat::IDENTITY, |c| c.content().placement_rotation())
}

/// `Walk` and `Stand` phases, and the start of `Walk` and `Wait` steps (fixed tick).
#[allow(clippy::needless_pass_by_value)]
fn walk_and_stand(
    time: Res<Time>,
    spawns: Res<StepSpawns>,
    characters: Option<Res<Characters>>,
    mut actors: Query<(&Mover, &mut MoveIntent, &mut StepScript, Option<&mw_walkers_bevy::performer::WalkerBody>)>,
) {
    let dt = time.delta_secs();
    let turn = turn(characters.as_deref());
    for (mover, mut intent, mut script, body) in &mut actors {
        if body.is_some_and(mw_walkers_bevy::performer::WalkerBody::aborted) {
            continue;
        }
        let script = &mut *script;
        if matches!(script.phase, Phase::Start) {
            match script.step() {
                Some(Step::Walk { to, speed, run, wait }) => {
                    let Some(anchor) = spawns.anchor(to, turn) else {
                        script.advance();
                        continue;
                    };
                    let node = PathNode { wait: *wait, facing: Some(anchor.yaw), ..PathNode::at(anchor.pos) };
                    let mut f = PathFollower::new(vec![node], PathMode::Once, *speed).for_mover(&mover.params);
                    f.gait = if *run { Gait::Run } else { Gait::Walk };
                    script.phase = Phase::Walk(f);
                }
                Some(Step::Wait { seconds }) => script.phase = Phase::Stand(*seconds),
                _ => continue,
            }
        }
        match &mut script.phase {
            Phase::Walk(f) => {
                let out = f.update(mover.loco.position, dt);
                intent.0 = out.intent;
                if out.finished {
                    script.advance();
                }
            }
            Phase::Stand(left) => {
                intent.0 = LocomotionIntent { desired_facing: Some(mover.loco.motion.yaw), ..LocomotionIntent::IDLE };
                *left -= dt;
                if *left <= 0.0 {
                    script.advance();
                }
            }
            Phase::Start | Phase::Play(_) => {}
        }
    }
}

/// Puts the mover's root at `at` (no slide: snapped) and its `Transform` there.
fn place(mover: &mut Mover, transform: &mut Transform, at: Anchor) {
    mover.loco.position = at.pos;
    mover.loco.motion = MotionState::facing(at.yaw);
    mover.loco.height_offset = 0.0;
    mover.loco.height_offset_velocity = 0.0;
    mover.snap();
    let (translation, rotation) = mover.root_transform();
    transform.translation = translation;
    transform.rotation = rotation;
}

/// Gives the body back to its mover (and the processing range, which wakes it).
fn release(commands: &mut Commands, entity: Entity, script: &mut StepScript) {
    if script.held {
        commands.entity(entity).try_remove::<(Held, HeldGrounded, sf_controller_bevy::Dormant)>();
        script.held = false;
    }
}

/// `Play` steps: start them, move the root along the clip, end them (each frame, after `Evaluate`).
#[allow(clippy::needless_pass_by_value, clippy::too_many_lines)]
fn play(
    mut commands: Commands,
    time: Res<Time>,
    spawns: Res<StepSpawns>,
    characters: Option<Res<Characters>>,
    mut actors: Query<(Entity, &mut Mover, &mut Transform, &mut StepScript)>,
    mut animators: Query<&mut Animator>,
) {
    let dt = time.delta_secs();
    let turn = turn(characters.as_deref());
    for (entity, mut mover, mut transform, mut script) in &mut actors {
        let Some(mut animator) = mover.animator.and_then(|a| animators.get_mut(a).ok()) else { continue };
        let script = &mut *script;
        // A step that ends this frame may start the next one at once (a piece after a piece).
        'step: {
            if let Phase::Play(p) = &mut script.phase {
                let status = animator.instance.montage(p.slot).filter(|m| m.id == p.montage);
                p.elapsed += dt;
                let t = status.map_or(p.clip.duration, |m| m.time);
                if t + 1e-4 < p.prev_t {
                    // A held loop wrapped: its root goes on from the end of the last pass.
                    p.anchor = root_pose(p.anchor, mover.body_scale, p.clip.root_at(p.clip.duration));
                }
                p.prev_t = t;
                let root = root_pose(p.anchor, mover.body_scale, p.clip.root_at(t));
                place(&mut mover, &mut transform, root);
                if script.feet {
                    let moved = root_moved(p.placed, root, mover.body_scale);
                    animator.drive.moved = animator.drive.moved.then(moved);
                }
                p.placed = root;
                let ended = status.is_none() || Step::play_done(p.hold, p.clip.duration, if p.hold.is_some() { p.elapsed } else { t }, dt);
                if !ended {
                    break 'step;
                }
                let next = &script.steps[next_step(script.index, script.steps.len())];
                if !matches!(next, Step::Play { .. }) {
                    if p.hold.is_some() {
                        let blend = SlotRequest::new(MontageClip::Bound(0)).blend_out;
                        let a = &mut *animator;
                        a.instance.stop_slot(&a.asset.binding(), p.slot, blend);
                    }
                    release(&mut commands, entity, script);
                }
                script.advance();
            }
            let Phase::Start = script.phase else { break 'step };
            let Some(Step::Play { clip, at, hold }) = script.step().cloned() else { break 'step };
            let Some((index, found)) = slot_clip(&animator, &clip) else {
                warn!("life steps: {} step {}: no clip {clip:?}: marker shown, no other clip played", script.actor, script.index);
                if !script.missing.contains(&clip) {
                    script.missing.push(clip.clone());
                }
                release(&mut commands, entity, script);
                script.last = clip;
                script.phase = Phase::Stand(hold.unwrap_or(0.0));
                break 'step;
            };
            script.missing.retain(|m| *m != clip);
            let here = Anchor { pos: mover.loco.position, yaw: mover.loco.motion.yaw };
            let anchor = at.as_deref().and_then(|s| spawns.anchor(s, turn)).unwrap_or(here);
            let a = &mut *animator;
            let mut first = LocalPose::new(0);
            found.sample(0.0, &mut first, None);
            let skeleton = &a.asset.skeleton;
            let pose = a.output.posed.then(|| largest_rotation(&a.output.pose, &first)).flatten();
            let jump = here.pos.delta_f32(anchor.pos).length();
            info!("{}", join_line(&script.actor, &script.last, &clip, pose.map(|(d, j)| (d, skeleton.name(j))), jump, anchor.yaw - here.yaw));
            let Some(slot) = a.asset.graph.slot(mw_graphs::names::slots::FULL) else {
                warn!("life steps: {}: the graph has no full-body slot", script.actor);
                script.phase = Phase::Stand(hold.unwrap_or(0.0));
                break 'step;
            };
            let req = SlotRequest {
                root_motion: RootMotionMode::Ignore,
                loops: if hold.is_some() { LOOP_FOREVER } else { 0 },
                priority: 2,
                ..SlotRequest::new(MontageClip::Bound(index))
            };
            match a.instance.play_slot(&a.asset.binding(), slot, req) {
                Ok(montage) => {
                    if !script.held {
                        commands.entity(entity).try_insert(Held);
                        if script.feet {
                            commands.entity(entity).try_insert(HeldGrounded);
                        }
                        script.held = true;
                    }
                    if script.feet {
                        let moved = root_moved(here, anchor, mover.body_scale);
                        a.drive.moved = a.drive.moved.then(moved);
                    }
                    place(&mut mover, &mut transform, anchor);
                    script.phase = Phase::Play(Playing { montage, slot, clip: found, anchor, hold, elapsed: 0.0, prev_t: 0.0, placed: anchor });
                }
                Err(e) => {
                    warn!("life steps: {} step {}: {clip} did not start ({e})", script.actor, script.index);
                    script.phase = Phase::Stand(hold.unwrap_or(0.0));
                }
            }
            break 'step;
        }
    }
}

/// A red label above each actor with missing clips, facing the camera.
#[allow(clippy::needless_pass_by_value)]
fn draw_missing(mut gizmos: Gizmos, cams: Query<(&Camera, &GlobalTransform), Without<sf_view_bevy::Offscreen>>, actors: Query<(&StepScript, &GlobalTransform)>) {
    let Some((_, cam)) = cams.iter().find(|(c, _)| c.is_active) else { return };
    let facing = cam.rotation();
    for (script, at) in &actors {
        for (i, clip) in script.missing.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let lift = LABEL_LIFT_M + i as f32 * LABEL_TEXT_M * 1.5;
            let pos = at.translation() + Vec3::Y * lift;
            gizmos.text(Isometry3d::new(pos, facing), &format!("missing: {clip}"), LABEL_TEXT_M, Vec2::ZERO, Color::srgb(1.0, 0.15, 0.1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The root follows the clip's track turned by the anchor's yaw and scaled by the body; a
    /// spawn's anchor faces as a character spawned there does (yaw 0 = -z; the content's half turn).
    #[test]
    fn roots_turn_with_the_anchor_and_spawns_face_their_way() {
        let anchor = Anchor { pos: WorldPos::from_f64(bevy::math::DVec3::new(10.0, 0.0, 5.0)), yaw: PI / 2.0 };
        // 1 m forward (+Z at yaw 0) from an anchor facing +X lands 1 m east, turned a quarter more.
        let r = root_pose(anchor, Vec3::ONE, (Vec3::new(0.0, 0.0, 1.0), 0.25));
        let d = anchor.pos.delta_f32(r.pos);
        assert!((d - Vec3::X).length() < 1e-5, "{d:?}");
        assert!((r.yaw - (PI / 2.0 + 0.25)).abs() < 1e-6);
        let scaled = root_pose(anchor, Vec3::new(1.1, 1.0, 1.1), (Vec3::new(0.0, 0.0, 1.0), 0.0));
        assert!((anchor.pos.delta_f32(scaled.pos) - Vec3::X * 1.1).length() < 1e-5);
        let half = Quat::from_rotation_y(PI);
        let north = sf_level::Spawn { name: "n".into(), at: Vec3::ZERO, yaw: 0.0, carries: Vec::new() };
        let south = sf_level::Spawn { name: "s".into(), at: Vec3::ZERO, yaw: 180.0, carries: Vec::new() };
        let forward = |a: Anchor| Quat::from_rotation_y(a.yaw) * Vec3::Z;
        assert!((forward(Anchor::of_spawn(&north, half)) - Vec3::NEG_Z).length() < 1e-5, "yaw 0 faces -z");
        assert!((forward(Anchor::of_spawn(&south, half)) - Vec3::Z).length() < 1e-5, "yaw 180 faces +z");
    }

    /// A root move 1 m east by a body facing east (yaw +90 deg) is 1 m forward in its own frame;
    /// the body's scale divides it (the animator works unscaled).
    #[test]
    fn root_moves_are_in_the_previous_frame_and_unscaled() {
        let from = Anchor { pos: WorldPos::from_f64(bevy::math::DVec3::new(2.0, 0.0, 3.0)), yaw: PI / 2.0 };
        let to = Anchor { pos: from.pos.offset(Vec3::X), yaw: PI / 2.0 + 0.1 };
        let d = root_moved(from, to, Vec3::splat(2.0));
        assert!((d.translation - Vec3::new(0.0, 0.0, 0.5)).length() < 1e-5, "{:?}", d.translation);
        assert!((d.yaw - 0.1).abs() < 1e-5);
    }

    #[test]
    fn join_lines_name_the_pose_root_and_yaw() {
        let line = join_line("elone", "walk to bed-stand", "bed.lie.b52.enter.left", Some((12.34, "Bip01 Pelvis")), 0.021, -0.1);
        assert_eq!(line, "life steps: elone join walk to bed-stand -> bed.lie.b52.enter.left: pose 12.3 deg max (Bip01 Pelvis), root 2.1 cm, yaw 5.7 deg");
        assert!(join_line("a", "b", "c", None, 0.0, 2.0 * PI).ends_with("pose not evaluated, root 0.0 cm, yaw 0.0 deg"));
        let a = LocalPose::new(3);
        let mut b = LocalPose::new(3);
        b.set_rotation(1, Quat::from_rotation_x(0.5));
        let (deg, j) = largest_rotation(&a, &b).unwrap();
        assert_eq!(j, 1);
        assert!((deg - 0.5f32.to_degrees()).abs() < 1e-3);
    }
}
