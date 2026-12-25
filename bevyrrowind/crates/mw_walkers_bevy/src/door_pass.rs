//! A walker opens a closed swing door on its path (`AI14f`, `docs/specs/ai-slots.md` section 5).
//! Load doors stay link crossings (`AI12`); this is the swing door a corridor runs through (the
//! leaf is left out of the navmesh bake, so a shut doorway is on the path, never a hole).
//!
//! **Canonical technique:** UE5 Smart Objects / navlink doors and `OpenMW`'s `AiPackage` door
//! handling (an NPC opens the door in its way and walks on; `aipackage.cpp` 302-308 @ 5f3aafb
//! refuses locked and trapped doors): the door is a slot with a queue, the opener stands clear of
//! the leaf, opens it through the same activation a player's `open` takes, passes and releases.
//!
//! - **Detect.** Each tick a walking walker (a navmesh corridor with a goal) looks for door slots
//!   within `ai.slots.door_probe_m` of its feet (the interaction index, the NPC user tag); a door
//!   whose target is closed and whose doorway plane the corridor's next segments (within the same
//!   probe length) cross, within the leaf's span, starts a pass.
//! - **Refused** doors (the adapter's [`NpcRefusedDoors`]: locked, trapped or scripted) are never
//!   activated: the walker waits at the wait point, a [`WalkerDoorRefused`] goes out (the use fails
//!   `DoorRefused`), and after `ai.slots.repick_s` the pass ends and the next tick tries again.
//!   The corridor still runs through the door: filtering it out is the navmesh's (`NV10a`). A creature that opens no
//!   doors ([`crate::walkers::record_opens_doors`]) meets every shut door as a refused one.
//! - **Claim.** A walker holding nothing asks `Enqueue` on the door's slot (doors queue): a claim
//!   is occupied at once (no lease while it passes), a ticket waits (renewed each tick) until it
//!   is promoted. A walker already holding a slot (walking to its chair) cannot hold a second one
//!   (`Refusal::UserBusy`): it opens without a ticket, and so the door does not close behind it.
//!   A refused ask opens without a ticket too.
//! - **Wait point.** Morrowind doors are one-way and a leaf sweeping into a capsule pauses, so the
//!   walker stops on its path before the doorway out of the arc: on the swing side the leaf's
//!   length plus the capsule radius from the doorway plane, on the other side the radius (it
//!   starts to stand its braking glide earlier, from its speed and velocity spring). The
//!   swing side is the core's `swing_sign` with no user position (a walker has no `ActionBody`,
//!   so the door default sees the doorway as the shell does). One that starts inside the arc walks straight out of it
//!   first; with no room to, it asks after `ai.slots.repick_s` all the same.
//! - **Out of the way.** A leaf waits for whoever stands in its path, so every walker in the arc of a swinging leaf,
//!   whoever moved it, walks out of it: into the room of an opening one, to the nearer side of a closing one (`OpenMW`'s
//!   `AiAvoidDoor`). Without this a door and the one who stands behind it wait for each other for good (BG-408).
//!   A fighter has no `MoveIntent`: [`fighters_make_way`] gives it an [`NpcSteer`] over whatever its fight or its
//!   reaction asked, and takes it back once it is clear ([`MakingWay`]).
//! - **Open** with an `ActivateCommand` (`open`, no slot) as the walker's `InteractionUser` (one
//!   is inserted when it has none: the serving directive's claim priority, else the ambient one);
//!   it waits while the leaf moves, then walks through. A door still shut `ai.slots.repick_s`
//!   after the ask (a gate refused it) counts as refused.
//! - **Pass.** On the far side by the capsule radius the claim is released, which arms the core's
//!   close-behind for its opener. A reaction owning the actor, the corridor losing its goal, the
//!   door leaving the shell, demotion or despawn end the pass; removing [`WalkerDoorPass`]
//!   releases its claim or ticket (never a hold it did not take).
//!
//! Not saved (claims are not; the next tick detects again). Host only.

use std::collections::{BTreeMap, HashSet};

