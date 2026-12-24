//! The one owner of a person's body (`interaction-activities.md`, "The performer"): [`WalkerBody`] holds what
//! every [`Part`] that moves them asks for, channel by channel. Each host sets its part's ask when it steps and reads
//! here whether the body is its own this tick; none of them names another.
//!
//! **The order** is [`Part`]'s: a perception reaction or a fight aborts what runs below it, a greeting borrows, a
//! directive's walk or activity displaces. A wander has no part: it runs while the pose is free.

use bevy_ecs::prelude::*;
use sf_interaction_bevy::sf_interaction::object_use::Hands;
use sf_interaction_bevy::sf_interaction::performer::{Ask, Channel, Channels, Performer, Strength};

/// What may move a walker's body, the least important first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    /// An everyday gesture of somebody who stands about.
    Gesture,
    /// A light shown in the off hand (a torch at night): it moves nothing and keeps that hand.
    Light,
    /// Fetch, carry, place or give.
    Errand,
    /// What the hands hold and the object use they run.
    Hands,
    /// A seat, bench or bed: the way in, the pose, the way out.
    Slot,
    /// A lamplighter's walk.
    Lamp,
    /// A directive's walk.
    Walk,
    /// An activity record; its slot use and its hands run below it.
    Activity,
    /// A greeting.
    Greeting,
    /// A perception reaction or a fight's approach.
    Reaction,
}

/// The hosts that run after the directives serve and before the corridor (`FixedUpdate`, in [`ControllerSystems::Drive`]),
/// in this order; the wander comes after the last.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostSystems {
    /// it directs the slot use and the hands.
    Activity,
    /// slot use.
    Slot,
    /// lamp round.
    Lamp,
    /// errand.
    Errand,
    /// it only borrows what the others left.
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
pub fn ask_for(body: &mut Mut<WalkerBody>, part: Part, ask: Option<Ask>) {
    if body.asked(part) != ask {
        body.set(part, ask);
    }
}

/// An ask that displaces: `needs`, and what it keeps from being lent.
#[must_use]
pub const fn displace(needs: Channels, keeps: Channels) -> Ask {
    Ask { strength: Strength::Displace, needs, keeps }
}

/// How far the use is that a body's hands run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseStage {
    /// The plain carry of what is held.
    Carry,
    /// Any other use.
    Works,
    /// It ended and let go; its clip plays on, the hand on its way back (`held_host`, "Follow-through").
    PlaysOn,
}

/// What a body's hands are at.
#[derive(Clone, Copy, Debug, Default)]
pub struct HandsAt {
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
#[must_use]
pub fn hands_ask(at: HandsAt) -> Option<Ask> {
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
