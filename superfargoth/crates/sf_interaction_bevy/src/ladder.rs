//! Ladders, shell (`IN43`, `docs/specs/interaction-ladders.md`): an approved use of a [`SlotKind::Ladder`] slot puts the
//! user on its chain, where its stick moves it, until it steps off an end or lets go. One path for whoever the user is: a
//! player's command comes from its keys, a character's from its operator ([`Operated`]).
//!
//! 1. **Request** (`Update`, after `ActivationSystems::Default`): the use becomes a `Claim`: one user per ladder. The same
//!    user's use of its ladder again gets off at an end within `interact.ladder.end_m`.
//! 2. **Ride** (`FixedUpdate`, [`LadderSystems`], in `ActionSystems::Command`): the granted user glides onto the end it
//!    is nearer to (`enter_s`), then forward and back of its stick, as its view has them, go up and down. Pushed past an
//!    end it glides to that end's entrance (`exit_s`; one [`EndPoseFree`] refuses: it stays on) and stands there. Its
//!    body is [`Carried`] all the while and its command is emptied, so nothing else starts.
//! 3. **Let go** ([`LetGo`]): a jump, a hit (any [`MoveKind::Forced`] move), a body something else took or moved, a lost
//!    claim, def or frame, or the host's word ([`LetGoOfLadder`]). The body falls from where it is; the action layer counts the fall from there.
//!
//! [`Carried::rest`] is the nearest free end, so a save made on the ladder puts the body there. Every step is one
//! [`LadderReport`]. The host refuses what the game does not want (someone who carries, sits) at the gates.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use glam::{Vec2, Vec3};
use sf_action::{Command, MoveKind};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, Carried, Operated, PhysicsHeld};
use sf_coords::WorldPos;
use sf_interaction::ladder::{LadderAt, LadderRide, facing, nearest_end, point_at};
use sf_interaction::{
    Entrance, Frame, InteractableDef, LadderDef, Op, Refusal, Request, Side, SlotDef, SlotKind, SlotRef, SlotTerms, UserKey,
    pick_entrance, to_local,
};
use sf_world::PlacementId;

use crate::seat::{feet_of, wrap_angle};
use crate::{
    ActivationSystems, ClaimAnswered, ClaimRequest, EndPoseFree, InteractionClaims, InteractionDefs, InteractionFrames,
    InteractionIndex, InteractionSettings, InteractionSystems, InteractionUser, SeatUses, UseApproved,
};

/// Farther than this from where the ride left it, someone else moved the body (a teleport), m.
// tunables: const (tolerance of a position read back, not feel)
const MOVED_M: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LadderPhase {
    /// The claim request is out.
    Asked,
    /// Gliding onto the ladder's end from where it stood.
    Enter { from: Vec3, yaw: f32, t_s: f32 },
    Ride,
    /// Gliding from the ladder to the entrance on this side.
    Exit { side: Side, from: Vec3, t_s: f32 },
}

/// One user's way over a ladder.
#[derive(Clone, Debug, PartialEq)]
pub struct LadderUse {
    pub entity: Entity,
    pub slot: SlotRef,
    pub phase: LadderPhase,
    pub ride: LadderRide,
    /// The use was asked for again: off at a near end.
    off: bool,
    /// Where the body was put last.
    put: Option<WorldPos>,
}

/// Who is on a ladder, or asked for one.
#[derive(Resource, Clone, Debug, Default)]
pub struct LadderUses(BTreeMap<UserKey, LadderUse>);

impl LadderUses {
    #[must_use]
    pub fn get(&self, user: UserKey) -> Option<&LadderUse> {
        self.0.get(&user)
    }

    /// The use of the climber `entity`.
    #[must_use]
    pub fn of(&self, entity: Entity) -> Option<&LadderUse> {
        self.0.values().find(|u| u.entity == entity)
    }
}

/// Lets the climber `entity` go: it falls from where it is (one that died without a blow). Nothing for anyone else.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LetGoOfLadder {
    pub entity: Entity,
}

/// Why a climber left its ladder between the ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LetGo {
    Jump,
    /// A hit or another forced move took the body.
    Struck,
    /// Something else holds or moved the body.
    Taken,
    /// The claim, the def or the frame went.
    Lost,
    /// The host said so ([`LetGoOfLadder`]).
    Host,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LadderStep {
    /// The claim was refused: someone else is on it.
    Refused(Refusal),
    /// No end of it can be stood at.
    NoEntrance,
    On(Side),
    Off(Side),
    LetGo(LetGo),
}