use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_ai_bevy::{AiActor, AiDirectives, AiEngaged, AiLogicalBody, AiSlotSettings, AiWalking, AiWary};
use sf_character_bevy::Character;
use sf_combat_bevy::npc::{NpcEngage, NpcSteer};
use sf_controller::{Locomotion, LocomotionIntent};
use sf_controller_bevy::{Dormant, MoveIntent, Mover, MoverParams};
use sf_ids::ActorKey;
use sf_interaction_bevy::sf_interaction::{
    Granted, Hold, KindTag, Op, Request, SlotRef, SlotTerms, SlotUser, TagFilter, TagId, UserKey, VERB_OPEN, swing_sign,
};
use sf_interaction_bevy::{ActivateCommand, ClaimAnswered, ClaimRequest, Door, DoorSweeps, Doors, InteractionClaims, InteractionIndex, InteractionSettings, InteractionUser};
use sf_nav_bevy::NavCorridor;
use sf_script::Handle;
use sf_sky_bevy::GameClock;
use sf_world::PlacementId;

use crate::performer::WalkerBody;
use crate::slot_use::{npc_tags, point_in, priority_of};
use crate::walkers::{WalkerContent, record_opens_doors};

/// The swing doors NPCs never open (the adapter fills it: locked, trapped, or a door script that
/// answers activation). Empty by default.
#[derive(Resource, Clone, Debug, Default)]
pub struct NpcRefusedDoors(pub HashSet<PlacementId>);

/// A pass met a refused door: the use fails `DoorRefused` (module docs).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkerDoorRefused {
    pub actor: ActorKey,
    pub door: PlacementId,
}

/// Where a pass is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassPhase {
    /// The `Enqueue` is out; its answer comes on a later tick (missed for `ai.slots.repick_s`: the claim table decides).
    Asking,
    /// Holds a ticket; waits for its promotion.
    Queued,
    /// May open: stops at the wait point, opens, waits for the leaf.
    Opening,
    /// The door is open: walks through.
    Passing,
    /// A refused door: waits at the wait point until the retry.
    Refused,
}

/// A walker's pass through one swing door (module docs). Not saved.
#[derive(Component, Clone, Debug)]
pub struct WalkerDoorPass {
    door: PlacementId,
    slot: SlotRef,
    key: UserKey,
    priority: u8,
    /// The side of the doorway plane it came from (+1 the swing side, -1 the other).
    side: f32,
    phase: PassPhase,
    /// It holds the door's claim or ticket (released when the pass ends).
    holds: bool,
    /// When it sent its `open` (game s), if it did.
    asked_open: Option<f64>,
    /// Refused: when it tries again; opening: when it stops looking for room to stand clear (game s).
    retry_at: f64,
}

impl WalkerDoorPass {
    /// Where the pass is.
    #[must_use]
    pub fn phase(&self) -> PassPhase {
        self.phase
    }

    /// The door it passes.
    #[must_use]
    pub fn door(&self) -> PlacementId {
        self.door
    }
}

/// Feet farther than this from a leaf's middle stand on another storey, m.
const STOREY_M: f32 = 2.0; // tunables: const (geometry: a doorway's height)

/// A swing door's doorway in the world: the closed leaf's plane, its span and its swing side.
#[derive(Clone, Copy, Debug)]
struct Doorway {
    /// The closed leaf's centre.
    centre: Vec3,
    /// Unit normal of the closed leaf's plane, toward the side the leaf swings into.
    normal: Vec3,
    hinge: Vec3,
    /// Unit, hinge toward the leaf's free edge.
    along: Vec3,
    /// The leaf's length, hinge to free edge.
    leaf: f32,
}

