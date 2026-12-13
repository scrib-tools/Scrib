//! The one owner of a walker's body (superfargoth `interaction-activities.md`, "The performer"): [`WalkerBody`] holds what
//! every [`Part`] that moves the NPC asks for, channel by channel. Each host sets its part's ask when it steps and reads
//! here whether the body is its own this tick; none of them names another.
//!
//! - **The order** is [`Part`]'s: a perception reaction or a fight aborts what runs below it, a greeting borrows, a
//!   directive's walk or activity displaces. The wander and the level paths have no part: they run while the pose is free
//!   (a level path: while nothing aborts).
//! - **On the tick** the asks follow the schedule: reaction, the hands ([`HandsAsk`]), greeting, directive, then the hosts in
//!   the order of [`HostSystems`]: activity, slot use, lamp round, errand, everyday gestures, then the wander.
//! - **A lost body** (a fight's promotion, physics) is told with [`BodyLost`]; each host ends its own part (the activities'
//!   in `body_lost`); a removed slot use releases its channels with its claim.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use sf_anim_bevy::AnimSystems;
use sf_controller_bevy::{ControllerSystems, Held, Mover};
use sf_interaction_bevy::sf_interaction::performer::{Ask, Channel, Channels, Performer, Strength};
use sf_nav_bevy::NavSystems;

/// What may move a walker's body, the least important first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    /// An everyday gesture of somebody who stands about ([`crate::mannerism`]).
    Gesture,
    /// A light shown in the off hand (a torch at night, in [`HandsAsk`]): it moves nothing and keeps that hand.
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
    /// [`crate::slot_use`], then its ask.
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

/// An ask that displaces: `needs`, and what it keeps from being lent.
pub(crate) const fn displace(needs: Channels, keeps: Channels) -> Ask {
    Ask { strength: Strength::Displace, needs, keeps }
}

/// Where the hands' asks ([`Part::Hands`], [`Part::Light`]) are written: on the tick after the reactions and before the
/// greeting and the directives, and on the frame in the animation probe before the heads turn. The NPC hands host puts its
/// asks in it; what reads them orders itself after it.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HandsAsk;

/// A walker's body left the walker's hands (`crate::body_lost`'s module docs): a fight took it (its [`Mover`] went), it
/// despawns, or physics holds it ([`Held`]: a death, a knockdown). Triggered at once, while the body's parts are still on
/// it; each host that runs a part of it observes it and ends that part.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct BodyLost {
    pub entity: Entity,
    /// Why, for the log.
    pub why: &'static str,
}

/// A fight took the body, or it despawns.
fn on_mover_gone(removed: On<Remove<Mover>>, mut world: DeferredWorld) {
    world.trigger(BodyLost { entity: removed.entity, why: "its body is no walker's any more" });
}

/// A death, a knockdown or another physics layer holds the body.
fn on_held(added: On<Add<Held>>, mut world: DeferredWorld) {
    world.trigger(BodyLost { entity: added.entity, why: "physics has its body" });
}

/// Orders the hosts ([`HostSystems`]) and the hands' asks ([`HandsAsk`]), and tells a lost body ([`BodyLost`]).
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
        .configure_sets(
            FixedUpdate,
            HandsAsk
                .in_set(ControllerSystems::Drive)
                .after(crate::reaction::ReactionSystems::React)
                .before(crate::directive_drive::drive_directives),
        )
        .configure_sets(PostUpdate, HandsAsk.in_set(AnimSystems::Probe).after(ControllerSystems::Feed))
        .add_observer(on_mover_gone)
        .add_observer(on_held);
    }
}

/// Adds the performer once, whichever host comes first.
pub(crate) fn add(app: &mut App) {
    if !app.is_plugin_added::<PerformerPlugin>() {
        app.add_plugins(PerformerPlugin);
    }
}
