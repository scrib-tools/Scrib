//! The player moves furniture (IN6; superfargoth `interaction-carry.md` "The player moves furniture"): the `move` verb of
//! a piece's def layer (`base/records/object_use.ron`), offered while `mw.rules.interaction.move_furniture` is on.
//!
//! - **Refused, with a reason** (`gate`; the words: `mw_rpg_bevy` `use_outcome`): the player sits, someone else holds
//!   one of its slots or moves it, its class weighs more than the player can drag, or it cannot come loose.
//! - **Taken up**: the piece is loosened (`LoosenFurniture`), then the player's carrier grabs its body: carried when
//!   light, dragged when heavy (`sf_physics::HolderLimits::mode_for`). Turning, throwing and letting go are the
//!   carrier's (`crate::carry`).
//! - **Its slots** are off from the loosening until it rests (`FurnitureRested`), whoever carries it (an NPC loosens a
//!   piece the same way), so nobody walks to a seat that is in someone's hands. The framework writes where it rests to the overlay.

use std::collections::BTreeSet;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Time, Virtual};
use mw_game_core::player::PlayerBody;
use mw_interaction::data::{MOVES_FURNITURE, VERB_MOVE};
use mw_interaction::tunables::{MOVE_FURNITURE, MOVE_WAIT_S};
use sf_interaction::TagId;
use sf_interaction_bevy::{
    ActivationSystems, Furniture, FurnitureRefused, FurnitureRested, FurnitureSystems, IndexChange, InteractionClaims, InteractionUser,
    LoosenFurniture, ObjectUseData, PendingUses, PieceState, UseApproved, UseRefused,
};
use sf_physics_bevy::sf_physics::Layer;
use sf_physics_bevy::{CarryFeedback, CarryInput, CarryOutcome, Holder, Physics, PhysicsSystems};
use sf_script_bevy::PLAYER;
use sf_tunables_bevy::{Id, Tunables, TunablesAppExt};
use sf_world::PlacementId;

use crate::index::{ResidentFurniture, follow_rested, offer_slots};
use crate::input::PLAYER_USER;

/// The refusals (`UseRefused::reason`, as tags): the player sits; someone else uses or moves the piece; too heavy; it
/// cannot be moved at all.
pub const SEATED: &str = "move_seated";
pub const IN_USE: &str = "move_in_use";
pub const TOO_HEAVY: &str = "move_too_heavy";
pub const STUCK: &str = "move_stuck";

#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct MoveTunables {
    pub on: Id<bool>,
    pub wait_s: Id<f32>,
}

/// The piece the player asked to move and does not hold yet.
#[derive(Clone, Copy, Debug)]
struct Wish {
    ask: UseApproved,
    placement: PlacementId,
    left_s: f32,
    /// The carrier was asked; its answer is next.
    grabbing: bool,
}

/// The player's wish, and the pieces moved and not yet at rest (their slots are off).
#[derive(Resource, Debug, Default)]
pub(crate) struct Moved {
    wish: Option<Wish>,
    out: BTreeSet<PlacementId>,
}

pub(crate) fn add(app: &mut App) {
    let tunables = MoveTunables { on: app.add_tunable(&MOVE_FURNITURE).id(), wait_s: app.add_tunable(&MOVE_WAIT_S).id() };
    app.insert_resource(tunables)
        .init_resource::<Moved>()
        .add_message::<CarryFeedback>()
        .add_systems(Update, allow.after(crate::input::player_user))
        .add_systems(Update, gate.in_set(ActivationSystems::Gates).run_if(crate::uses_wait))
        .add_systems(Update, (ask, grab).chain().after(ActivationSystems::Default).before(PhysicsSystems::Carry))
        .add_systems(FixedUpdate, taken_up.after(FurnitureSystems::Drive).before(FurnitureSystems::Rest).run_if(on_message::<LoosenFurniture>))
        .add_systems(FixedUpdate, settle.after(follow_rested).after(FurnitureSystems::Rest).run_if(on_message::<FurnitureRested>));
}

pub(crate) fn forget(world: &mut World) {
    if let Some(mut moved) = world.get_resource_mut::<Moved>() {
        *moved = Moved::default();
    }
}

/// The player has the user tag the verb requires while the switch is on.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn allow(ids: Res<MoveTunables>, tunables: Res<Tunables>, mut users: Query<&mut InteractionUser, With<PlayerBody>>) {
    let (on, tag) = (tunables.read(ids.on), TagId::of(MOVES_FURNITURE));
    for mut user in users.iter_mut().filter(|u| u.tags.contains(&tag) != on) {
        if on {
            user.tags.push(tag);
        } else {
            user.tags.retain(|t| *t != tag);
        }
    }
}

fn is_move(verb: Option<TagId>) -> bool {
    verb == Some(TagId::of(VERB_MOVE))
}

