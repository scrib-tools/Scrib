//! The one owner of a walker's body (superfargoth `interaction-activities.md`, "The performer"): [`WalkerBody`]
//! (`sf_people_bevy::performer`) holds what
//! every [`Part`] that moves the NPC asks for, channel by channel. Each host sets its part's ask when it steps and reads
//! here whether the body is its own this tick; none of them names another.
//!
//! - **The order** is [`Part`]'s: a perception reaction or a fight aborts what runs below it, a greeting borrows, a
//!   directive's walk or activity displaces. The wander and the level paths have no part: they run while the pose is free
//!   (a level path: while nothing aborts).
//! - **On the tick** the asks follow the schedule: reaction, the hands ([`ask_hands`]), greeting, directive, then the hosts in
//!   the order of [`HostSystems`]: activity, slot use ([`ask_slots`]), lamp round, errand, everyday gestures, then the wander.
//! - **A lost body** (a fight's promotion, physics) ends its parts in [`crate::body_lost`]; a removed slot use releases its
//!   channels with its claim.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use sf_anim_bevy::AnimSystems;
use sf_character::Readiness;
use sf_character_bevy::{CharacterReadiness, HeldProps};
use sf_controller_bevy::ControllerSystems;
use sf_interaction_bevy::sf_interaction::object_use::PropMotion;
use sf_interaction_bevy::sf_interaction::performer::{Ask, Channels};
use sf_interaction_bevy::{ActiveUse, CARRY_USE, ObjectUseData, ObjectUser};
use sf_nav_bevy::NavSystems;
use sf_physics_bevy::Holder;
use sf_people_bevy::held_host::HeldHost;
use sf_people_bevy::performer::{HandsAt, HostSystems, Part, UseStage, WalkerBody, displace, hands_ask};
use sf_records::RecordId;

use sf_controller_bevy::Mover;
use sf_people_bevy::npc_hold::{PendingHeldUse, PendingHold, UseAlign};
use crate::slot_use::WalkerSlotUse;

type HandsBody = (
    &'static mut WalkerBody,
    Option<&'static ActiveUse>,
    Option<&'static HeldHost>,
    Has<UseAlign>,
    Option<&'static Holder>,
    Option<&'static ObjectUser>,
    (Option<&'static HeldProps>, Option<&'static CharacterReadiness>),
);

/// What a light in the off hand asks for (the left: the graph's `torch` arm layer).
const LIGHT: Ask = displace(Channels::NONE, Channels::HAND_L);

/// What the hands do now ([`Part::Hands`]) and whether one holds a light up ([`Part::Light`]): before the
/// tick's hosts, and before the heads are turned.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn ask_hands(data: Option<Res<ObjectUseData>>, mut bodies: Query<HandsBody>) {
    let is_carry = |id: &RecordId| id.as_str().rsplit_once('.').is_some_and(|(_, name)| name == CARRY_USE);
    for (mut body, active, host, aligning, holder, user, (props, readiness)) in &mut bodies {
        let readiness = readiness.map_or_else(Readiness::default, |r| r.0);
        let light = props.is_some_and(|h| h.props.iter().any(|p| p.item.shows_off_hand_light(readiness))).then_some(LIGHT);
        if body.asked(Part::Light) != light {
            body.set(Part::Light, light);
        }
        let run = match active {
            Some(a) if is_carry(&a.use_id) => Some((UseStage::Carry, &a.use_id)),
            Some(a) => Some((UseStage::Works, &a.use_id)),
            None => host.and_then(HeldHost::plays_on_for).map(|id| (UseStage::PlaysOn, id)),
        };
        let record = run.and_then(|(_, id)| data.as_deref()?.get(id));
        let ask = hands_ask(HandsAt {
            run: run.map(|(stage, _)| stage),
            record: record.map(|u| (u.hands, matches!(u.prop_motion, PropMotion::FollowHand))),
            aligning,
            holds: holder.is_some_and(|h| h.carrier.held().is_some()),
            left_handed: user.is_some_and(|u| !u.right_handed),
        });
        if body.asked(Part::Hands) != ask {
            body.set(Part::Hands, ask);
        }
    }
}

/// What each slot use has of the body ([`Part::Slot`]), right after the uses stepped.
pub(crate) fn ask_slots(mut uses: Query<(&WalkerSlotUse, &mut WalkerBody)>) {
    for (u, mut body) in &mut uses {
        let ask = u.ask();
        if body.asked(Part::Slot) != ask {
            body.set(Part::Slot, ask);
        }
    }
}

/// Orders the hosts ([`HostSystems`]) and adds [`ask_hands`] where its readers run.
pub(crate) struct PerformerPlugin;

impl Plugin for PerformerPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            FixedUpdate,
            (HostSystems::Activity, HostSystems::Slot, HostSystems::Lamp, HostSystems::Errand, HostSystems::Gesture)
                .chain()
                .in_set(ControllerSystems::Drive)
                .after(crate::directive_drive::drive_directives)
                .before(NavSystems::Corridor),
        )
        .add_systems(
            FixedUpdate,
            ask_hands
                .in_set(ControllerSystems::Drive)
                .after(crate::reaction::ReactionSystems::React)
                .before(crate::greeting::GreetSystems::Decide)
                .before(crate::directive_drive::drive_directives),
        )
        .add_systems(
            PostUpdate,
            ask_hands.in_set(AnimSystems::Probe).after(ControllerSystems::Feed).before(crate::head_track::track_heads),
        );
    }
}

/// Adds the performer once, whichever host comes first.
pub(crate) fn add(app: &mut App) {
    if !app.is_plugin_added::<PerformerPlugin>() {
        app.add_plugins(PerformerPlugin);
    }
}

/// What a walker may be at with an object ([`turn_at_once`]).
type AtObject = (
    Option<&'static WalkerSlotUse>,
    Option<&'static Holder>,
    (Has<crate::activity::WalkerActivity>, Has<crate::errand::WalkerErrand>),
    (Has<ActiveUse>, Has<UseAlign>, Has<PendingHold>, Has<PendingHeldUse>),
);

/// `FixedUpdate`, after the walkers' drives and before the movers step: a walker at an object (an activity, an errand, a seat
/// or a prop) turns with its mover, never by a turn clip, which takes longer than the mover: its hands or its seat would start
/// from a body still turned away (the round the owner approved 2026-12-07 has no turn clips).
#[allow(clippy::type_complexity)] // system parameters
pub(crate) fn turn_at_once(mut walkers: Query<(&mut Mover, AtObject), Without<sf_controller_bevy::Dormant>>) {
    use sf_ai::slot_use::SlotPhase;
    for (mut mover, (slot, holder, (activity, errand), (used, aligned, hold, next))) in &mut walkers {
        let in_slot = slot.is_some_and(|u| !matches!(u.phase(), SlotPhase::Done | SlotPhase::Seeking { .. }));
        let at_once = in_slot || holder.is_some_and(|h| h.carrier.held().is_some()) || activity || errand || used || aligned || hold || next;
        if mover.turns_at_once != at_once {
            mover.turns_at_once = at_once;
        }
    }
}
