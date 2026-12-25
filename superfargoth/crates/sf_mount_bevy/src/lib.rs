//! Mounts in the running world (spec: `superfargoth/docs/specs/mounts.md`; the rules: `sf_mount`).
//!
//! - A **mount** is an entity with a [`Mount`]: its kind, its place in the interaction index and a mover of its own. Its def is
//!   the record `mount/<kind>`; an approved use of its [`RIDE`] verb puts the user on its back ([`Riding`]).
//! - **Tick** ([`MountSystems`], in `ActionSystems::Command`): the rider's command becomes the mount's [`Reins`] and is emptied;
//!   the mount looks at the ground ahead and moves; the rider is [`Carried`] at the saddle. The use key again, from its command
//!   or its [`InteractInput`] (a game has it in one of them): the mount stops and the rider gets off on a free side; with none
//!   free it stays on. The press that got it on is over by then: only one made in the saddle counts.
//! - A hit, a teleport or the end of the mount lets the rider go; it keeps the mount's speed. A save made in the saddle puts
//!   the rider beside it ([`Carried::rest`]).
//! - A mount that stands without a rider is not stepped. Off (`mounts.enabled`): nobody rides and nothing is drawn.
//! - **Called** ([`Whistle`], `call.rs`): the mount its caller rode last comes, along the navmesh where there is one, and waits.
//! - Whoever else wants to steer a mount without a rider writes [`Mount::reins`] before [`MountSystems`].

use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Plugin, RunFixedMainLoop, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::Time;
use sf_action::{ActionClass, Command};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, Carried, ListOthers, Operated, OtherBodies, OtherBody, PhysicsHeld};
use sf_controller::{GroundProbe, KinematicMover, Locomotion, LocomotionIntent, MoveInput, MoverParams, ProbeQuery, RootMotion, SpringParams, TickPose, TurnRates, wrap_angle};
use sf_coords::WorldPos;
use sf_interaction::data::ObjectFacts;
use sf_interaction::{Frame, TagId};
use sf_interaction_bevy::{ActivationSystems, IndexChange, InteractionData, InteractInput, InteractionStateTags, InteractionUser, Resolved, UseApproved};
use sf_mount::{Ahead, Reins, Ride, Side, dares, get_off, knelt, seat, settings as s};
use sf_records::RecordId;
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;

mod call;
mod stand_in;
#[cfg(test)]
mod tests;

pub use call::{Answer, Answered, Comes, LastMount, Whistle};
pub use sf_mount;
pub use stand_in::{Coat, spawn};

/// The verb that puts its user on a mount.
pub const RIDE: TagId = TagId::of("ride");
/// The state a mount has while somebody is on it, for its def's `requires`.
pub const RIDDEN: TagId = TagId::of("ridden");

/// How far apart the ground ahead is looked at, m.
// tunables: const (sampling of the ground: finer than any mount is long)
const LOOK_M: f32 = 0.5;
/// Slower than this it stands, m/s.
// tunables: const (numeric: the end of a spring that never quite ends)
const STILL: f32 = 0.05;
/// Farther than this from where the ride left it, someone else moved the body, m.
// tunables: const (tolerance of a position read back, not feel)
const MOVED_M: f32 = 0.05;

/// What the player and the budget set (bound from the tunables by the plugin).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct MountSettings {
    pub enabled: bool,
    pub climb_s: f32,
    pub hips: f32,
    pub sit_blend_s: f32,
    pub hands_apart_m: f32,
    pub stride: f32,
    pub swing_deg: f32,
    pub call_m: f32,
    pub give_up_s: f32,
    pub whistle_hold_s: f32,
}

impl Default for MountSettings {
    fn default() -> Self {
        Self {
            enabled: s::MOUNTS_ENABLED.default_value(),
            climb_s: s::MOUNTS_CLIMB_S.default_value(),
            hips: s::MOUNTS_HIPS.default_value(),
            sit_blend_s: s::MOUNTS_SIT_BLEND_S.default_value(),
            hands_apart_m: s::MOUNTS_HANDS_APART_M.default_value(),
            stride: s::MOUNTS_STRIDE.default_value(),
            swing_deg: s::MOUNTS_SWING_DEG.default_value(),
            call_m: s::MOUNTS_CALL_M.default_value(),
            give_up_s: s::MOUNTS_GIVE_UP_S.default_value(),
            whistle_hold_s: s::MOUNTS_WHISTLE_HOLD_S.default_value(),
        }
    }
}

