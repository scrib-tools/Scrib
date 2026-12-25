//! What an NPC's uses leave behind when its body leaves the walker's hands (superfargoth `interaction-activities.md`,
//! "Ending"): a fight promotes it to an action character (its [`Mover`] goes), a death, a knockdown or another physics
//! layer holds it ([`Held`]), it despawns. The hosts of the uses no longer step it then, so the ends are here, at once:
//!
//! - **The activity** ends `Preempted`: its directive stays on the stack and starts afresh when the walker is back.
//! - **The slot use** (an activity's or a `UseNear`'s) is removed: `slot_use::release_on_remove` releases the claim, stops
//!   the pose and the lead under way; a pulled-out chair stays where it is.
//! - **The hands** ([`EmptyHands`]): a running held use ends by its `on_interrupt`, what is still held after it is dropped.
//!   An errand's prop too: its errand fetches it again. An activity that is pre-empted with its body still the walker's
//!   lets go the same way.
//! - **The hands' and the trunk's reach** (`hand_ik_*`, `hand_body_*`) are cleared with the [`Mover`], whatever the body was at.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::info;
use sf_ai_bevy::{AiLogicalBody, clear_corridor_goal};
use sf_ai_bevy::link_cross::LentBody;
use sf_anim_bevy::Animator;
use sf_controller_bevy::{Held, Mover};
use sf_interaction_bevy::{ActiveUse, InterruptCause, InterruptUse};
use sf_nav_bevy::{NavCorridor, NavQueries};
use sf_physics_bevy::{CarryInput, Holder, PhysicsSystems};

use crate::activity::{ActivityInPlace, ActivityOver, Outcome, WalkerActivity};
use crate::errand::WalkerErrand;
use crate::held_host::HeldHost;
use crate::npc_hold::{PendingGive, PendingHeldUse, PendingHold, UseAlign};
use crate::performer::{Part, WalkerBody};
use crate::names::params;
use crate::slot_use::{Routine, WalkerSlotUse};

/// The ends of what a lost body was at. `W`: the person's [`Routine`].
pub fn add<W: Routine>(app: &mut App) {
    app.add_message::<ActivityOver>()
        .add_message::<ActivityInPlace>()
        .add_observer(on_mover_gone::<W>)
        .add_observer(on_loan_over::<W>)
        .add_observer(on_held::<W>);
}

/// The hands of a lost body let go ([`empty_hands`]), between the asks of [`crate::npc_hold::add`] and the carriers.
pub fn add_empty_hands(app: &mut App) {
    app.add_systems(
        Update,
        empty_hands.after(crate::npc_hold::give).before(PhysicsSystems::Carry).run_if(any_with_component::<EmptyHands>),
    );
}

/// What a lost body may be at.
type Uses<W> = (
    Option<&'static WalkerActivity>,
    Option<&'static WalkerSlotUse>,
    Option<&'static mut NavCorridor>,
    Option<&'static W>,
    Option<&'static mut WalkerBody>,
    (Has<WalkerErrand>, Has<Holder>, Has<AiLogicalBody>),
);

/// Somebody's body left the hands of what moved it (module docs), after its uses here ended: the game ends its own. The
/// entity may be gone by then.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct BodyLost {
    pub entity: Entity,
}

#[derive(bevy_ecs::system::SystemParam)]
pub struct Lost<'w, 's, W: Routine> {
    commands: Commands<'w, 's>,
    bodies: Query<'w, 's, Uses<W>>,
    queries: Option<ResMut<'w, NavQueries>>,
    over: MessageWriter<'w, ActivityOver>,
}

