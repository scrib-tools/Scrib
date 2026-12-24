//! What a person at the screen sees in one tick, and what their hands do.

use std::collections::BTreeMap;

use glam::{DVec3, Vec2, Vec3};
use sf_action::{CharacterId, ClassSet, LockRequest, Tick, ViewDir};

use crate::{Progress, Screen, Spot};

/// What the test player knows this tick. Whoever fills it puts in only what a person could see.
#[derive(Clone, Debug, Default)]
pub struct Sight {
    /// The player's own clock, 60 a second: it goes on while a screen pauses the game.
    pub tick: Tick,
    pub me: Me,
    /// The characters in view, the dead ones too, by id.
    pub seen: Vec<Seen>,
    pub screen: Screen,
    /// What the steps ask the game to count ([`crate::Expect::Is`], [`crate::Expect::Gained`]), by name.
    pub counts: BTreeMap<String, Count>,
    /// The part of the world the player is in, as the game names it; `""` in a game with one.
    pub here: String,
    /// A key the hands pressed is not up yet, or [`Self::screen`] was read before it was: what stands there is old.
    pub typing: bool,
}

/// How many there are of something the player could count: coins in the bag, the dead, how far a job is in the journal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub now: i64,
    /// When the step began.
    pub before: i64,
}

/// What a walker looks for: asked only by the verbs that walk, since it costs more than a glance.
pub trait Eyes {
    /// From the player's feet to the nearest thing of this name in view (somebody, or something that lies or stands there), world
    /// axes, m.
    fn find(&self, name: &str) -> Option<Vec3>;
    /// How far the player's body could go that way (x, z; a unit vector) before something solid too high to step on, up to `most`, m.
    fn room(&self, way: Vec2, most: f32) -> f32;
    /// The corners of the way to a place (from the player's feet, world axes, m), where the game has a map of its ground; `None`: none, or
    /// no way it knows.
    fn way(&self, _to: Vec3) -> Option<Vec<Vec3>> {
        None
    }
}

/// The player's own character.
#[derive(Clone, Copy, Debug, Default)]
pub struct Me {
    pub alive: bool,
    /// Their body lies dead. Neither this nor `alive`: there is no body yet, as after a load.
    pub dead: bool,
    /// Their feet in the world, m.
    pub at: DVec3,
    /// Where the view points.
    pub view: ViewDir,
    /// The game has a lock-on.
    pub can_lock: bool,
    pub locked: Option<CharacterId>,
}

impl Me {
    /// What a verb of the body answers while there is none to move: dead, or not there yet.
    pub(crate) fn unable(&self) -> Option<Progress> {
        if self.dead {
            return Some(Progress::Failed("the player died".to_owned()));
        }
        (!self.alive).then_some(Progress::Going)
    }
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
    /// A spell (or another thing that leaves the hand) is being cast and is not out yet.
    Casting,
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
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hands {
    /// World axes (x, z), length up to 1.
    pub stick: Vec2,
    /// Where the view is turned; `None`: left alone.
    pub view: Option<ViewDir>,
    /// The buttons that are down.
    pub held: ClassSet,
    pub lock: LockRequest,
    /// The key that is down, for screens and whatever else hears the devices themselves.
    pub key: Option<Key>,
    /// No device can do this: the player is taken there by the host (`travel: Jump`).
    pub jump: Option<Spot>,
    /// No device can do this either: somebody of this name dies by the game's rule, without a fight (`kill` with `by: Rule`).
    pub kill: Option<String>,
}

/// A key, by what the player's keymap calls it: which one it is on the keyboard is the player's setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// `<context>.<action>` of the keymap.
    Action(String),
    /// The highlight goes that way.
    To(Way),
    /// Chooses what is highlighted.
    Confirm,
}

/// A direction on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}
