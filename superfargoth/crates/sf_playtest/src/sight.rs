//! What a person at the screen sees in one tick, and what their hands do.

use glam::{Vec2, Vec3};
use sf_action::{CharacterId, ClassSet, LockRequest, Tick, ViewDir};

/// What the test player knows this tick. Whoever fills it puts in only what a person could see.
#[derive(Clone, Debug, Default)]
pub struct Sight {
    pub tick: Tick,
    pub me: Me,
    /// The characters in view, the dead ones too, by id.
    pub seen: Vec<Seen>,
}

/// The player's own character.
#[derive(Clone, Copy, Debug, Default)]
pub struct Me {
    pub alive: bool,
    /// Where the view points.
    pub view: ViewDir,
    /// The game has a lock-on.
    pub can_lock: bool,
    pub locked: Option<CharacterId>,
}

/// Someone in view.
#[derive(Clone, Debug)]
pub struct Seen {
    pub id: CharacterId,
    pub name: String,
    /// From the player's feet to theirs, world axes, m.
    pub to: Vec3,
    /// Air between the two bodies, m.
    pub gap: f32,
    pub doing: Doing,
    /// The tick what they do began: a second blow is not the first one.
    pub since: Tick,
}

/// What a body is seen to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Doing {
    /// Standing, walking, or anything else that is no move of a fight.
    Nothing,
    /// An attack began and has not come yet.
    WindingUp,
    /// The blow can land.
    Striking,
    /// The blow is over, the body not yet free.
    Recovering,
    Guarding,
    Dodging,
    /// Shaken by a blow.
    Hurt,
    Dead,
}

/// What the hands do in one tick: all an input device can do to a character.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hands {
    /// World axes (x, z), length up to 1.
    pub stick: Vec2,
    /// Where the view is turned; `None`: left alone.
    pub view: Option<ViewDir>,
    /// The buttons that are down.
    pub held: ClassSet,
    pub lock: LockRequest,
}