impl<W: Routine> Lost<'_, '_, W> {
    fn end(&mut self, body: Entity, why: &str) {
        let Ok((activity, slot, nav, routine, parts, (errand, holder, logical))) = self.bodies.get_mut(body) else { return };
        if logical {
            // Tier 0 ends them itself.
            return;
        }
        let mut e = self.commands.entity(body);
        if routine.is_some() && (activity.is_some() || errand || holder) {
            e.try_insert(EmptyHands::default());
        }
        if let Some(mut nav) = nav
            && (activity.is_some_and(|a| a.walks(&nav)) || slot.is_some_and(|u| u.walks(&nav)))
        {
            clear_corridor_goal(&mut nav, self.queries.as_deref_mut());
            nav.follower.speed = routine.and_then(Routine::walk_speed).or(activity.map(|a| a.walk_mps)).unwrap_or(nav.follower.speed);
        }
        if let Some(a) = activity {
            let id = a.activity().id.clone();
            info!("activity: {body} {} is over: pre-empted ({why})", id.as_str());
            self.over.write(ActivityOver { actor: body, directive: a.directive(), activity: id, choice: a.choice().cloned(), result: Ok(Outcome::Preempted) });
            e.try_remove::<WalkerActivity>();
            if let Some(mut parts) = parts {
                parts.set(Part::Activity, None);
            }
        }
        if slot.is_some() {
            info!("slot use: {body} is over ({why})");
            e.try_remove::<WalkerSlotUse>();
        }
        self.commands.trigger(BodyLost { entity: body });
    }
}

/// A fight took the body, or it despawns. The walkers' hand feed (`held_host::walker_hands`) ends with the mover: what it
/// wrote goes with it (no other feed clears the trunk's reach), also from a body lent for a link ([`LentBody`]), which
/// comes back to what it was at.
pub fn on_mover_gone<W: Routine>(
    removed: On<Remove<Mover>>,
    lent: Query<(), With<LentBody>>,
    mut lost: Lost<W>,
    movers: Query<&Mover>,
    mut animators: Query<&mut Animator>,
) {
    if let Some(mut a) = movers.get(removed.entity).ok().and_then(|m| animators.get_mut(m.animator?).ok()) {
        for weight in [params::HAND_IK_L, params::HAND_IK_R, params::HAND_BODY_L, params::HAND_BODY_R] {
            a.set_float(weight, 0.0);
        }
    }
    if lent.contains(removed.entity) {
        return;
    }
    lost.end(removed.entity, "its body is no walker's any more");
}

/// A lent body that is not given back: a fight kept it, it died, or it despawns.
pub fn on_loan_over<W: Routine>(removed: On<Remove<LentBody>>, walks: Query<(), With<Mover>>, mut lost: Lost<W>) {
    if !walks.contains(removed.entity) {
        lost.end(removed.entity, "its lent body stays a fighter's");
    }
}

/// A death, a knockdown or another physics layer holds the body.
pub fn on_held<W: Routine>(added: On<Add<Held>>, mut lost: Lost<W>) {
    lost.end(added.entity, "physics has its body");
}

/// A body that lets go of everything ([`empty_hands`]); removed once nothing was held or asked for a few frames.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct EmptyHands {
    /// Frames since its use was interrupted.
    interrupted: Option<u8>,
    /// Frames with nothing held.
    empty: u8,
}

/// Frames an interrupted use's own end takes to let go (`held_host::ends` reads it a frame later, the carrier the next).
// tunables: const (the schedule's own latency in frames, not a feel value)
const END_FRAMES: u8 = 3;

type Emptying = (
    Entity,
    &'static mut EmptyHands,
    Option<&'static Holder>,
    Has<ActiveUse>,
    Option<&'static mut HeldHost>,
);

/// `Update`, after the asks and before the carriers: each [`EmptyHands`] body lets go (module docs).
pub fn empty_hands(
    mut commands: Commands,
    mut bodies: Query<Emptying>,
    mut interrupt: MessageWriter<InterruptUse>,
    mut carry: MessageWriter<CarryInput>,
) {
    for (e, mut hands, holder, active, host) in &mut bodies {
        commands.entity(e).remove::<(PendingHold, PendingHeldUse, PendingGive, UseAlign)>();
        if let Some(mut host) = host.filter(|_| !active) {
            host.cut_follow_through();
        }
        if holder.is_none_or(|h| h.carrier.held().is_none()) {
            hands.empty += 1;
            // An ask written on the tick the body was lost is read this frame and grabs on the next.
            if hands.empty > END_FRAMES {
                commands.entity(e).remove::<EmptyHands>();
            }
            continue;
        }
        hands.empty = 0;
        match hands.interrupted {
            // The use's own rule first.
            None if active => {
                interrupt.write(InterruptUse { holder: e, cause: InterruptCause::Preempted });
                hands.interrupted = Some(0);
            }
            Some(n) if !active && n < END_FRAMES => hands.interrupted = Some(n + 1),
            // No use, or one that keeps the prop in the hand.
            _ => {
                carry.write(CarryInput::Drop(e));
            }
        }
    }
}