/// A step of a user's way over a ladder, once each.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct LadderReport {
    pub user: UserKey,
    pub entity: Entity,
    pub slot: SlotRef,
    pub step: LadderStep,
}

/// Where riders step (module docs, 2): in `ActionSystems::Command`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LadderSystems;

pub(crate) fn build(app: &mut App) {
    app.init_resource::<LadderUses>()
        .add_message::<LadderReport>()
        .add_message::<LetGoOfLadder>()
        .configure_sets(FixedUpdate, LadderSystems.in_set(ActionSystems::Command).after(InteractionSystems::Apply))
        .add_systems(Update, request.after(ActivationSystems::Default))
        .add_systems(FixedUpdate, ride.in_set(LadderSystems))
        .add_systems(FixedUpdate, struck.after(ActionSystems::Step).before(ActionSystems::Move));
}

/// The world is left: every rider's body is its own again.
pub(crate) fn forget(world: &mut World) {
    let Some(uses) = world.get_resource_mut::<LadderUses>().map(|mut u| std::mem::take(&mut u.0)) else { return };
    for u in uses.into_values() {
        if let Ok(mut e) = world.get_entity_mut(u.entity)
            && e.take::<Carried>().is_some()
        {
            e.remove::<Operated>();
        }
    }
}

fn ladder_of(def: &InteractableDef, slot: u8) -> Option<(&SlotDef, &LadderDef)> {
    let slot = def.slots.get(usize::from(slot))?;
    if let SlotKind::Ladder(l) = &slot.kind { Some((slot, l)) } else { None }
}

/// Module docs, 1.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn request(
    mut approved: MessageReader<UseApproved>,
    users: Query<(Entity, &InteractionUser, Has<Operated>)>,
    defs: Res<InteractionDefs>,
    (claims, index): (Res<InteractionClaims>, Res<InteractionIndex>),
    seats: Res<SeatUses>,
    mut riders: ResMut<LadderUses>,
    mut out: MessageWriter<ClaimRequest>,
) {
    for a in approved.read() {
        let Some((entity, user, operated)) = users.iter().find(|(_, u, _)| u.actor == a.activation.actor) else { continue };
        let placement = PlacementId(a.activation.target.0);
        let Some(def) = defs.get(placement) else { continue };
        let wanted = |i: &u8| ladder_of(def, *i).is_some_and(|(s, _)| a.verb.is_none_or(|v| v == s.verb.verb));
        let first = || (0..def.slots.len()).filter_map(|i| u8::try_from(i).ok()).find(wanted);
        let Some(slot) = a.slot.map_or_else(first, |s| Some(s).filter(wanted)) else { continue };
        let slot = SlotRef { placement, slot };
        if let Some(on) = riders.0.get_mut(&user.user) {
            on.off |= on.slot == slot && on.phase == LadderPhase::Ride;
            continue;
        }
        // Someone else moves this body already, or it sits.
        if operated || seats.get(user.user).is_some() {
            continue;
        }
        let mut terms = SlotTerms::of(&def.slots[usize::from(slot.slot)], claims.0.params());
        terms.enabled = index.0.get(slot).is_some();
        let op = Op::Claim { slot, terms, tags: user.tags.clone() };
        out.write(ClaimRequest(Request { user: user.user, priority: user.priority, op }));
        riders.0.insert(user.user, LadderUse { entity, slot, phase: LadderPhase::Asked, ride: LadderRide::default(), off: false, put: None });
    }
}

/// The ladder `u` is on, as it stands now.
struct Placed {
    def: Arc<InteractableDef>,
    object: Frame,
}

impl Placed {
    fn slot(&self, slot: u8) -> Option<(&SlotDef, &LadderDef)> {
        ladder_of(&self.def, slot)
    }

    fn world(&self, local: Vec3) -> Vec3 {
        self.object.translation + self.object.rotation * local
    }
}

/// How the rider pushes: forward of its view is up.
fn push(c: &Command) -> f32 {
    c.stick.dot(Vec2::new(c.view.yaw.sin(), c.view.yaw.cos()))
}

/// Empty hands: what the ride leaves of a tick's command (the view stays the player's).
fn emptied(c: &Command) -> Command {
    Command { player: c.player, view: c.view, aim: c.aim, ..Command::empty(c.tick) }
}

