//! The one owner of a walker's body (superfargoth `interaction-activities.md`, "The performer"): [`WalkerBody`] holds what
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
use sf_interaction_bevy::sf_interaction::object_use::{Hands, PropMotion};
use sf_interaction_bevy::sf_interaction::performer::{Ask, Channel, Channels, Performer, Strength};
use sf_interaction_bevy::{ActiveUse, CARRY_USE, ObjectUseData, ObjectUser};
use sf_nav_bevy::NavSystems;
use sf_physics_bevy::Holder;
use sf_records::RecordId;

use crate::held_host::HeldHost;
use crate::npc_hold::UseAlign;
use crate::slot_use::WalkerSlotUse;

/// What may move a walker's body, the least important first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    /// An everyday gesture of somebody who stands about ([`crate::mannerism`]).
    Gesture,
    /// A light shown in the off hand (a torch at night, [`ask_hands`]): it moves nothing and keeps that hand.
    Light,
    /// Fetch, carry, place or give ([`crate::errand`]).
    Errand,
    /// What the hands hold and the object use they run ([`crate::npc_hold`]).
    Hands,
    /// A seat, bench or bed: the way in, the pose, the way out ([`crate::slot_use`]).
    Slot,
    /// A lamplighter's walk ([`crate::lamp_round`]).
    Lamp,
    /// A directive's walk ([`crate::directive_drive`]).
    Walk,
    /// An activity record ([`crate::activity`]); its slot use and its hands run below it.
    Activity,
    /// A greeting ([`crate::greeting`]).
    Greeting,
    /// A perception reaction or a fight's approach ([`crate::reaction`]).
    Reaction,
}

/// The hosts that run after the directives serve and before the corridor (`FixedUpdate`, in [`ControllerSystems::Drive`]),
/// in this order; the wander comes after the last.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostSystems {
    /// [`crate::activity`]: it directs the slot use and the hands.
    Activity,
    /// [`crate::slot_use`], then [`ask_slots`].
    Slot,
    /// [`crate::lamp_round`].
    Lamp,
    /// [`crate::errand`].
    Errand,
    /// [`crate::mannerism`]: it only borrows what the others left.
    Gesture,
}

/// Who has which channel of this walker's body (module docs).
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct WalkerBody(Performer<Part>);

impl WalkerBody {
    /// Whether a greeting has the body: it is not lent away meanwhile.
    pub fn greets(&self) -> bool {
        self.driver(Channel::Pose) == Some(Part::Greeting)
    }

    /// Sets what `part` asks for; without one it lets go.
    pub fn set(&mut self, part: Part, ask: Option<Ask>) {
        self.0.set(part, ask);
    }

    /// Who moves `channel`.
    #[must_use]
    pub fn driver(&self, channel: Channel) -> Option<Part> {
        self.0.driver(channel)
    }

    /// What `part` asks for, while it runs.
    #[must_use]
    pub fn asked(&self, part: Part) -> Option<Ask> {
        self.0.asked(part)
    }

    /// [`Performer::taken`].
    #[must_use]
    pub fn taken(&self, part: Part, channel: Channel) -> Option<Strength> {
        self.0.taken(part, channel)
    }

    /// Whether `part` must leave the body at once (what aborts has the pose).
    #[must_use]
    pub fn aborts(&self, part: Part) -> bool {
        self.taken(part, Channel::Pose) == Some(Strength::Abort)
    }

    /// Whether some part has the pose: the wander pauses.
    #[must_use]
    pub fn moved(&self) -> bool {
        self.0.held(Channel::Pose).is_some()
    }

    /// Whether some part took the pose at once: what a level path or a step with no part of its own yields to.
    #[must_use]
    pub fn aborted(&self) -> bool {
        self.0.held(Channel::Pose) == Some(Strength::Abort)
    }

    /// [`Performer::lends`].
    #[must_use]
    pub fn lends(&self, channels: Channels) -> bool {
        self.0.lends(channels)
    }

    /// Whether an errand may have the hands: nobody keeps one. A torch in the off hand stays there, the other carries.
    #[must_use]
    pub fn takes_errand(&self) -> bool {
        self.0.lends_beside(Part::Light, Channels::HANDS)
    }

    /// [`Performer::below`].
    #[must_use]
    pub fn below(&self, part: Part, channels: Channels) -> bool {
        self.0.below(part, channels)
    }
}

/// [`WalkerBody::set`], only when `part` asked for something else until now: a body is marked changed for a reason.
pub(crate) fn ask_for(body: &mut Mut<WalkerBody>, part: Part, ask: Option<Ask>) {
    if body.asked(part) != ask {
        body.set(part, ask);
    }
}

/// An ask that displaces: `needs`, and what it keeps from being lent.
pub(crate) const fn displace(needs: Channels, keeps: Channels) -> Ask {
    Ask { strength: Strength::Displace, needs, keeps }
}

/// How far the use is that a body's hands run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UseStage {
    /// The plain carry of what is held.
    Carry,
    /// Any other use.
    Works,
    /// It ended and let go; its clip plays on, the hand on its way back (`held_host`, "Follow-through").
    PlaysOn,
}

/// What a body's hands are at.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HandsAt {
    pub run: Option<UseStage>,
    /// Of the use's record: its hands, and whether the prop rides in the hand (else a piece is moved along).
    pub record: Option<(Hands, bool)>,
    /// The body moves onto the next use's stand pose.
    pub aligning: bool,
    pub holds: bool,
    pub left_handed: bool,
}

/// What they ask for. The body stays where it is under a reaching hand, so a use keeps the pose without moving it, until
/// its clip is over; a plain carry leaves both the pose and the head free.
pub(crate) fn hands_ask(at: HandsAt) -> Option<Ask> {
    if at.run.is_none() && !at.aligning && !at.holds {
        return None;
    }
    let one = |left: bool| if left { Channels::HAND_L } else { Channels::HAND_R };
    let hands = match at.record.map(|(hands, _)| hands) {
        Some(Hands::Both) => Channels::HANDS,
        Some(Hands::Left) => one(true),
        Some(Hands::Right) => one(false),
        Some(Hands::Either) | None => one(at.left_handed),
    };
    let moves = matches!(at.run, Some(UseStage::Works | UseStage::PlaysOn));
    // A clip that lifts a prop to the face has the head too; a piece pushed along is only looked at. A hand on its way back
    // from what it put down needs no look.
    let looks = Channels::GAZE.when(at.run == Some(UseStage::Works) && at.record.is_some());
    let in_hand = at.record.is_some_and(|(_, in_hand)| in_hand);
    Some(displace(
        hands.when(moves || (at.run.is_some() && !at.holds)).and(looks),
        hands.and(Channels::POSE.when(moves || at.aligning)).and(looks.when(in_hand)),
    ))
}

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
        // A slot use goes on without thinking: who sits down sits. An errand's asks are only written down.
        app.configure_sets(FixedUpdate, (HostSystems::Activity, HostSystems::Lamp, HostSystems::Gesture).in_set(sf_ai_bevy::AiThinkSystems));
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
