//! NPC held props (IN9; superfargoth `interaction-carry.md` "NPC", `interaction-object-use.md`): a walker picks up
//! a loose item for a use and holds it in its hands, through the player's one link and the shared host
//! ([`crate::held_host`]).
//!
//! - **Ask.** [`HoldProp`] `{ holder, prop }` (a plan's `Pick`, AI31; a script): the walker gets a physics
//!   `Holder` on first use (limits from the pack's default Strength until NPC attributes reach physics), then
//!   its carrier grabs the item's body directly (`CarryInput::GrabBody`, no pick ray): one link, as the player's.
//!   A carrier grabs only once it has a view (`sf_physics_bevy::carry`, "Tick"): the walker's eye from its mover
//!   ([`walker_view`]), in a `TickView` given with the `Holder` and written every fixed tick ([`walker_tick_view`]).
//!   A walker is a child of its cell with no `CellCoord` of its own, so the camera's view source never sees it
//!   (BG-216: every NPC grab in the game came back `Nothing`, with no word). A grab the carrier refuses is a
//!   [`HoldRefused`] with a warning, never silence.
//! - **Link.** The carried item gets a `HeldProp` (class from the data layers' bindings, gates from its
//!   `<class>.carry` use) and its carry use starts at once: an NPC is always drawn in third person, so the prop
//!   rides its hand (kinematic on the hand pose, `held_host::place`), never the spring. An NPC holds only *for a
//!   use*: an item whose class has no carry use, or too heavy to carry (a drag), is let go at once with a
//!   warning (dragging furniture is IN6's).
//! - **Refused.** A hold the link lets go of at once (no carry use, a drag, no body) leaves a [`HoldRefused`] on the
//!   walker for whoever asked (an errand ends `Blocked`, AI31); the next ask clears it.
//! - **Ends.** [`LetGo`] `{ holder, at }` (a plan's `Place`, AI31) puts it down: where it is (`at: None`), or set
//!   upright on `at` (the errand's spot, its bottom on the spot: [`place_released`]) and left to settle; a use
//!   ending on its own (a stagger's `on_interrupt`) releases it (`held_host::ends`); the link goes with the grab.
//! - **Give** (IN45, interaction-carry.md "Give"). [`GiveProp`] `{ giver, receiver }` hands what the giver holds to
//!   the receiver over the same link: the giver's `CarryInput::Release` (at rest) and the receiver's `GrabBody` of the
//!   same body in the same frame, in that order (`apply_inputs` reads them in order), so the prop is never loose.
//!   Any two holders: a walker or the player body. Refused (a warning, nothing moves) unless the giver holds something,
//!   the receiver holds nothing (one holder at a time), it can carry the prop (its `HolderLimits`: carry, not drag),
//!   and their feet are within `ai.errand.reach_m`. A walker with no carrier gets one and the hand-over waits a frame
//!   for its first views ([`PendingGive`]); the giver keeps the prop meanwhile. Each side's link follows its carrier
//!   (the giver's use stops, the receiver's carry use starts). How long a giver waits is the errand's
//!   (`ai.errand.give_wait_s`, `crate::errand`).
//! - **Furniture** (`IN6b`, superfargoth `interaction-carry.md` "As built (IN6b)"): the prop may be a movable
//!   piece's `FurniturePivot` (a chair, a stool: a listed piece whose class has a carry use). The hold first loosens
//!   it (`LoosenFurniture`: a dynamic body, the class's `mass_kg`) and grabs it once it is loose; a refused loosen
//!   refuses the hold. The link takes the piece's class from the furniture registry. Put down, it rests once
//!   asleep (fixed again, slots follow, overlay).
//! - **A sequence of uses** (OU5). [`UseHeld`] `{ holder, use_id }` runs another use of the held prop's class
//!   (`cup.pick_up`, `cup.drink`, `cup.put_down`): it waits as a [`PendingHeldUse`], the running use is stopped and
//!   the link starts the pending one in its place (`held_host::ends`: a held use `Stopped` while the walker still
//!   holds hands the prop back to the link). Asked before the grab, it is the first use (a pick-up: the prop rests
//!   until the clip's `attach`). A one-shot use ends at its clip's end and the carry use takes over again; a use
//!   whose clip `release`s (the put-down) lets go at rest where the hand put it. A use of another class is refused.
//! - Carry gates on walker locomotion (`speed_mul` on the errand's walk) are the errand's (`crate::errand`).

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use sf_interaction_bevy::{
    ActiveUse, Furniture, FurniturePivot, FurnitureRefused, HeldProp, InteractionData, LoosenFurniture, ObjectUseData, ObjectUser, PieceState,
    StartUse, StopUse,
};
use sf_coords::WorldTransform;
use sf_records::RecordId;
use sf_physics_bevy::sf_physics::{BodyId, GrabMode};
use sf_ai_bevy::AiErrandSettings;
use sf_controller_bevy::Mover;
use sf_physics_bevy::sf_physics::HolderLimits;
use sf_physics_bevy::{CarryInput, HeldAttach, Holder, ItemBase, ItemPivot, Physics, PhysicsStreaming, TickView};