fn at(v: Vec3) -> WorldPos {
    WorldPos::from_f64(v.as_dvec3())
}

/// The body falls from where it is.
fn drop_body(commands: &mut Commands, entity: Entity, body: Option<&mut ActionBody>) {
    if let Some(body) = body {
        body.loco.traversing = false;
        body.loco.grounded = None;
        body.loco.motion.velocity = Vec3::ZERO;
    }
    commands.entity(entity).try_remove::<(Carried, Operated)>();
}

/// Module docs, 2 and 3.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines)] // system parameters; one phase after the other
fn ride(
    mut commands: Commands,
    mut answered: MessageReader<ClaimAnswered>,
    (claims, defs, frames): (Res<InteractionClaims>, Res<InteractionDefs>, Res<InteractionFrames>),
    (settings, free): (Res<InteractionSettings>, Res<EndPoseFree>),
    users: Query<&InteractionUser>,
    mut bodies: Query<(&mut ActionCharacter, &mut ActionBody, Has<PhysicsHeld>)>,
    mut riders: ResMut<LadderUses>,
    mut out: MessageWriter<ClaimRequest>,
    mut reports: MessageWriter<LadderReport>,
) {
    let p = &settings.0;
    let dt = 1.0 / p.tick_hz.max(1.0);
    for a in answered.read() {
        let Op::Claim { slot, .. } = &a.request.op else { continue };
        let Some(u) = riders.0.get(&a.request.user).filter(|u| u.phase == LadderPhase::Asked && u.slot == *slot) else { continue };
        if let Err(refusal) = a.result {
            reports.write(LadderReport { user: a.request.user, entity: u.entity, slot: u.slot, step: LadderStep::Refused(refusal) });
            riders.0.remove(&a.request.user);
        }
    }
    riders.0.retain(|&key, u| {
        let mine = claims.0.claim_on(u.slot).is_some_and(|c| c.user == key);
        // The request of a frame between two ticks is answered with the next one.
        if u.phase == LadderPhase::Asked && !mine {
            return true;
        }
        let mut tell = |step| {
            reports.write(LadderReport { user: key, entity: u.entity, slot: u.slot, step });
        };
        let user = users.get(u.entity).ok().filter(|i| i.user == key);
        let mut op = |op| {
            out.write(ClaimRequest(Request { user: key, priority: user.map_or(u8::MAX, |i| i.priority), op }));
        };
        let Some((mut c, mut body, held)) = bodies.get_mut(u.entity).ok().filter(|_| user.is_some()) else {
            op(Op::Release);
            if u.phase != LadderPhase::Asked {
                commands.entity(u.entity).try_remove::<(Carried, Operated)>();
            }
            tell(LadderStep::LetGo(LetGo::Lost));
            return false;
        };
        let placed = defs.get(u.slot.placement).zip(frames.current(u.slot.placement)).map(|(d, f)| Placed { def: Arc::clone(d), object: *f });
        let Some((placed, (slot, ladder))) = placed.as_ref().and_then(|d| Some((d, d.slot(u.slot.slot)?))).filter(|_| mine) else {
            if mine {
                op(Op::Release);
            }
            drop_body(&mut commands, u.entity, if held { None } else { Some(&mut body) });
            tell(LadderStep::LetGo(LetGo::Lost));
            return false;
        };
        let moved = u.put.is_some_and(|put| put.delta_f32(body.loco.position).length() > MOVED_M);
        if held || moved {
            // Whoever took it places it.
            op(Op::Release);
            commands.entity(u.entity).try_remove::<(Carried, Operated)>();
            if moved {
                body.loco.traversing = false;
            }
            tell(LadderStep::LetGo(LetGo::Taken));
            return false;
        }
        let way = placed.object.rotation * facing(slot, ladder);
        let yaw = way.x.atan2(way.z);
        let valid = |e: &Entrance| {
            free.0(e, &Frame { translation: placed.world(e.approach), rotation: glam::Quat::from_rotation_y(yaw) })
        };
        let entrance = |side| slot.entrances.iter().find(|e| e.side == side).copied();
        let feet = feet_of(&body);
        if u.phase == LadderPhase::Asked {
            let Some(e) = pick_entrance(slot, to_local(&placed.object, feet), valid) else {
                op(Op::Release);
                tell(LadderStep::NoEntrance);
                return false;
            };
            op(Op::Occupy { slot: u.slot });
            u.ride = LadderRide::at_end(ladder, e.side);
            u.phase = LadderPhase::Enter { from: feet, yaw: body.loco.motion.yaw, t_s: 0.0 };
            tell(LadderStep::On(e.side));
        } else if c.command.pressed(sf_action::ActionClass::Jump) {
            c.command = emptied(&c.command);
            op(Op::Release);
            drop_body(&mut commands, u.entity, Some(&mut body));
            tell(LadderStep::LetGo(LetGo::Jump));
            return false;
        }
        let on = placed.world(point_at(ladder, u.ride.s_m));
        let (to, turned) = match &mut u.phase {
            LadderPhase::Asked => return true,
            LadderPhase::Enter { from, yaw: from_yaw, t_s } => {
                *t_s += dt;
                let k = share(*t_s, p.ladder_enter_s);
                let to = (from.lerp(on, k), *from_yaw + wrap_angle(yaw - *from_yaw) * k);
                if k >= 1.0 {
                    u.phase = LadderPhase::Ride;
                }
                to
            }
            LadderPhase::Ride => {
                let pushed = match u.ride.step(ladder, push(&c.command), p, dt) {
                    LadderAt::End(side) => Some(side),
                    LadderAt::Between => None,
                };
                let asked = std::mem::take(&mut u.off).then(|| u.ride.near_end(ladder, p.ladder_end_m)).flatten();
                let on = placed.world(point_at(ladder, u.ride.s_m));
                if let Some(side) = pushed.or(asked).filter(|s| entrance(*s).is_some_and(|e| valid(&e))) {
                    u.phase = LadderPhase::Exit { side, from: on, t_s: 0.0 };
                }
                (on, yaw)
            }
            LadderPhase::Exit { side, from, t_s } => {
                let side = *side;
                let to = entrance(side).map_or(*from, |e| placed.world(e.approach));
                if share(*t_s, p.ladder_exit_s) >= 1.0 {
                    op(Op::Release);
                    commands.entity(u.entity).try_remove::<(Carried, Operated)>();
                    tell(LadderStep::Off(side));
                    return false;
                }
                *t_s += dt;
                (from.lerp(to, share(*t_s, p.ladder_exit_s)), yaw)
            }
        };
        let rest = nearest_end(slot, ladder, u.ride.s_m, valid).map_or(to, |e| placed.world(e.approach));
        c.command = emptied(&c.command);
        u.put = Some(at(to));
        commands.entity(u.entity).try_insert((Carried { feet: at(to), yaw: turned, rest: (at(rest), yaw) }, Operated));
        true
    });
}