impl Doorway {
    fn of(door: &Door) -> Option<Self> {
        let (_, _, def) = door.def.door()?;
        let axis = def.axis.try_normalize()?;
        let arm = door.doorway - def.hinge;
        let r = arm - axis * arm.dot(axis);
        let n = axis.cross(r).try_normalize()?;
        // The shell's door default passes the doorway when the user has no `ActionBody`.
        let sign = f32::from(swing_sign(def, door.doorway, Some(door.doorway)));
        let rotation = door.object.rotation;
        Some(Self {
            centre: point_in(&door.object, door.doorway),
            normal: rotation * (n * sign),
            hinge: point_in(&door.object, def.hinge),
            along: rotation * r.normalize(),
            leaf: 2.0 * r.length(),
        })
    }

    /// Signed distance of `p` from the plane (+ on the swing side).
    fn side(&self, p: Vec3) -> f32 {
        (p - self.centre).dot(self.normal)
    }

    /// Whether the segment `a`-`b` crosses the plane within the leaf's span (`margin` wider).
    fn crossed_by(&self, a: Vec3, b: Vec3, margin: f32) -> bool {
        let (da, db) = (self.side(a), self.side(b));
        // Both on one side, or the segment lies in the plane (no single crossing point).
        if da * db > 0.0 || (da - db).abs() <= f32::EPSILON {
            return false;
        }
        let x = a.lerp(b, da / (da - db));
        (-margin..=self.leaf + margin).contains(&(x - self.hinge).dot(self.along))
    }

    /// How far from the plane a walker from `side` waits: out of the leaf's arc (module docs).
    fn clearance(&self, side: f32, radius: f32) -> f32 {
        if side > 0.0 { self.leaf + radius } else { radius }
    }

    /// Whether the leaf would come to a body at `p`: on its swing side, nearer than where a walker waits (half a radius of
    /// slack, so one who waits is clear).
    fn in_arc(&self, p: Vec3, radius: f32) -> bool {
        let (side, along) = (self.side(p), (p - self.hinge).dot(self.along));
        let reach = self.leaf + 0.5 * radius;
        side > 0.0 && side < reach && (-radius..reach).contains(&along) && (p.y - self.centre.y).abs() < STOREY_M
    }

    /// The way out of the arc of a leaf that is opening or closing, unit.
    fn way_out(&self, p: Vec3, opening: bool) -> Vec3 {
        if opening || self.side(p) > 0.5 * self.leaf { self.normal } else { -self.normal }
    }
}

/// Whether the path from `feet` through `corners`, cut at `probe` metres, crosses `door`.
fn path_crosses(door: &Doorway, feet: Vec3, corners: impl Iterator<Item = Vec3>, probe: f32, margin: f32) -> bool {
    let mut from = feet;
    let mut left = probe;
    for corner in corners {
        let d = from.distance(corner);
        let to = if d > left { from.lerp(corner, left / d) } else { corner };
        if door.crossed_by(from, to, margin) {
            return true;
        }
        left -= d;
        if left <= 0.0 {
            break;
        }
        from = corner;
    }
    false
}

/// How far the mover glides once its intent stands: the speed over its braking velocity spring
/// (exponential decay, `v * halflife / ln 2`, the upper bound of the critically damped spring).
pub(crate) fn brake_m(params: &MoverParams, loco: &Locomotion) -> f32 {
    let springs = &params.springs;
    let halflife = springs.halflife_brake.unwrap_or(springs.halflife_velocity);
    loco.motion.velocity.with_y(0.0).length() * halflife / std::f32::consts::LN_2
}

/// Stands the mover where it is, facing `at`.
fn stand(mover: &Mover, intent: &mut MoveIntent, at: Vec3) {
    let to = at - mover.loco.position.to_f64().as_vec3();
    let facing = if to.x.abs() + to.z.abs() > f32::EPSILON { to.x.atan2(to.z) } else { mover.loco.motion.yaw };
    intent.0 = LocomotionIntent { desired_facing: Some(facing), ..LocomotionIntent::IDLE };
}

/// Walks the mover along `way` at `speed`, facing `at`.
fn step_out(mover: &Mover, intent: &mut MoveIntent, way: Vec3, speed: f32, at: Vec3) {
    stand(mover, intent, at);
    intent.0.desired_velocity = way.with_y(0.0).normalize_or_zero() * speed;
}