/// An animal one can ride.
#[derive(Component, Clone, Debug)]
pub struct Mount {
    pub kind: Arc<sf_mount::Mount>,
    pub placement: PlacementId,
    pub worldspace: WorldspaceId,
    pub loco: Locomotion,
    /// This tick's; taken by the step.
    pub reins: Reins,
    params: MoverParams,
    ride: Ride,
    rider: Option<Entity>,
    prev: TickPose,
    curr: TickPose,
    /// How far it has lowered its back, m, at the last two ticks.
    knelt: [f32; 2],
}

impl Mount {
    /// One that stands at `feet`, turned `yaw` (0 along +z).
    #[must_use]
    pub fn new(kind: Arc<sf_mount::Mount>, placement: PlacementId, worldspace: WorldspaceId, feet: WorldPos, yaw: f32) -> Self {
        let loco = Locomotion::new(feet, yaw);
        let pose = TickPose::of(&loco);
        let params = MoverParams {
            springs: SpringParams { halflife_velocity: kind.speed_up, halflife_brake: Some(kind.slow_down), ..SpringParams::default() },
            radius: kind.radius,
            height: kind.height,
            max_slope_deg: kind.slope_deg,
            ..MoverParams::default()
        };
        Self { kind, placement, worldspace, loco, reins: Reins::default(), params, ride: Ride::default(), rider: None, prev: pose, curr: pose, knelt: [0.0; 2] }
    }

    #[must_use]
    pub fn rider(&self) -> Option<Entity> {
        self.rider
    }

    /// The name of the gait it goes at; `None`: it stands.
    #[must_use]
    pub fn gait(&self) -> Option<&str> {
        self.ride.gait().map(|g| self.kind.gaits[g].name.as_str())
    }

    /// m/s over the ground.
    #[must_use]
    pub fn speed(&self) -> f32 {
        self.loco.motion.velocity.with_y(0.0).length()
    }

    fn turned(&self) -> Quat {
        Quat::from_rotation_y(self.loco.motion.yaw)
    }

    fn beside(&self, side: Side, radius: f32) -> WorldPos {
        self.loco.position.offset(self.turned() * side.beside(&self.kind, radius))
    }

    /// Circles over its length, for whoever walks into it and whoever aims at it: the feet of each and its radius.
    pub fn circles(&self) -> impl Iterator<Item = (WorldPos, f32)> + '_ {
        let end = (0.5 * self.kind.length - self.kind.radius).max(0.0);
        [-end, 0.0, end].into_iter().map(move |z| (self.loco.position.offset(self.turned() * Vec3::Z * z), self.kind.radius))
    }
}

/// How far a rider is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RidePhase {
    /// Onto its back from where it stood.
    On { from: WorldPos, yaw: f32, t_s: f32 },
    Up,
    /// It asked to get off: the mount stops first.
    Stopping,
    Off { side: Side, t_s: f32 },
}

/// On a mount.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Riding {
    pub mount: Entity,
    pub phase: RidePhase,
    /// The side it got on from.
    pub side: Side,
    put: Option<WorldPos>,
}

impl Riding {
    /// One in `phase` of its ride, who got on from `side`.
    #[must_use]
    pub fn new(mount: Entity, phase: RidePhase, side: Side) -> Self {
        Self { mount, phase, side, put: None }
    }
}

/// A step of somebody's ride, once each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RideStep {
    On,
    Off(Side),
    /// No side of the mount is free: it stays on.
    NoRoom,
    /// A hit, a teleport, or the mount is gone.
    LetGo,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RideReport {
    pub rider: Entity,
    pub mount: Entity,
    pub step: RideStep,
}

/// `FixedUpdate`, in `ActionSystems::Command`: reins, step, carry.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MountSystems;

/// Mounts over the ground `G` (the one `SfActionPlugin` uses). After it, `InteractionPlugin` and `TunablesPlugin`.
pub struct MountPlugin<G>(PhantomData<fn() -> G>);