/// How much of a glide of `len_s` is done, eased at both ends.
fn share(t_s: f32, len_s: f32) -> f32 {
    let k = if len_s > 0.0 { (t_s / len_s).clamp(0.0, 1.0) } else { 1.0 };
    k * k * (3.0 - 2.0 * k)
}

/// Whether a hit, or another forced move, has `c`'s body.
pub(crate) fn forced(rules: Option<&ActionRules>, c: &ActionCharacter) -> bool {
    rules.and_then(|r| r.rules.get(c.state.mov)).is_some_and(|r| r.rule.kind == MoveKind::Forced)
}

/// A forced move started on a rider, or the host said so: it lets go on that tick.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn struck(
    mut commands: Commands,
    rules: Option<Res<ActionRules>>,
    mut bodies: Query<(&ActionCharacter, &mut ActionBody), With<Carried>>,
    mut riders: ResMut<LadderUses>,
    mut said: MessageReader<LetGoOfLadder>,
    mut out: MessageWriter<ClaimRequest>,
    mut reports: MessageWriter<LadderReport>,
) {
    let said: Vec<Entity> = said.read().map(|s| s.entity).collect();
    if riders.0.is_empty() {
        return;
    }
    riders.0.retain(|&key, u| {
        let Ok((c, mut body)) = bodies.get_mut(u.entity) else { return true };
        let why = match (forced(rules.as_deref(), c), said.contains(&u.entity)) {
            (true, _) => LetGo::Struck,
            (_, true) => LetGo::Host,
            _ => return true,
        };
        out.write(ClaimRequest(Request { user: key, priority: u8::MAX, op: Op::Release }));
        drop_body(&mut commands, u.entity, Some(&mut body));
        reports.write(LadderReport { user: key, entity: u.entity, slot: u.slot, step: LadderStep::LetGo(why) });
        false
    });
}
