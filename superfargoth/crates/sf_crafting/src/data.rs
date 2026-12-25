//! The records of making (crafting.md "Record formats"), as a mod writes them.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use sf_effects::Tag;
use sf_records::{RecordDb, RecordError, RecordId};

/// What a thing is; the record's id is the item's.
pub const TRAITS_RECORD: &str = "sf.craft.traits";
/// Where things are thrown together.
pub const WAY_RECORD: &str = "sf.craft.way";
/// What can come out.
pub const OUTCOME_RECORD: &str = "sf.craft.outcome";
/// What a made thing can do.
pub const POWER_RECORD: &str = "sf.craft.power";
/// A page of the notebook that lies in the world.
pub const PAGE_RECORD: &str = "sf.craft.page";

/// Registers the five kinds.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<Traits>(TRAITS_RECORD)?;
    db.register_serde::<Way>(WAY_RECORD)?;
    db.register_serde::<Outcome>(OUTCOME_RECORD)?;
    db.register_serde::<Power>(POWER_RECORD)?;
    db.register_serde::<Page>(PAGE_RECORD)
}

/// What a thing is and how strongly: `{"taste.sweet": 2, "element.fire": 1}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Traits(pub BTreeMap<Tag, f32>);

impl Traits {
    /// How much of `tag` it has, the narrower ones counted in.
    #[must_use]
    pub fn of(&self, tag: &Tag) -> f32 {
        self.0.iter().filter(|(t, _)| tag.covers(t)).map(|(_, v)| v).sum()
    }

    #[must_use]
    pub fn has(&self, tag: &Tag) -> bool {
        self.of(tag) > 0.0
    }
}

/// A pot, a bench, two bare hands.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Way {
    /// Its name: a key of the game's words.
    pub label: String,
    /// How many things go in at most.
    pub places: u8,
    /// How many at least.
    #[serde(default = "one")]
    pub least: u8,
    /// The same thing may go in twice.
    #[serde(default = "yes")]
    pub twins: bool,
    /// Only a thing with one of these goes in; empty: anything.
    #[serde(default)]
    pub accepts: Vec<Tag>,
    /// How strong a result is for a maker of no skill and for a master, as a factor.
    #[serde(default = "even")]
    pub quality: (f32, f32),
    /// The outcome when no other fits, so that something always comes out. None: this way is worked out by the game's own
    /// rules and not by [`crate::Making`].
    #[serde(default)]
    pub otherwise: Option<String>,
    /// What trying a piece of a thing is called here, a key of the game's words: at a pot one tastes, at a bench one tries out.
    /// Everything that goes in can be tried ([`crate::Staged::taste`]). None: nothing is tried here.
    #[serde(default)]
    pub taste: Option<String>,
}

const fn one() -> u8 {
    1
}

const fn yes() -> bool {
    true
}

const fn even() -> (f32, f32) {
    (1.0, 1.0) // tunables: const (a factor that changes nothing)
}

const fn unit() -> f32 {
    1.0 // tunables: const (a factor that changes nothing)
}

/// What one or several of the things must be.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum What {
    /// It has this trait or a narrower one.
    Trait(Tag),
    /// It is this very item.
    Item(String),
}

/// `count` of the things are one of `any`. A thing answers one need only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Need {
    pub any: Vec<What>,
    #[serde(default = "one")]
    pub count: u8,
}

/// `times` of something for each point of `tag` that went in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Per {
    pub tag: Tag,
    pub times: f32,
}

/// What can come out. Of those that fit the highest `order` wins, then the one that names more items, then the one that
/// asks for more things, then the first by id. So a special combination is one more record that names its items.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    /// The ways it can come out of; empty: all.
    #[serde(default)]
    pub ways: Vec<String>,
    #[serde(default)]
    pub order: i32,
    #[serde(default)]
    pub needs: Vec<Need>,
    /// How much of a trait must have gone in, all things together.
    #[serde(default)]
    pub total: BTreeMap<Tag, f32>,
    /// None of the things has one of these.
    #[serde(default)]
    pub without: Vec<Tag>,
    /// The item that comes out.
    pub item: String,
    /// What it is; a power looks here ([`Power::on`]).
    #[serde(default)]
    pub is: Vec<Tag>,
    /// Pieces that come out.
    #[serde(default = "one_piece")]
    pub amount: u32,
    /// Pieces on top, rounded down.
    #[serde(default)]
    pub more: Option<Per>,
}

const fn one_piece() -> u32 {
    1
}

/// How the things' strengths come together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Combine {
    #[default]
    Sum,
    /// The mean over every thing that went in: something else thins it.
    Mean,
    /// The strongest thing alone.
    Most,
}

/// A trait that feeds a power.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub tag: Tag,
    #[serde(default = "unit")]
    pub times: f32,
}

/// A trait that makes a power stronger that is there already: `1 + points x times`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Boost {
    pub tag: Tag,
    pub times: f32,
}

/// What a made thing can do; the record's id is the power's name. The game decides what it means.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Power {
    /// Its words: a key of the game's, given the strength as `amount`.
    pub label: String,
    /// The outcomes that can have it, by what they are; empty: all.
    #[serde(default)]
    pub on: Vec<Tag>,
    pub from: Vec<Source>,
    #[serde(default)]
    pub combine: Combine,
    /// On top, once there is any at all.
    #[serde(default)]
    pub base: f32,
    #[serde(default)]
    pub boost: Vec<Boost>,
    /// Powers that name the same clash weaken each other: the strongest stays, less all the others.
    #[serde(default)]
    pub clash: Option<Tag>,
    /// The maker's skill and a good table do not change it.
    #[serde(default)]
    pub fixed: bool,
    /// Rounded to steps of this, so that like results are alike.
    #[serde(default = "unit")]
    pub step: f32,
    #[serde(default)]
    pub most: Option<f32>,
}

/// A page to find: a mix that works.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub way: String,
    pub items: Vec<String>,
}

/// A record that was left out, and why. Shown: kind, record and cure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraftIssue {
    pub kind: &'static str,
    pub id: RecordId,
    pub message: String,
}

impl fmt::Display for CraftIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} `{}`: {}", self.kind, self.id, self.message)
    }
}