impl<G> Default for MountPlugin<G> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<G: GroundProbe + Resource> Plugin for MountPlugin<G> {
    fn build(&self, app: &mut App) {
        bind(app);
        let on = |s: Res<MountSettings>| s.enabled;
        app.add_message::<RideReport>()
            .add_message::<Whistle>()
            .add_message::<Answer>()
            .configure_sets(FixedUpdate, MountSystems.in_set(ActionSystems::Command))
            .add_systems(Update, (offer, (climb_on.after(ActivationSystems::Default), call::hear).run_if(on)))
            .add_systems(FixedUpdate, (steer::<G>, call::come, step::<G>, carry).chain().in_set(MountSystems))
            .add_systems(FixedUpdate, struck.after(ActionSystems::Step).before(ActionSystems::Move))
            .add_systems(FixedUpdate, block.after(ListOthers).before(ActionSystems::Move).run_if(on))
            .add_systems(RunFixedMainLoop, stand_in::draw.in_set(ActionSystems::Interpolate));
    }
}

fn bind(app: &mut App) {
    use MountSettings as S;
    app.init_resource::<S>();
    let _ = app.add_tunable(&s::MOUNTS_ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
    let _ = app.add_tunable(&s::MOUNTS_CLIMB_S).bind_resource(|s: &mut S, v| s.climb_s = v);
    let _ = app.add_tunable(&s::MOUNTS_HIPS).bind_resource(|s: &mut S, v| s.hips = v);
    let _ = app.add_tunable(&s::MOUNTS_SIT_BLEND_S).bind_resource(|s: &mut S, v| s.sit_blend_s = v);
    let _ = app.add_tunable(&s::MOUNTS_HANDS_APART_M).bind_resource(|s: &mut S, v| s.hands_apart_m = v);
    let _ = app.add_tunable(&s::MOUNTS_STRIDE).bind_resource(|s: &mut S, v| s.stride = v);
    let _ = app.add_tunable(&s::MOUNTS_SWING_DEG).bind_resource(|s: &mut S, v| s.swing_deg = v);
    let _ = app.add_tunable(&s::MOUNTS_CALL_M).bind_resource(|s: &mut S, v| s.call_m = v);
    let _ = app.add_tunable(&s::MOUNTS_GIVE_UP_S).bind_resource(|s: &mut S, v| s.give_up_s = v);
    let _ = app.add_tunable(&s::MOUNTS_WHISTLE_HOLD_S).bind_resource(|s: &mut S, v| s.whistle_hold_s = v);
    app.add_feature_switch(&s::MOUNTS);
}

/// Each mount's def in the interaction index, anew after a rebuild of the data; gone with the mount, or while switched off.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn offer(
    settings: Res<MountSettings>,
    data: Option<ResMut<InteractionData>>,
    mounts: Query<(Entity, &Mount)>,
    mut known: Local<HashMap<Entity, (PlacementId, u64)>>,
    mut out: MessageWriter<IndexChange>,
) {
    let Some(mut data) = data.filter(|_| !mounts.is_empty() || !known.is_empty()) else { return };
    known.retain(|e, (placement, _)| {
        let stays = settings.enabled && mounts.contains(*e);
        if !stays {
            out.write(IndexChange::unload(*placement));
        }
        stays
    });
    let generation = data.generation();
    for (e, m) in mounts.iter().filter(|_| settings.enabled) {
        if known.get(&e).is_some_and(|k| k.1 == generation) {
            continue;
        }
        known.insert(e, (m.placement, generation));
        let facts = ObjectFacts { record: RecordId::new(&format!("mount/{}", m.kind.name)), model: None, class: TagId::of("mount") };
        let Resolved::Data(def) = data.resolve(&facts, None) else {
            bevy_log::warn!("mount \"{}\": no record {} says what one can do with it", m.kind.name, facts.record);
            continue;
        };
        let object = Frame { translation: m.loco.position.to_f64().as_vec3(), rotation: m.turned() };
        out.write(IndexChange::Insert { placement: m.placement, def: Arc::new(def.def.clone()), object, owner: e, disabled: std::iter::empty().collect() });
    }
}

/// Its body is its own.
type Free = (Without<Operated>, Without<Riding>, Without<PhysicsHeld>);

