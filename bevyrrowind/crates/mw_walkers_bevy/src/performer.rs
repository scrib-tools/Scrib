//! The one owner of a walker's body (superfargoth `interaction-activities.md`, "The performer"): [`WalkerBody`] holds what
//! every [`Part`] that moves the NPC asks for, channel by channel. Each host sets its part's ask when it steps and reads
//! here whether the body is its own this tick; none of them names another.
//!
//! - **The order** is [`Part`]'s: a perception reaction or a fight aborts what runs below it, a greeting borrows, a
//!   directive's walk or activity displaces. The wander and the level paths have no part: they run while the pose is free
//!   (a level path: while nothing aborts).
//! - **On the tick** the asks follow the schedule: reaction, the hands ([`ask_hands`]), greeting, directive, activity, slot
//!   use ([`ask_slots`]), lamp round, errand, then the wander.
//! - **A lost body** (a fight's promotion, physics) ends its parts in [`crate::body_lost`]; a removed slot use releases its
//!   channels with its claim.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use sf_anim_bevy::AnimSystems;
use sf_controller_bevy::ControllerSystems;
use sf_interaction_bevy::sf_interaction::object_use::{Hands, ObjectUse, PropMotion};
use sf_interaction_bevy::sf_interaction::performer::{Ask, Channel, Channels, Performer, Strength};
use sf_interaction_bevy::{ActiveUse, CARRY_USE, ObjectUseData, ObjectUser};
use sf_physics_bevy::Holder;

use crate::npc_hold::UseAlign;
use crate::slot_use::WalkerSlotUse;

/// What may move a walker's body, the least important first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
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

/// Who has which channel of this walker's body (module docs).
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct WalkerBody(Performer<Part>);

impl WalkerBody {
    /// Sets what `part` asks for; without one it lets go.
    pub fn set(&mut self, part: Part, ask: Option<Ask>) {
        self.0.set(part, ask);
    }

    /// Who moves `channel`.
    #[must_use]
    pub fn driver(&self, channel: Channel) -> Option<Part> {
        self.0.driver(channel)
    }

    /// How the pose is taken from `part` by what is above it.
    #[must_use]
    pub fn taken(&self, part: Part) -> Option<Strength> {
        self.0.taken(part, Channel::Pose)
    }

    /// Whether `part` must leave the body at once.
    #[must_use]
    pub fn aborts(&self, part: Part) -> bool {
        self.taken(part) == Some(Strength::Abort)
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

    /// [`Performer::below`].
    #[must_use]
    pub fn below(&self, part: Part, channels: Channels) -> bool {
        self.0.below(part, channels)
    }
}

/// An ask that displaces: `needs`, and what it keeps from being lent.
pub(crate) const fn displace(needs: Channels, keeps: Channels) -> Ask {
    Ask { strength: Strength::Displace, needs, keeps }
}

/// What a body's hands ask for: `active`'s use, or only the prop they hold. The body stays where it is under a reaching
/// hand, so a running use keeps the pose without moving it; a plain carry leaves both the pose and the head free.
fn hands_ask(active: Option<(&ActiveUse, Option<&ObjectUse>)>, aligning: bool, holds: bool, right_handed: bool) -> Option<Ask> {
    if active.is_none() && !aligning && !holds {
        return None;
    }
    let one = |right: bool| if right { Channels::HAND_R } else { Channels::HAND_L };
    let record = active.and_then(|(_, u)| u);
    let hands = match record.map(|u| u.hands) {
        Some(Hands::Both) => Channels::HANDS,
        Some(Hands::Left) => one(false),
        Some(Hands::Right) => one(true),
        Some(Hands::Either) | None => one(right_handed),
    };
    let moves = active.is_some_and(|(a, _)| a.use_id.as_str().rsplit_once('.').is_none_or(|(_, name)| name != CARRY_USE));
    // A clip that lifts a prop to the face has the head too; a piece pushed along is only looked at.
    let looks = Channels::GAZE.when(moves && record.is_some());
    let in_hand = record.is_some_and(|u| matches!(u.prop_motion, PropMotion::FollowHand));
    Some(displace(
        hands.when(moves || (active.is_some() && !holds)).and(looks),
        hands.and(Channels::POSE.when(moves || aligning)).and(if in_hand { looks } else { Channels::NONE }),
    ))
}

type HandsBody = (&'static mut WalkerBody, Option<&'static ActiveUse>, Has<UseAlign>, Option<&'static Holder>, Option<&'static ObjectUser>);

/// What the hands do now ([`Part::Hands`]): before the tick's hosts, and before the heads are turned.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn ask_hands(data: Option<Res<ObjectUseData>>, mut bodies: Query<HandsBody>) {
    for (mut body, active, aligning, holder, user) in &mut bodies {
        let active = active.map(|a| (a, data.as_deref().and_then(|d| d.get(&a.use_id))));
        let holds = holder.is_some_and(|h| h.carrier.held().is_some());
        let ask = hands_ask(active, aligning, holds, user.is_none_or(|u| u.right_handed));
        if body.0.asked(Part::Hands) != ask {
            body.set(Part::Hands, ask);
        }
    }
}

/// What each slot use has of the body ([`Part::Slot`]), right after the uses stepped.
pub(crate) fn ask_slots(mut uses: Query<(&WalkerSlotUse, &mut WalkerBody)>) {
    for (u, mut body) in &mut uses {
        let ask = u.ask();
        if body.0.asked(Part::Slot) != ask {
            body.set(Part::Slot, ask);
        }
    }
}

/// Adds [`ask_hands`] where its readers run.
pub(crate) struct PerformerPlugin;

impl Plugin for PerformerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            ask_hands
                .in_set(ControllerSystems::Drive)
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