use crate::held_host::{HeldPresent, Releasing, carry_use, class_prop, held_prop, start_use};
use crate::walkers::Walker;

/// Gap left under a placed prop, m.
// tunables: const (contact skin: the placed body starts clear of the surface, not inside it)
const PLACE_SKIN_M: f32 = 0.005;

/// A walker picks up `prop` (an item pivot entity) for its carry use (module docs).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldProp {
    pub holder: Entity,
    pub prop: Entity,
}

/// A walker puts down what it holds: where it is, or on `at` (module docs, "Ends").
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct LetGo {
    pub holder: Entity,
    /// Where the prop's bottom goes (its rotation: the prop's upright facing); `None`: where it is.
    pub at: Option<WorldTransform>,
}

/// Hand what `giver` holds to `receiver` (IN45; a plan's `Give`, AI31): one holder at a time.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct GiveProp {
    pub giver: Entity,
    pub receiver: Entity,
}

/// Run `use_id` on what `holder` holds, in place of its running held use (module docs, "A sequence of uses").
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct UseHeld {
    pub holder: Entity,
    pub use_id: RecordId,
}

/// The held use the link starts next instead of the class's carry use (module docs, "A sequence of uses").
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct PendingHeldUse(pub RecordId);

/// A hand-over waiting a frame for the receiver's new carrier (module docs, "Give").
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct PendingGive {
    receiver: Entity,
}

/// The link let go of an asked hold at once (module docs, "Refused"): the prop it was asked for.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldRefused {
    pub prop: Entity,
}

/// A let-go with a place pose, waiting for the release (the carrier drops in `PhysicsSystems::Carry`).
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct PendingPlace {
    body: BodyId,
    at: WorldTransform,
}

/// A hold waiting for the walker's carrier (its first view is recorded the frame it is inserted), for a
/// furniture piece to come loose (`loosening`: asked), or for the carrier's answer to the grab (`grabbing`).
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct PendingHold {
    prop: Entity,
    loosening: bool,
    grabbing: bool,
}

/// A walker's eye, as its carrier sees (`sf_physics_bevy::carry`: looking along -Z): its mover's tick position at
/// the sight's eye height, along its facing (module docs, "Ask").
#[must_use]
pub fn walker_view(mover: &Mover) -> WorldTransform {
    let pose = mover.poses().1;
    WorldTransform {
        pos: pose.position.offset(bevy_math::Vec3::Y * (crate::sight::EYE_RATIO * mover.params.height)),
        rotation: pose.rotation * bevy_math::Quat::from_rotation_y(std::f32::consts::PI),
        scale: bevy_math::Vec3::ONE,
    }
}

/// A new walker carrier with its first view (module docs, "Ask").
fn walker_holder(mover: Option<&Mover>) -> (Holder, TickView) {
    (Holder::new(walker_limits()), TickView(mover.map(walker_view)))
}

/// Every fixed tick, after the movers: each walker carrier's eye, for the next step's hands (module docs, "Ask").
pub(crate) fn walker_tick_view(mut walkers: Query<(&Mover, &mut TickView), With<Walker>>) {
    for (mover, mut view) in &mut walkers {
        view.0 = Some(walker_view(mover));
    }
}

/// What a hold needs of furniture (module docs, "Furniture").
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct HoldFurniture<'w, 's> {
    registry: Option<Res<'w, Furniture>>,
    pivots: Query<'w, 's, &'static FurniturePivot>,
    loosen: MessageWriter<'w, LoosenFurniture>,
    refused: MessageReader<'w, 's, FurnitureRefused>,
}

/// Where a pending hold on a furniture piece is.
enum PieceHold {
    Grab(BodyId),
    Wait,
    Refused,
}