/// Module docs, "Refused".
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn gate(
    mut pending: ResMut<PendingUses>,
    claims: Res<InteractionClaims>,
    furniture: Option<Res<Furniture>>,
    uses: Option<Res<ObjectUseData>>,
    physics: Option<Res<Physics>>,
    holders: Query<&Holder, With<PlayerBody>>,
) {
    for u in pending.uses_mut().iter_mut().filter(|u| u.activation.actor == PLAYER && is_move(u.verb)) {
        let target = PlacementId(u.activation.target.0);
        let other = |slot| claims.0.claim_on(slot).is_some_and(|c| c.user != PLAYER_USER);
        let reason = if claims.0.hold(PLAYER_USER).is_some() {
            Some(SEATED)
        } else if claims.0.held_slots(target).any(other) {
            Some(IN_USE)
        } else if let Some(piece) = furniture.as_deref().and_then(|f| f.get(target)) {
            let held = |body| physics.as_deref().and_then(|p| p.world(&piece.worldspace)?.layer(body)).is_some_and(|l| l.contains(Layer::HELD));
            let mass = uses.as_deref().and_then(|d| d.table().class(piece.class.as_ref()?)).and_then(|c| c.mass_kg);
            let limits = holders.iter().next().map(|h| h.carrier.limits);
            match piece.state {
                PieceState::Promoted { .. } | PieceState::Moving { .. } => Some(IN_USE),
                PieceState::Loose { body, .. } if held(body) => Some(IN_USE),
                _ => mass.zip(limits).filter(|(m, l)| l.mode_for(*m).is_none()).map(|_| TOO_HEAVY),
            }
        } else {
            Some(STUCK)
        };
        if let Some(reason) = reason {
            u.refuse(TagId::of(reason));
        }
    }
}

/// An approved Move: the piece is asked loose.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn ask(
    mut approved: MessageReader<UseApproved>,
    ids: Res<MoveTunables>,
    tunables: Res<Tunables>,
    mut moved: ResMut<Moved>,
    mut loosen: MessageWriter<LoosenFurniture>,
) {
    for u in approved.read().filter(|u| u.activation.actor == PLAYER && is_move(u.verb)) {
        let placement = PlacementId(u.activation.target.0);
        loosen.write(LoosenFurniture { placement });
        moved.wish = Some(Wish { ask: *u, placement, left_s: tunables.read(ids.wait_s), grabbing: false });
    }
}

/// Once the piece is loose the carrier grabs it; a piece that does not come loose, or that the carrier finds too heavy
/// (a class without a mass), is refused with its reason.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn grab(
    time: Option<Res<Time<Virtual>>>,
    furniture: Option<Res<Furniture>>,
    holders: Query<Entity, (With<Holder>, With<PlayerBody>)>,
    mut moved: ResMut<Moved>,
    mut stuck: MessageReader<FurnitureRefused>,
    mut answers: MessageReader<CarryFeedback>,
    mut carry: MessageWriter<CarryInput>,
    mut refused: MessageWriter<UseRefused>,
) {
    let stuck: Vec<PlacementId> = stuck.read().map(|r| r.placement).collect();
    let answers: Vec<CarryFeedback> = answers.read().copied().collect();
    let Some(mut wish) = moved.wish.take() else { return };
    let mut refuse = |reason: &str| {
        refused.write(UseRefused { activation: wish.ask.activation, verb: wish.ask.verb, reason: TagId::of(reason) });
    };
    let Ok(holder) = holders.single() else { return };
    if wish.grabbing && let Some(answer) = answers.iter().find(|a| a.holder == holder) {
        if matches!(answer.outcome, CarryOutcome::TooHeavy { .. }) {
            refuse(TOO_HEAVY);
        }
        return;
    }
    if stuck.contains(&wish.placement) {
        return refuse(STUCK);
    }
    let state = furniture.as_deref().and_then(|f| f.get(wish.placement)).map(|p| p.state);
    if let (false, Some(PieceState::Loose { body, .. })) = (wish.grabbing, state) {
        carry.write(CarryInput::GrabBody { holder, body });
        wish.grabbing = true;
    }
    wish.left_s -= time.map_or(0.0, |t| t.delta_secs());
    if wish.left_s > 0.0 {
        moved.wish = Some(wish);
    } else if !wish.grabbing {
        refuse(STUCK);
    }
}

/// A piece came loose, whoever takes it up: its slots are off.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn taken_up(
    mut asks: MessageReader<LoosenFurniture>,
    furniture: Option<Res<Furniture>>,
    resident: Res<ResidentFurniture>,
    mut moved: ResMut<Moved>,
    mut index: MessageWriter<IndexChange>,
) {
    let Some(furniture) = furniture else { return };
    for &LoosenFurniture { placement } in asks.read() {
        let loose = furniture.get(placement).is_some_and(|p| matches!(p.state, PieceState::Loose { .. }));
        if loose && moved.out.insert(placement) {
            offer_slots(&resident, placement, false, &mut index);
        }
    }
}

/// A moved piece came to rest: its slots are on again, where it stands.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn settle(
    mut rested: MessageReader<FurnitureRested>,
    resident: Res<ResidentFurniture>,
    mut moved: ResMut<Moved>,
    mut index: MessageWriter<IndexChange>,
) {
    for r in rested.read() {
        if moved.out.remove(&r.placement) {
            offer_slots(&resident, r.placement, true, &mut index);
        }
    }
}