/// An approved use of the verb puts its user on the mount.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn climb_on(
    mut commands: Commands,
    mut approved: MessageReader<UseApproved>,
    users: Query<(Entity, &InteractionUser, &ActionBody), Free>,
    mut mounts: Query<(Entity, &mut Mount)>,
    mut tags: ResMut<InteractionStateTags>,
    mut reports: MessageWriter<RideReport>,
) {
    for a in approved.read().filter(|a| a.verb == Some(RIDE)) {
        let Some((rider, _, body)) = users.iter().find(|(_, u, _)| u.actor == a.activation.actor) else { continue };
        let Some((e, mut mount)) = mounts.iter_mut().find(|(_, m)| m.placement.0 == a.activation.target.0 && m.rider.is_none()) else { continue };
        mount.rider = Some(rider);
        tags.insert(mount.placement, RIDDEN);
        let from = body.loco.position;
        let near = |s: &Side| mount.beside(*s, body.params.radius).delta_f32(from).length();
        let side = mount.kind.sides.iter().copied().min_by(|a, b| near(a).total_cmp(&near(b))).unwrap_or(Side::Left);
        let phase = RidePhase::On { from, yaw: body.loco.motion.yaw, t_s: 0.0 };
        commands.entity(rider).insert((Riding::new(e, phase, side), Operated, LastMount(e)));
        reports.write(RideReport { rider, mount: e, step: RideStep::On });
    }
}

fn reins(c: &Command) -> Reins {
    Reins {
        stick: c.stick,
        faster: c.pressed(ActionClass::Sprint),
        urging: c.held(ActionClass::Sprint),
        slower: c.pressed(ActionClass::Sneak),
        jump: c.pressed(ActionClass::Jump),
    }
}

/// The rider's body is its own again and goes on at `velocity`.
fn let_go(commands: &mut Commands, entity: Entity, body: Option<&mut ActionBody>, velocity: Vec3) {
    if let Some(body) = body {
        body.loco.traversing = false;
        body.loco.grounded = None;
        body.loco.motion.velocity = velocity;
    }
    commands.entity(entity).try_remove::<(Riding, Carried, Operated)>();
}

/// Somebody `radius` wide and `height` tall can stand on this side: nothing between it and the saddle, and ground to stand on.
fn is_free(mount: &Mount, side: Side, (radius, height): (f32, f32), ground: &dyn GroundProbe) -> bool {
    let feet = mount.beside(side, radius);
    let up = 0.5 * height;
    let from = mount.loco.position.offset(Vec3::Y * up);
    let way = from.delta_f32(feet.offset(Vec3::Y * up));
    let clear = ground.probe_one(ProbeQuery::sphere(from, way.normalize_or(Vec3::X), way.length(), radius)).is_none();
    let floor = ground.probe_one(ProbeQuery::down(feet.offset(Vec3::Y * up), up + mount.kind.drop));
    clear && floor.is_some_and(|h| h.walkable(mount.params.min_normal_y()))
}

type Riders<'a> = (Entity, &'a mut Riding, &'a mut ActionCharacter, &'a mut ActionBody, (Option<&'a InteractionUser>, Has<PhysicsHeld>));

/// The riders' commands become reins; who asked to get off does.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn steer<G: GroundProbe + Resource>(
    mut commands: Commands,
    settings: Res<MountSettings>,
    ground: Option<Res<G>>,
    mut keys: MessageReader<InteractInput>,
    mut riders: Query<Riders>,
    mut mounts: Query<&mut Mount>,
    mut reports: MessageWriter<RideReport>,
) {
    let used: Vec<_> = keys.read().filter(|k| k.input.use_btn.pressed).map(|k| k.player).collect();
    for (rider, mut r, mut c, mut body, (user, held)) in &mut riders {
        let taken = held || r.put.is_some_and(|p| p.delta_f32(body.loco.position).length() > MOVED_M);
        let mount = mounts.get_mut(r.mount).ok().filter(|_| settings.enabled);
        let Some(mut mount) = mount.filter(|_| !taken) else {
            let_go(&mut commands, rider, if taken { None } else { Some(&mut body) }, Vec3::ZERO);
            reports.write(RideReport { rider, mount: r.mount, step: RideStep::LetGo });
            continue;
        };
        let command = c.command;
        c.command = Command { player: command.player, view: command.view, aim: command.aim, ..Command::empty(command.tick) };
        match r.phase {
            RidePhase::Up => {
                mount.reins = reins(&command);
                if command.pressed(ActionClass::Interact) || user.is_some_and(|u| used.contains(&u.user)) {
                    r.phase = RidePhase::Stopping;
                }
            }
            RidePhase::Stopping => {
                mount.reins = Reins { slower: true, ..Reins::default() };
                if mount.speed() <= STILL && mount.loco.grounded.is_some() {
                    let body = (body.params.radius, body.params.height);
                    let side = ground.as_ref().and_then(|g| get_off(r.side, |s| is_free(&mount, s, body, &**g)));
                    r.phase = side.map_or(RidePhase::Up, |side| RidePhase::Off { side, t_s: 0.0 });
                    if side.is_none() {
                        reports.write(RideReport { rider, mount: r.mount, step: RideStep::NoRoom });
                    }
                }
            }
            RidePhase::On { .. } | RidePhase::Off { .. } => {}
        }
    }
}

