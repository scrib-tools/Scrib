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

use bevy_ecs::prelude::*;
use bevy_log::info;
use mw_graphs::names::params;
use sf_ai_bevy::AiLogicalBody;
use sf_ai_bevy::link_cross::LentBody;
use sf_anim_bevy::Animator;
use sf_controller_bevy::{Held, Mover};
use sf_interaction_bevy::{ActiveUse, InterruptCause, InterruptUse};
use sf_nav_bevy::{NavCorridor, NavQueries};
use sf_physics_bevy::{CarryInput, Holder};

use crate::activity::{ActivityOver, Outcome, WalkerActivity};
use sf_people_bevy::errand::WalkerErrand;
use sf_people_bevy::held_host::HeldHost;
use sf_people_bevy::npc_hold::{PendingGive, PendingHeldUse, PendingHold, UseAlign};
use sf_people_bevy::performer::{Part, WalkerBody};
use sf_people_bevy::slot_use::WalkerSlotUse;
use crate::walkers::{Walker, clear_corridor_goal};

/// What a lost body may be at.
type Uses = (
    Option<&'static WalkerActivity>,
    Option<&'static WalkerSlotUse>,
    Option<&'static mut NavCorridor>,
    Option<&'static Walker>,
    Option<&'static mut WalkerBody>,
    (Has<WalkerErrand>, Has<Holder>, Has<AiLogicalBody>),
);

#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct Lost<'w, 's> {
    commands: Commands<'w, 's>,
    bodies: Query<'w, 's, Uses>,
    queries: Option<ResMut<'w, NavQueries>>,
    over: MessageWriter<'w, ActivityOver>,
}

impl Lost<'_, '_> {
    fn end(&mut self, body: Entity, why: &str) {
        let Ok((activity, slot, nav, walker, parts, (errand, holder, logical))) = self.bodies.get_mut(body) else { return };
        if logical {
            // Tier 0 ends them itself.
            return;
        }
        let mut e = self.commands.entity(body);
        if walker.is_some() && (activity.is_some() || errand || holder) {
            e.try_insert(EmptyHands::default());
        }
        if let Some(mut nav) = nav
            && (activity.is_some_and(|a| a.walks(&nav)) || slot.is_some_and(|u| u.walks(&nav)))
        {
            clear_corridor_goal(&mut nav, self.queries.as_deref_mut());
            nav.follower.speed = walker.map_or(nav.follower.speed, |w| w.driver.walk_speed);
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
        e.try_remove::<crate::mannerism::MannerismRun>();
        if slot.is_some() {
            info!("slot use: {body} is over ({why})");
            e.try_remove::<WalkerSlotUse>();
        }
    }
}

/// A fight took the body, or it despawns. The walkers' hand feed (`held_host::walker_hands`) ends with the mover: what it
/// wrote goes with it (no other feed clears the trunk's reach), also from a body lent for a link ([`LentBody`]), which
/// comes back to what it was at.
pub(crate) fn on_mover_gone(
    removed: On<Remove<Mover>>,
    lent: Query<(), With<LentBody>>,
    mut lost: Lost,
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
pub(crate) fn on_loan_over(removed: On<Remove<LentBody>>, walks: Query<(), With<Mover>>, mut lost: Lost) {
    if !walks.contains(removed.entity) {
        lost.end(removed.entity, "its lent body stays a fighter's");
    }
}

/// A death, a knockdown or another physics layer holds the body.
pub(crate) fn on_held(added: On<Add<Held>>, mut lost: Lost) {
    lost.end(added.entity, "physics has its body");
}

/// A body that lets go of everything ([`empty_hands`]); removed once nothing was held or asked for a few frames.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct EmptyHands {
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
pub(crate) fn empty_hands(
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