/// The answers to this tick's `Enqueue` requests, by user.
fn enqueue_answers(answered: &mut MessageReader<ClaimAnswered>) -> BTreeMap<UserKey, Option<Granted>> {
    answered
        .read()
        .filter(|a| matches!(a.request.op, Op::Enqueue { .. }))
        .map(|a| (a.request.user, a.result.ok()))
        .collect()
}

/// The doors that swing this tick, and whether each opens.
fn swinging(sweeps: &DoorSweeps, doors: &Doors) -> Vec<(Doorway, bool)> {
    sweeps.iter().filter_map(|(id, _)| doors.get(id)).filter_map(|d| Some((Doorway::of(d)?, d.state.open))).collect()
}

/// A fighter that walks out of a swinging leaf's arc: its [`NpcSteer`] is [`fighters_make_way`]'s.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MakingWay;

/// Fighters in the arc of a swinging leaf walk out of it (module docs, "Out of the way").
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn fighters_make_way(
    sweeps: Res<DoorSweeps>,
    doors: Res<Doors>,
    fighters: Query<
        (Entity, &ActionBody, Has<NpcEngage>, Has<MakingWay>, (Has<AiWary>, Has<AiEngaged>, Has<AiWalking>)),
        (With<AiActor>, With<ActionCharacter>, Without<crate::physics::Dead>, Without<sf_ai_bevy::link_cross::LentBody>),
    >,
    mut commands: Commands,
) {
    let swinging = swinging(&sweeps, &doors);
    for (entity, body, engaged, making_way, (wary, fighting, walking)) in &fighters {
        let feet = body.loco.position.to_f64().as_vec3();
        let Some((way, opening)) = swinging.iter().find(|(way, _)| way.in_arc(feet, body.params.radius)) else {
            if making_way {
                let mut e = commands.entity(entity);
                e.remove::<(MakingWay, NpcSteer)>();
                // Nobody else steers it: the engagement was this system's.
                if !wary && !fighting && !walking {
                    e.remove::<NpcEngage>();
                }
            }
            continue;
        };
        let to = body.loco.position.offset(way.way_out(feet, *opening) * way.clearance(1.0, body.params.radius));
        let mut e = commands.entity(entity);
        e.insert((MakingWay, NpcSteer { to, gait: 1.0 }));
        if !engaged {
            e.insert(NpcEngage { target: None });
        }
    }
}