impl HoldFurniture<'_, '_> {
    /// The pending hold `p` on a piece (`None`: the prop is no furniture pivot); asks the loosen once.
    fn step(&mut self, p: &mut PendingHold, refused: &[sf_world::PlacementId]) -> Option<PieceHold> {
        let pivot = self.pivots.get(p.prop).ok()?;
        let Some(piece) = self.registry.as_deref().and_then(|f| f.get(pivot.id)) else { return Some(PieceHold::Refused) };
        Some(match piece.state {
            PieceState::Loose { body, .. } => PieceHold::Grab(body),
            _ if refused.contains(&pivot.id) => PieceHold::Refused,
            PieceState::Resident | PieceState::Rested { .. } => {
                if !p.loosening {
                    p.loosening = true;
                    self.loosen.write(LoosenFurniture { placement: pivot.id });
                }
                PieceHold::Wait
            }
            // A use moves it (the pull-out).
            PieceState::Promoted { .. } | PieceState::Moving { .. } => PieceHold::Refused,
        })
    }
}

/// [`UseHeld`] in: the use waits as a [`PendingHeldUse`]; a running held use is stopped so the link starts it.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn use_held(
    mut commands: Commands,
    mut asks: MessageReader<UseHeld>,
    walkers: Query<(Has<HeldProp>, Has<ActiveUse>), With<Walker>>,
    mut stops: MessageWriter<StopUse>,
) {
    for ask in asks.read() {
        let Ok((holding, in_use)) = walkers.get(ask.holder) else {
            warn!("npc use: {:?} is not a walker", ask.holder);
            continue;
        };
        commands.entity(ask.holder).insert(PendingHeldUse(ask.use_id.clone()));
        if holding && in_use {
            stops.write(StopUse { holder: ask.holder });
        }
    }
}

/// A walker as an ask reads it: its carrier, a hold already waiting, its mover (the carrier's first view).
type AskedWalker<'a> = (Option<&'a Holder>, Has<PendingHold>, Option<&'a Mover>);

/// Asks in: a carrier for the walker, then the grab of the item's body (module docs, "Ask").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn hold(
    mut commands: Commands,
    mut asks: MessageReader<HoldProp>,
    mut lets: MessageReader<LetGo>,
    walkers: Query<AskedWalker, With<Walker>>,
    mut pending: Query<(Entity, &mut PendingHold, &Holder)>,
    pivots: Query<&ItemPivot>,
    mut furniture: HoldFurniture,
    physics: Option<Res<Physics>>,
    streaming: Option<Res<PhysicsStreaming>>,
    mut carry: MessageWriter<CarryInput>,
) {
    let refused: Vec<sf_world::PlacementId> = furniture.refused.read().map(|r| r.placement).collect();
    for (e, mut p, holder) in &mut pending {
        if holder.carrier.held().is_some() {
            commands.entity(e).remove::<PendingHold>();
            continue;
        }
        if p.grabbing {
            // The carrier answered the grab (`PhysicsSystems::Carry`, last frame) and holds nothing.
            warn!("npc hold: {e:?}'s carrier did not grab {:?} (no view, no body, or too heavy: see the `carry:` line)", p.prop);
            commands.entity(e).remove::<PendingHold>().insert(HoldRefused { prop: p.prop });
            continue;
        }
        let piece = furniture.step(&mut p, &refused);
        if matches!(piece, Some(PieceHold::Wait)) {
            continue;
        }
        let ws = physics.as_deref().and_then(|ph| ph.worlds.active());
        let body = match piece {
            Some(PieceHold::Grab(body)) => Some(body),
            Some(_) => None,
            None => pivots.get(p.prop).ok().zip(ws).zip(streaming.as_deref()).and_then(|((pivot, ws), s)| s.body(ws, pivot.id)),
        };
        if let Some(body) = body {
            carry.write(CarryInput::GrabBody { holder: e, body });
            p.grabbing = true;
        } else {
            warn!("npc hold: {:?} is no item with a body in the active world, nor a piece that comes loose", p.prop);
            commands.entity(e).remove::<PendingHold>().insert(HoldRefused { prop: p.prop });
        }
    }
    for ask in asks.read() {
        let Ok((holder, waiting, mover)) = walkers.get(ask.holder) else {
            warn!("npc hold: {:?} is not a walker", ask.holder);
            continue;
        };
        if holder.is_some_and(|h| h.carrier.held().is_some()) || waiting {
            warn!("npc hold: {:?} already holds something (one at a time)", ask.holder);
            continue;
        }
        let mut c = commands.entity(ask.holder);
        c.remove::<HoldRefused>();
        if holder.is_none() {
            c.insert(walker_holder(mover));
        }
        c.insert(PendingHold { prop: ask.prop, loosening: false, grabbing: false });
    }
    for l in lets.read() {
        let held = walkers.get(l.holder).ok().and_then(|(h, ..)| h).and_then(|h| h.carrier.held());
        if let (Some(at), Some(body)) = (l.at, held) {
            carry.write(CarryInput::Release { holder: l.holder, velocity: bevy_math::Vec3::ZERO });
            commands.entity(l.holder).insert(PendingPlace { body, at });
        } else {
            carry.write(CarryInput::Drop(l.holder));
        }
    }
}