/// The ground along the way `mount` faces, `aside` of its middle, as far as it needs to stop.
fn ahead(mount: &Mount, aside: f32, ground: &dyn GroundProbe, out: &mut Vec<Ahead>) {
    let k = &mount.kind;
    let far = mount.speed().powi(2) / (2.0 * k.brake) + k.shy + 0.5 * k.length + LOOK_M;
    let (steep, way, side) = (k.slope_deg.to_radians().tan(), mount.turned() * Vec3::Z, mount.turned() * Vec3::X * aside);
    out.clear();
    let mut at = LOOK_M;
    while at <= far {
        let up = k.height + at * steep;
        let hit = ground.probe_one(ProbeQuery::down(mount.loco.position.offset(way * at + side + Vec3::Y * up), 2.0 * up + k.drop));
        out.push(Ahead { at, height: hit.map(|h| up - h.distance) });
        at += LOOK_M;
    }
}

/// One tick of every mount that has something to do.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn step<G: GroundProbe + Resource>(
    (time, settings): (Res<Time>, Res<MountSettings>),
    (ground, active): (Option<Res<G>>, Option<Res<ActiveWorldspace>>),
    riders: Query<(), With<Riding>>,
    mut tags: ResMut<InteractionStateTags>,
    mut mounts: Query<&mut Mount>,
    (mut mover, mut looked): (Local<KinematicMover>, Local<Vec<Ahead>>),
) {
    let Some(ground) = ground else { return };
    let dt = time.delta_secs();
    let here = active.as_ref().and_then(|a| a.0.as_ref());
    for mut m in &mut mounts {
        if m.rider.is_some_and(|r| !riders.contains(r)) {
            m.rider = None;
            tags.remove(m.placement, RIDDEN);
        }
        if m.rider.is_none() && m.knelt.iter().any(|k| *k > 0.0) {
            m.knelt = [m.knelt[1], 0.0];
        }
        let idle = m.reins == Reins::default() && m.ride.gait().is_none() && m.speed() <= STILL && m.loco.grounded.is_some();
        if idle || !settings.enabled || active.is_some() && here != Some(&m.worldspace) {
            if m.prev != m.curr {
                m.prev = m.curr;
            }
            continue;
        }
        let m = &mut *m;
        // Its ground is not there yet: it waits for it instead of falling through.
        if m.loco.grounded.is_none() && ground.probe_one(ProbeQuery::down(m.loco.position.offset(Vec3::Y * m.kind.height), m.params.max_fall_speed)).is_none() {
            m.prev = m.curr;
            continue;
        }
        let grounded = m.loco.grounded.is_some();
        let going = m.ride.gait().is_some() || m.reins != Reins::default();
        let dared = if grounded && going {
            // Under both its flanks too: turning away along an edge it would else walk over it sideways.
            let mut least = f32::INFINITY;
            for aside in [0.0, m.kind.radius, -m.kind.radius] {
                ahead(m, aside, &*ground, &mut looked);
                least = least.min(dares(&m.kind, &looked));
            }
            least
        } else {
            f32::INFINITY
        };
        let wish = m.ride.step(&m.kind, &std::mem::take(&mut m.reins), m.loco.motion.yaw, dared, (m.params.gravity, grounded), dt);
        m.params.springs.turn = Some(TurnRates::uniform(wish.turn_rps));
        if let Some(up) = wish.jump {
            m.loco.launch(up);
        }
        // Before an edge the speed it dares is its braking already: a spring after it would come to rest beyond the edge. Turned
        // towards one all at once it brakes as hard as twice its habit, no harder.
        let (speed, mut velocity) = (m.speed(), wish.velocity);
        let shies = dared < speed;
        if shies {
            velocity = velocity.normalize_or_zero() * dared.max(speed - 2.0 * m.kind.brake * dt).max(velocity.length());
        }
        m.params.springs.halflife_brake = Some(if shies { 0.0 } else { m.kind.slow_down });
        let intent = LocomotionIntent { desired_velocity: velocity, desired_facing: None, ..LocomotionIntent::default() };
        mover.step(MoveInput { loco: &mut m.loco, intent, params: &m.params, root: RootMotion::default() }, &*ground, dt);
        m.prev = m.curr;
        m.curr = TickPose::of(&m.loco);
    }
}