/// `FixedUpdate`, after the corridor and the held intents: detects, steps and ends each walker's
/// door pass (module docs). Runs only with the interaction shell's claim table.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines, clippy::type_complexity)]
pub(crate) fn drive_door_passes(
    clock: Option<Res<GameClock>>,
    (slots, refused, store): (Option<Res<AiSlotSettings>>, Option<Res<NpcRefusedDoors>>, Option<Res<AiDirectives>>),
    (interact, claims, index, doors): (Res<InteractionSettings>, Res<InteractionClaims>, Res<InteractionIndex>, Res<Doors>),
    (sweeps, content): (Res<DoorSweeps>, Option<Res<WalkerContent>>),
    mut answered: MessageReader<ClaimAnswered>,
    (mut out, mut activate, mut refusals): (MessageWriter<ClaimRequest>, MessageWriter<ActivateCommand>, MessageWriter<WalkerDoorRefused>),
    mut commands: Commands,
    mut walkers: Query<(
        (Entity, &AiActor, &Mover, &mut MoveIntent),
        (Option<&NavCorridor>, Option<&mut WalkerDoorPass>, Option<&InteractionUser>, Option<&WalkerBody>, Option<&Character>),
        (Has<Dormant>, Has<AiLogicalBody>),
    )>,
) {
    let now_s = clock.map_or(0.0, |c| {
        #[allow(clippy::cast_precision_loss, reason = "game milliseconds: exact below 2^53")]
        let s = c.now.0 as f64 / 1000.0;
        s
    });
    let slots = slots.map_or_else(AiSlotSettings::default, |s| *s);
    let answers = enqueue_answers(&mut answered);
    let tags: Vec<TagId> = npc_tags().collect();
    let swinging = swinging(&sweeps, &doors);
    for ((entity, actor, mover, mut intent), (nav, pass, user, body, character), (dormant, logical)) in &mut walkers {
        let key = UserKey::Actor(actor.0);
        let walking = nav.filter(|n| n.goal.is_some() && n.corridor.is_some());
        if dormant || logical || body.is_some_and(WalkerBody::aborted) {
            if pass.is_some() {
                commands.entity(entity).remove::<WalkerDoorPass>();
            }
            continue;
        }
        let feet = mover.loco.position.to_f64().as_vec3();
        let radius = mover.params.radius;
        let speed = nav.map_or(0.0, |n| n.follower.speed);
        if let Some((way, opening)) = swinging.iter().find(|(way, _)| way.in_arc(feet, radius)) {
            step_out(mover, &mut intent, way.way_out(feet, *opening), speed, way.centre);
            continue;
        }
        let Some(mut pass) = pass else {
            let Some(nav) = walking else { continue };
            let corners = || nav.corridor.iter().flat_map(|c| c.corners().iter().map(|l| l.pos.to_f64().as_vec3()));
            let hit = index
                .0
                .find_slots(feet, slots.door_probe_m, &TagFilter::default(), SlotUser { tags: &tags, need: None }, |_| 1.0)
                .filter(|(s, _)| index.0.get(*s).is_some_and(|e| e.kind == KindTag::Door))
                .find_map(|(s, _)| {
                    let door = doors.get(s.placement).filter(|d| !d.state.open)?;
                    let way = Doorway::of(door)?;
                    path_crosses(&way, feet, corners(), slots.door_probe_m, radius).then_some((s, way))
                });
            let Some((slot, way)) = hit else { continue };
            let source = store.as_ref().and_then(|s| s.get(actor.0)).and_then(|s| s.serving()).map(|d| d.spec.source);
            let priority = source.map_or(interact.0.priority_ambient, |s| priority_of(s, &interact));
            let side = if way.side(feet) > 0.0 { 1.0 } else { -1.0 };
            let mut pass = WalkerDoorPass {
                door: slot.placement,
                slot,
                key,
                priority,
                side,
                phase: PassPhase::Opening,
                holds: false,
                asked_open: None,
                retry_at: now_s + f64::from(slots.repick_s),
            };
            let opens = content.as_deref().zip(character).is_none_or(|(c, ch)| record_opens_doors(c, ch));
            if !opens || refused.as_ref().is_some_and(|r| r.0.contains(&slot.placement)) {
                pass.phase = PassPhase::Refused;
                refusals.write(WalkerDoorRefused { actor: actor.0, door: slot.placement });
            } else {
                if user.is_none() {
                    commands.entity(entity).insert(InteractionUser { user: key, actor: Handle(actor.0.0), priority, tags: tags.iter().copied().collect() });
                }
                let def = doors.get(slot.placement).and_then(|d| d.def.slots.get(usize::from(slot.slot)));
                if claims.0.hold(key).is_none()
                    && let Some(def) = def
                {
                    let mut terms = SlotTerms::of(def, claims.0.params());
                    terms.enabled = index.0.get(slot).is_some();
                    out.write(ClaimRequest(Request { user: key, priority, op: Op::Enqueue { slot, terms, tags: tags.iter().copied().collect() } }));
                    pass.phase = PassPhase::Asking;
                }
            }
            commands.entity(entity).insert(pass);
            continue;
        };
        let Some((door, way)) = doors.get(pass.door).and_then(|d| Doorway::of(d).map(|w| (d, w))) else {
            // The door left the shell (its cell unloaded).
            commands.entity(entity).remove::<WalkerDoorPass>();
            continue;
        };
        let at_wait =
            way.side(feet) * pass.side > 0.0 && way.side(feet).abs() <= way.clearance(pass.side, radius) + brake_m(&mover.params, &mover.loco);
        let in_arc = way.in_arc(feet, radius);
        match pass.phase {
            PassPhase::Asking => match answers.get(&key) {
                Some(Some(Granted::Claimed)) => {
                    pass.holds = true;
                    pass.phase = PassPhase::Opening;
                    out.write(ClaimRequest(Request { user: key, priority: pass.priority, op: Op::Occupy { slot: pass.slot } }));
                }
                Some(Some(Granted::Queued { .. })) => {
                    pass.holds = true;
                    pass.phase = PassPhase::Queued;
                }
                // Refused (a full queue, a filter): opens without a ticket.
                Some(_) => pass.phase = PassPhase::Opening,
                // The answer was said while nobody listened (`ai.run off`): the claim table knows it, else it opens without one.
                None if now_s >= pass.retry_at => {
                    pass.holds = matches!(claims.0.hold(key), Some(Hold::Claim(s) | Hold::Ticket(s)) if s == pass.slot);
                    pass.phase = if pass.holds { PassPhase::Queued } else { PassPhase::Opening };
                    pass.retry_at = now_s + f64::from(slots.repick_s);
                }
                None => {}
            },
            PassPhase::Queued => match claims.0.hold(key) {
                Some(Hold::Claim(s)) if s == pass.slot => {
                    pass.phase = PassPhase::Opening;
                    out.write(ClaimRequest(Request { user: key, priority: pass.priority, op: Op::Occupy { slot: pass.slot } }));
                }
                Some(Hold::Ticket(_)) => {
                    out.write(ClaimRequest(Request { user: key, priority: pass.priority, op: Op::Renew }));
                }
                // The ticket lapsed: opens without one.
                _ => {
                    pass.holds = false;
                    pass.phase = PassPhase::Opening;
                }
            },
            PassPhase::Opening => {
                if door.state.open && !door.state.is_moving() {
                    pass.phase = PassPhase::Passing;
                } else if !door.state.open && !door.state.is_moving() {
                    match pass.asked_open {
                        None if at_wait && (!in_arc || now_s >= pass.retry_at) => {
                            activate.write(ActivateCommand {
                                user: key,
                                actor: Handle(actor.0.0),
                                target: pass.door,
                                verb: Some(VERB_OPEN),
                                slot: None,
                                priority: pass.priority,
                                tags: tags.iter().copied().collect(),
                            });
                            pass.asked_open = Some(now_s);
                        }
                        Some(at) if now_s - at >= f64::from(slots.repick_s) => {
                            // Still shut: a gate refused the use.
                            pass.phase = PassPhase::Refused;
                            pass.retry_at = now_s + f64::from(slots.repick_s);
                            refusals.write(WalkerDoorRefused { actor: actor.0, door: pass.door });
                        }
                        _ => {}
                    }
                }
            }
            PassPhase::Passing => {
                if walking.is_none() || (way.side(feet) * pass.side < 0.0 && way.side(feet).abs() >= radius) {
                    commands.entity(entity).remove::<WalkerDoorPass>();
                    continue;
                }
            }
            PassPhase::Refused => {
                if now_s >= pass.retry_at {
                    commands.entity(entity).remove::<WalkerDoorPass>();
                    continue;
                }
            }
        }
        // Short of the open doorway: stand out of the leaf's arc, facing it.
        if pass.phase != PassPhase::Passing && at_wait {
            if in_arc {
                step_out(mover, &mut intent, way.normal, speed, way.centre);
            } else {
                stand(mover, &mut intent, way.centre);
            }
        }
    }
}

/// A removed pass (its end, demotion, despawn) releases the claim or ticket it took.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn release_on_remove(
    removed: On<Remove<WalkerDoorPass>>,
    passes: Query<&WalkerDoorPass>,
    messages: Option<ResMut<Messages<ClaimRequest>>>,
) {
    let (Ok(p), Some(mut messages)) = (passes.get(removed.entity), messages) else { return };
    if p.holds {
        messages.write(ClaimRequest(Request { user: p.key, priority: p.priority, op: Op::Release }));
    }
}