/// Whether a holder with `limits` carries a body of `mass` kg in its hands (not a drag): who may take a hand-over.
#[must_use]
pub fn can_carry(limits: &HolderLimits, mass: f32) -> bool {
    limits.mode_for(mass) == Some(GrabMode::Carry)
}

/// The limits of a walker's carrier (the pack's default Strength until NPC attributes reach physics).
#[must_use]
pub fn walker_limits() -> HolderLimits {
    mw_physics::holder_limits(mw_physics::DEFAULT_STRENGTH)
}

/// The hand-over: release and grab in one frame (module docs, "Give").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn give(
    mut commands: Commands,
    mut asks: MessageReader<GiveProp>,
    pending: Query<(Entity, &PendingGive)>,
    holders: Query<&Holder>,
    walkers: Query<(), With<Walker>>,
    feet: Query<&Mover>,
    (physics, settings): (Option<Res<Physics>>, Option<Res<AiErrandSettings>>),
    mut carry: MessageWriter<CarryInput>,
) {
    let reach = settings.map_or_else(|| AiErrandSettings::default().reach_m, |s| s.reach_m);
    let mut todo: Vec<GiveProp> = Vec::new();
    for (giver, p) in &pending {
        commands.entity(giver).remove::<PendingGive>();
        todo.push(GiveProp { giver, receiver: p.receiver });
    }
    todo.extend(asks.read().copied());
    for ask in todo {
        let Some(body) = holders.get(ask.giver).ok().and_then(|h| h.carrier.held()) else {
            warn!("give: {:?} holds nothing to give", ask.giver);
            continue;
        };
        let apart = feet.get(ask.giver).ok().zip(feet.get(ask.receiver).ok()).map(|(a, b)| a.loco.position.delta_f32(b.loco.position).with_y(0.0).length());
        if apart.is_none_or(|d| d > reach) {
            warn!("give: {:?} and {:?} are not within reach ({apart:?} m)", ask.giver, ask.receiver);
            continue;
        }
        let mass = physics.as_deref().and_then(|ph| ph.worlds.active_world()).and_then(|w| w.mode_mass(body));
        match holders.get(ask.receiver) {
            Ok(h) if h.carrier.held().is_some() => warn!("give: {:?} already holds something (one at a time)", ask.receiver),
            Ok(h) if mass.is_none_or(|m| !can_carry(&h.carrier.limits, m)) => {
                warn!("give: {:?} can't carry {body:?} ({mass:?} kg)", ask.receiver);
            }
            Ok(_) => {
                carry.write(CarryInput::Release { holder: ask.giver, velocity: bevy_math::Vec3::ZERO });
                carry.write(CarryInput::GrabBody { holder: ask.receiver, body });
            }
            Err(_) if walkers.contains(ask.receiver) => {
                commands.entity(ask.receiver).insert(walker_holder(feet.get(ask.receiver).ok()));
                commands.entity(ask.giver).insert(PendingGive { receiver: ask.receiver });
            }
            Err(_) => warn!("give: {:?} can't hold anything", ask.receiver),
        }
    }
}

/// After the release (`PhysicsSystems::Carry`): the let-go's prop set upright on its spot, its bottom on it
/// (the body's own bounds), at rest, then left to the solver (module docs, "Ends").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn place_released(
    mut commands: Commands,
    mut physics: Option<ResMut<Physics>>,
    placing: Query<(Entity, &PendingPlace, &Holder)>,
) {
    for (e, p, holder) in &placing {
        if holder.carrier.held() == Some(p.body) {
            continue;
        }
        commands.entity(e).remove::<PendingPlace>();
        let Some(w) = physics.as_deref_mut().and_then(|ph| ph.worlds.active_world_mut()) else { continue };
        let Some((min, _)) = w.local_bounds(p.body) else { continue };
        let up = p.at.rotation * min;
        let pose = WorldTransform { pos: p.at.pos.offset(bevy_math::Vec3::new(0.0, PLACE_SKIN_M - up.y, 0.0)), ..p.at };
        w.set_pose(p.body, pose);
        w.set_velocity(p.body, bevy_math::Vec3::ZERO, bevy_math::Vec3::ZERO);
        w.wake(p.body);
    }
}