/// How much of a glide of `len_s` is done, eased at both ends.
fn share(t_s: f32, len_s: f32) -> f32 {
    let k = if len_s > 0.0 { (t_s / len_s).clamp(0.0, 1.0) } else { 1.0 };
    k * k * (3.0 - 2.0 * k)
}

/// Puts each rider where its mount is now.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn carry(
    mut commands: Commands,
    (time, settings): (Res<Time>, Res<MountSettings>),
    mut riders: Query<(Entity, &mut Riding, &mut ActionBody)>,
    mut mounts: Query<&mut Mount>,
    mut reports: MessageWriter<RideReport>,
) {
    let dt = time.delta_secs();
    for (rider, mut r, mut body) in &mut riders {
        let Ok(mut mount) = mounts.get_mut(r.mount) else { continue };
        let climb_s = settings.climb_s * mount.kind.climb;
        let lowered = match r.phase {
            RidePhase::On { t_s, .. } | RidePhase::Off { t_s, .. } => knelt(&mount.kind, share(t_s + dt, climb_s)),
            RidePhase::Up | RidePhase::Stopping => 0.0,
        };
        if lowered > 0.0 || mount.knelt.iter().any(|k| *k > 0.0) {
            mount.knelt = [mount.knelt[1], lowered];
        }
        let yaw = mount.loco.motion.yaw;
        let up = settings.hips * body.params.height;
        let origin = mount.loco.render_position().offset(Vec3::NEG_Y * lowered);
        let saddle = origin.offset(seat(&mount.kind, Vec3::ZERO, mount.turned()) - Vec3::Y * up);
        let beside = |side| mount.beside(side, body.params.radius);
        let blend = |a: WorldPos, b: WorldPos, k: f32| a.offset(a.delta_f32(b) * k);
        let (feet, turned) = match &mut r.phase {
            RidePhase::Up | RidePhase::Stopping => (saddle, yaw),
            RidePhase::On { from, yaw: from_yaw, t_s } => {
                *t_s += dt;
                let k = share(*t_s, climb_s);
                let to = (blend(*from, saddle, k), wrap_angle(*from_yaw + wrap_angle(yaw - *from_yaw) * k));
                if k >= 1.0 {
                    r.phase = RidePhase::Up;
                }
                to
            }
            RidePhase::Off { side, t_s } => {
                let side = *side;
                if share(*t_s, climb_s) >= 1.0 {
                    let_go(&mut commands, rider, Some(&mut body), Vec3::ZERO);
                    reports.write(RideReport { rider, mount: r.mount, step: RideStep::Off(side) });
                    continue;
                }
                *t_s += dt;
                (blend(saddle, beside(side), share(*t_s, climb_s)), yaw)
            }
        };
        r.put = Some(feet);
        commands.entity(rider).try_insert(Carried { feet, yaw: turned, rest: (beside(r.side), yaw) });
    }
}

/// A hit, or another forced move, throws the rider off: on this tick, at the mount's speed.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn struck(
    mut commands: Commands,
    rules: Option<Res<ActionRules>>,
    mut riders: Query<(Entity, &Riding, &ActionCharacter, &mut ActionBody)>,
    mounts: Query<&Mount>,
    mut reports: MessageWriter<RideReport>,
) {
    let Some(rules) = rules.filter(|_| !riders.is_empty()) else { return };
    for (rider, r, c, mut body) in &mut riders {
        if rules.forced(c) {
            let velocity = mounts.get(r.mount).map_or(Vec3::ZERO, |m| m.loco.motion.velocity);
            let_go(&mut commands, rider, Some(&mut body), velocity);
            reports.write(RideReport { rider, mount: r.mount, step: RideStep::LetGo });
        }
    }
}

/// Nobody walks through a mount.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn block(active: Option<Res<ActiveWorldspace>>, mounts: Query<&Mount>, mut out: ResMut<OtherBodies>) {
    let here = active.as_ref().and_then(|a| a.0.as_ref());
    for m in mounts.iter().filter(|m| active.is_none() || here == Some(&m.worldspace)) {
        out.0.extend(m.circles().map(|(position, radius)| OtherBody { position, radius }));
    }
}