type LinkBody<'a> = (
    Entity,
    &'a Holder,
    Option<&'a HeldProp>,
    Option<&'a HeldPresent>,
    (Has<ActiveUse>, Has<ObjectUser>, Has<Releasing>),
    Option<&'a PendingHeldUse>,
);

/// Grab → link and use; let-go → the link goes (module docs, "Link").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn link(
    mut commands: Commands,
    defs: Option<Res<InteractionData>>,
    uses: Res<ObjectUseData>,
    physics: Option<Res<Physics>>,
    streaming: Option<Res<PhysicsStreaming>>,
    bodies: Query<LinkBody, With<Walker>>,
    items: Query<(Entity, &ItemPivot, Option<&ItemBase>)>,
    pieces: (Query<(Entity, &FurniturePivot)>, Option<Res<Furniture>>),
    mut starts: MessageWriter<StartUse>,
    mut stops: MessageWriter<StopUse>,
    mut carry: MessageWriter<CarryInput>,
) {
    let Some(physics) = physics else { return };
    let table = uses.table();
    for (e, holder, held, present, (in_use, is_user, releasing), pending) in &bodies {
        match (holder.carrier.held(), held) {
            (None, _) if held.is_none() && present.is_none() => {}
            (None, _) => {
                if present.is_some_and(|p| p.use_started) || in_use {
                    stops.write(StopUse { holder: e });
                }
                commands.entity(e).remove::<(HeldProp, HeldPresent, Releasing, PendingHeldUse)>().insert(HeldAttach(None));
            }
            (Some(_), _) if present.is_some_and(|p| p.use_started) || releasing => {}
            (Some(body), _) => {
                let ws = physics.worlds.active();
                let item = ws.zip(streaming.as_deref()).and_then(|(ws, s)| {
                    items.iter().find(|(_, p, _)| &p.worldspace == ws && s.body(ws, p.id) == Some(body))
                });
                let piece = || {
                    let (ws, s) = ws.zip(streaming.as_deref())?;
                    let (prop, pivot) = pieces.0.iter().find(|(_, p)| &p.worldspace == ws && s.body(ws, p.id) == Some(body))?;
                    Some((prop, pieces.1.as_deref()?.get(pivot.id)?.class.clone()))
                };
                let held = match item {
                    Some((prop, _, base)) => Some(held_prop(prop, base, defs.as_deref(), table)),
                    None => piece().map(|(prop, class)| class_prop(prop, Some(class), table)),
                };
                let asked = pending.map(|p| &p.0).filter(|id| {
                    let ours = held.as_ref().is_some_and(|h| table.get(id).is_some_and(|u| h.class.as_ref() == Some(&u.class)));
                    if !ours {
                        warn!("npc use: {e:?} was asked for {} on a prop of another class ({:?}); carried instead", id.as_str(), held.as_ref().and_then(|h| h.class.as_ref()));
                    }
                    ours
                });
                let use_id = asked.cloned().or_else(|| held.as_ref().and_then(|h| carry_use(table, h)));
                if pending.is_some() {
                    commands.entity(e).remove::<PendingHeldUse>();
                }
                let carried = holder.carrier.mode() == Some(GrabMode::Carry);
                let (Some(held), Some(use_id), true) = (held, use_id, carried) else {
                    warn!("npc hold: {e:?} let go of {body:?}: no item with a carry use, or too heavy to carry (NPCs hold for a use)");
                    carry.write(CarryInput::Drop(e));
                    commands.entity(e).insert(HeldPresent::default());
                    if let Some(prop) = item.map(|(prop, ..)| prop).or_else(|| piece().map(|(prop, _)| prop)) {
                        commands.entity(e).insert(HoldRefused { prop });
                    }
                    continue;
                };
                let Some(w) = ws.and_then(|ws| physics.worlds.get(ws)) else { continue };
                info!("npc hold: {e:?} holds {:?} for {}", held.prop, use_id.as_str());
                if start_use(&mut commands, &mut starts, e, &held, use_id, w, body, is_user) {
                    commands.entity(e).insert(held);
                }
            }
        }
    }
}
