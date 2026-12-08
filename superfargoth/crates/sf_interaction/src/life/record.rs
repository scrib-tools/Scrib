//! The records of activity model 2 (`docs/roadmaps/life.md` section 3), in the three record kinds that already exist:
//!
//! - a **base** is an `sf.interact.clip_family` record with a `base` (the pose family is where the body is);
//! - a **move** is an `sf.interact.use` record: its move fields are optional, and a use without them is a move whose
//!   loop is its `clips`, taking the hands it grips with (and the pose for a full-body layer);
//! - an **activity** is an `sf.interact.activity` record.
//!
//! Every `when` and `goal` is a [`Condition`] over facts in the dialogue's form. The core answers
//! `prop.<role>.<quantity>` (a move's parts say `prop.target.<quantity>` for the thing it acts on) from [`super::Props`];
//! every other key (`self.`, `other.`, `place.`, and the dialogue table's own `world.`, `event.`, ...) is the host's,
//! read by its key text ([`LifeTable::facts`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};
use sf_rpg::rules::{Condition, FactKey, FactResolver, FactTable, FactValue};

use crate::activity::{ACTIVITY_KIND, ActivityData, RoleData};
use crate::def::TagId;
use crate::data::{CLIP_FAMILY_KIND, ClipFamilyData, DataIssue, Problem, clip_kind, last_source};
use crate::mannerism::ChannelData;
use crate::object_use::{Hands, ObjectUseTable, USE_KIND, UseData, UseLayer};
use crate::performer::{Channel, Channels};

// ---------------------------------------------------------------------------------------------------------
// File form

fn one() -> f32 {
    1.0 // tunables: const (a record field's default: an alternative that gives no weight counts once)
}

fn pose_only() -> Vec<ChannelData> {
    vec![ChannelData::Pose]
}

/// One clip alternative of a part: picked among those whose `when` holds, by weight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartData {
    pub clip: String,
    /// Criteria texts, all of them (empty: always).
    #[serde(default)]
    pub when: Vec<String>,
    #[serde(default = "one")]
    pub weight: f32,
}

/// The parts of a base or a move: only the loop is required (a base on the body's own feet needs none,
/// [`BaseData::parts`]); a missing part is a blend.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartsData {
    #[serde(rename = "loop", default)]
    pub loop_: Vec<PartData>,
    #[serde(default)]
    pub enter: Vec<PartData>,
    #[serde(default)]
    pub exit: Vec<PartData>,
    #[serde(default)]
    pub fast_exit: Vec<PartData>,
    #[serde(default)]
    pub variations: Vec<PartData>,
    #[serde(default)]
    pub reaction: Vec<PartData>,
}

/// Where the body is while a base holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BaseAt {
    /// In a slot the brain binds (a seat, a bed, a counter).
    Slot,
    /// Standing at a spot: no slot, the body on its own feet at the activity's [`SpotData`] (none: where it is).
    Spot,
    /// On the move (a walk, a carry, a round): the host's locomotion drives the pose.
    Moving,
}

/// `base` of an `sf.interact.clip_family` record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaseData {
    pub at: BaseAt,
    /// The channels the base keeps for itself; riders run on the others.
    #[serde(default = "pose_only")]
    pub holds: Vec<ChannelData>,
    /// The body falls asleep once it is in (no sight; only loud noise, touch and damage wake it), and wakes when it
    /// starts to leave.
    #[serde(default)]
    pub sleeps: bool,
    /// The hips rest on the slot's top (its band, m above the floor): the seated loop's hips are raised or lowered
    /// onto it, the feet staying on the floor.
    #[serde(default)]
    pub hips_on_top: bool,
    /// Which clip each part plays. In a slot base a clip text may name the slot's own clip family with
    /// [`SLOT_CLIPS`] (`"{slot}"`); a clip family resolves to its set at the slot's band and side (the clip naming
    /// contract), any other text is one clip. A base at a spot or on the move may leave them out: the body's own
    /// standing and walking is the loop.
    #[serde(default)]
    pub parts: PartsData,
    /// Seconds the body takes into a base with no enter clip, and out of one with no exit clip (a blend); left out: the
    /// host's.
    #[serde(default)]
    pub blend_s: Option<f32>,
    /// How the body settles in once it is in the slot (a chair drawn up to the table with its sitter in it), and how it
    /// unsettles before the exit (the chair pushed back out as far): alternatives, each a use of the slot's own object.
    /// Not the record's `settle` (which joins of the clips take their time).
    #[serde(default)]
    pub settle_in: Vec<SettleData>,
    #[serde(default)]
    pub settle_out: Vec<SettleData>,
}

/// One alternative of a base's `settle_in` or `settle_out`: a use of the slot's own object by its name after the object's
/// class (`scoot_in` of `chair.scoot_in`), picked among those whose `when` holds and the host can run, by weight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettleData {
    #[serde(rename = "use")]
    pub use_: String,
    #[serde(default)]
    pub when: Vec<String>,
    #[serde(default = "one")]
    pub weight: f32,
}

/// `spot` of an `sf.interact.activity` record: where a base `at: spot` has the body stand, and which way it faces: `before`
/// a thing, or `away_m` from where it is. Left out: where the body is when it starts, facing as it does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpotData {
    /// A role: the body stands before its thing, on the side it comes from, and faces it.
    #[serde(default)]
    pub before: String,
    /// How far from the thing, m. Left out (a prop only): where its pick-up reaches it from.
    #[serde(default)]
    pub off_m: Option<f32>,
    /// Instead of `before`: some place this far from where the body is, m, a range; it faces back the way it came.
    #[serde(default)]
    pub away_m: Option<[f32; 2]>,
}

/// The word in a slot base's part that stands for the slot's own clip family ([`BaseData::parts`]).
// content: code (a word of the parts format, not a name of content)
pub const SLOT_CLIPS: &str = "{slot}";

/// A mark of a move: a moment on its timeline, seconds from its start (the stand-in's own timing; a clip carries its
/// own). `safe`: a borrower may stop the move here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkData {
    pub at_s: f32,
    #[serde(default)]
    pub safe: bool,
}

/// What a move does to the world at a mark: a closed set of verbs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum EffectData {
    /// Adds `by` to a quantity of the thing the move acts on (never below 0).
    Add { at: String, quantity: String, by: f32 },
    /// Sets a quantity of the thing the move acts on.
    Set { at: String, quantity: String, to: f32 },
    /// A named effect the host applies (a toggle, a transfer, a thing that becomes another), carried through as data.
    Host {
        at: String,
        name: String,
        #[serde(default)]
        value: Option<String>,
    },
}

/// One entry of an activity's `moves`: a use of the thing of a role, a clip over a base at a spot, or a rest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveEntryData {
    /// The use's name after the class (`stir` of `pot.stir`).
    #[serde(rename = "use", default)]
    pub use_: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    /// A clip the body plays once, standing (a gesture: no thing and no mark). Of several, one this body has will do, and
    /// none is played twice in a row.
    #[serde(default)]
    pub play: Option<String>,
    /// What the clip of `play` moves beside the pose and both hands, which it always has (left out: the gaze).
    #[serde(default)]
    pub channels: Option<Vec<ChannelData>>,
    /// How long a stand-in of `play` lasts, s (left out: the host's).
    #[serde(default)]
    pub length_s: Option<f32>,
    /// Seconds doing nothing with the hands, a range.
    #[serde(default)]
    pub rest: Option<[f32; 2]>,
    #[serde(default = "one")]
    pub weight: f32,
    #[serde(default)]
    pub when: Vec<String>,
}

// ---------------------------------------------------------------------------------------------------------
// Compiled form

/// A clip alternative, compiled.
#[derive(Clone, Debug, PartialEq)]
pub struct Alt {
    pub clip: String,
    pub when: Condition,
    pub weight: f32,
}

/// Which part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Enter,
    Loop,
    Exit,
    FastExit,
    Variation,
    Reaction,
}

/// The parts of a base or a move, compiled.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub loop_: Vec<Alt>,
    pub enter: Vec<Alt>,
    pub exit: Vec<Alt>,
    pub fast_exit: Vec<Alt>,
    pub variations: Vec<Alt>,
    pub reaction: Vec<Alt>,
}

impl Parts {
    #[must_use]
    pub fn list(&self, part: Part) -> &[Alt] {
        match part {
            Part::Enter => &self.enter,
            Part::Loop => &self.loop_,
            Part::Exit => &self.exit,
            Part::FastExit => &self.fast_exit,
            Part::Variation => &self.variations,
            Part::Reaction => &self.reaction,
        }
    }

    /// One alternative of `part` among those whose `when` holds, by weight; `roll` in `0..1`.
    pub fn pick(&self, part: Part, read: &mut dyn FnMut(FactKey) -> FactValue, roll: f64) -> Option<&str> {
        self.pick_where(part, read, roll, &mut |_| true)
    }

    /// [`Self::pick`] among the alternatives `usable` accepts too (a host: those this body has a clip for).
    pub fn pick_where(
        &self,
        part: Part,
        read: &mut dyn FnMut(FactKey) -> FactValue,
        roll: f64,
        usable: &mut dyn FnMut(&str) -> bool,
    ) -> Option<&str> {
        let open: Vec<&Alt> = self.list(part).iter().filter(|a| a.when.holds(read) && usable(&a.clip)).collect();
        weighted(&open, |a| a.weight, roll).map(|a| a.clip.as_str())
    }
}

/// `clip` of a slot base's part with [`SLOT_CLIPS`] read as `family`, the slot's own clip family.
#[must_use]
pub fn slot_clip(clip: &str, family: &str) -> String {
    clip.replace(SLOT_CLIPS, family)
}

/// The item of `items` that `roll` (in `0..1`) lands on, each as wide as its weight.
pub(crate) fn weighted<T: Copy>(items: &[T], weight: impl Fn(T) -> f32, roll: f64) -> Option<T> {
    let total: f64 = items.iter().map(|&i| f64::from(weight(i))).sum();
    let mut left = roll * total;
    for &item in items {
        left -= f64::from(weight(item));
        if left < 0.0 {
            return Some(item);
        }
    }
    items.last().copied()
}

/// A base, compiled; id = its pose family.
#[derive(Clone, Debug, PartialEq)]
pub struct Base {
    pub id: RecordId,
    pub at: BaseAt,
    pub holds: Channels,
    /// [`BaseData::sleeps`].
    pub sleeps: bool,
    /// [`BaseData::hips_on_top`].
    pub hips_on_top: bool,
    pub parts: Parts,
    /// [`BaseData::blend_s`].
    pub blend_s: Option<f32>,
    /// [`BaseData::settle_in`], [`BaseData::settle_out`].
    pub settle_in: Vec<SettleAlt>,
    pub settle_out: Vec<SettleAlt>,
}

/// A settle alternative, compiled: `use_name` is the use's name after the object's class.
#[derive(Clone, Debug, PartialEq)]
pub struct SettleAlt {
    pub use_name: String,
    pub when: Condition,
    pub weight: f32,
}

/// Which way a base settles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settle {
    /// Once the body is in.
    In,
    /// Before it leaves.
    Out,
}

impl Base {
    /// Whether the base has a way of settling in (and so of unsettling).
    #[must_use]
    pub fn settles(&self) -> bool {
        !self.settle_in.is_empty()
    }

    /// One use name of `way` among the alternatives whose `when` holds and `usable` accepts (a host: those the slot's
    /// object has and the body can run), by weight; `roll` in `0..1`.
    pub fn settle(&self, way: Settle, read: &mut dyn FnMut(FactKey) -> FactValue, roll: f64, usable: &mut dyn FnMut(&str) -> bool) -> Option<&str> {
        let list = match way {
            Settle::In => &self.settle_in,
            Settle::Out => &self.settle_out,
        };
        let open: Vec<&SettleAlt> = list.iter().filter(|a| a.when.holds(read) && usable(&a.use_name)).collect();
        weighted(&open, |a| a.weight, roll).map(|a| a.use_name.as_str())
    }
}

/// A mark, compiled.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub name: String,
    pub at_s: f32,
    pub safe: bool,
}

/// An effect, compiled; `mark` indexes [`Move::marks`].
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Add { mark: usize, quantity: String, by: f32 },
    Set { mark: usize, quantity: String, to: f32 },
    Host { mark: usize, name: String, value: Option<String> },
}

impl Effect {
    #[must_use]
    pub const fn mark(&self) -> usize {
        match self {
            Self::Add { mark, .. } | Self::Set { mark, .. } | Self::Host { mark, .. } => *mark,
        }
    }
}

/// A use as a move; id = the use's (`<class>.<use>`).
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub id: RecordId,
    pub channels: Channels,
    /// The thing must be in the hand first (the runner takes it).
    pub held: bool,
    /// The stand-in's length, s (`None`: the clip's).
    pub length_s: Option<f32>,
    /// By time.
    pub marks: Vec<Mark>,
    pub effects: Vec<Effect>,
    /// The use that undoes it (the use record's `on_leave`).
    pub undo: Option<RecordId>,
    pub parts: Parts,
}

/// What fills a role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoleKind {
    Slot,
    /// A thing of the world.
    Prop,
    /// A thing the actor carries (drawn from and stowed back to its belongings).
    Own,
    /// An object of the world that says where (a fire): nobody takes it or has it alone.
    Landmark,
}

impl RoleKind {
    /// Whether things of a class fill it, which moves act on.
    #[must_use]
    pub const fn takes_class(self) -> bool {
        matches!(self, Self::Prop | Self::Own)
    }
}

/// Where the host looks for a role's thing (the record's search hints).
#[derive(Clone, Debug, PartialEq)]
pub enum Find {
    /// A slot with all these tags, around the actor.
    Slot { all: Vec<TagId> },
    /// A thing at rest within `within_m` of the thing of role `role` (from home to home), or of the actor (`None`).
    Near { role: Option<usize>, within_m: f32 },
    /// In the actor's belongings.
    Own,
    /// The nearest object that is `is` (its `sf.interact.landmark` record) within `within_m` of the actor.
    Landmark { is: String, within_m: f32 },
}

/// A role, compiled.
#[derive(Clone, Debug, PartialEq)]
pub struct Role {
    pub name: String,
    pub kind: RoleKind,
    pub find: Find,
    /// The classes a prop or own role takes (none for a slot).
    pub classes: Vec<RecordId>,
    /// Quantities a thing bound to the role starts with, when it has none yet.
    pub start: Vec<(String, f32)>,
}

/// What an activity entry does.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// The use `name` of the thing of role `role`.
    Use { name: String, role: usize },
    /// A clip over the base (its loop part; its channels, no marks, no thing; its id is the clip's name).
    Play(Arc<Move>),
    /// Seconds, a range.
    Rest([f32; 2]),
}

/// An entry, compiled.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub what: Do,
    pub weight: f32,
    pub when: Condition,
}

/// [`SpotData`], compiled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StandSpot {
    /// `role` indexes [`Activity::roles`].
    Before { role: usize, off_m: Option<f32> },
    /// So far from where the body is, m.
    Away([f32; 2]),
}

/// An activity, compiled.
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub id: RecordId,
    /// The bases (pose families or their kinds) it rides on; empty: any, or none.
    pub bases: Vec<RecordId>,
    /// Where a base at a spot stands (`None`: where the body is).
    pub spot: Option<StandSpot>,
    pub roles: Vec<Role>,
    /// Done when it holds; `None`: until the brain withdraws it.
    pub goal: Option<Condition>,
    pub entries: Vec<Entry>,
}

impl Activity {
    /// Whether it rides on `base` (by the family or its kind).
    #[must_use]
    pub fn rides_on(&self, base: Option<&RecordId>) -> bool {
        self.bases.is_empty()
            || base.is_some_and(|b| self.bases.iter().any(|a| a == b || a.as_str() == clip_kind(b.as_str())))
    }
}

/// Everything activity model 2 reads, compiled, and the fact keys its conditions read.
#[derive(Clone, Debug, Default)]
pub struct LifeTable {
    /// The keys of every condition: the host answers those not in [`Self::prop_keys`], by [`FactTable::text`].
    pub facts: FactTable,
    /// `prop.<role>.<quantity>` keys: role name, quantity.
    pub prop_keys: BTreeMap<FactKey, (String, String)>,
    pub bases: BTreeMap<RecordId, Arc<Base>>,
    pub moves: BTreeMap<RecordId, Arc<Move>>,
    pub activities: BTreeMap<RecordId, Arc<Activity>>,
}

/// The role name a move's own parts use for the thing it acts on.
pub const TARGET: &str = "target";

/// The namespaces the core accepts beside the dialogue table's own.
struct LifeNamespaces;

impl FactResolver for LifeNamespaces {
    fn resolve(&self, text: &str) -> Option<u32> {
        let ns = text.split('.').next()?;
        ["prop", "self", "other", "place"].contains(&ns).then_some(0)
    }
}

/// Which `prop.` keys a condition may read.
enum PropScope<'a> {
    /// None (a base).
    None,
    /// `prop.target.<any quantity>` (a move's parts).
    Target,
    /// `prop.<role>.<declared quantity>` (an activity).
    Roles(&'a BTreeMap<String, BTreeSet<String>>),
}

struct Problems {
    kind: &'static str,
    list: Vec<(Problem, String, String)>,
}

impl Problems {
    fn bad(&mut self, field: &str, message: String) {
        self.list.push((Problem::BadValue, field.to_owned(), message));
    }

    fn flush<T: Send + Sync + 'static>(self, db: &RecordDb, id: &RecordId, out: &mut Vec<DataIssue>) -> bool {
        let clean = self.list.is_empty();
        let source = last_source::<T>(db, id);
        out.extend(self.list.into_iter().map(|(kind, field, message)| DataIssue {
            kind,
            record_kind: self.kind,
            record: id.clone(),
            source: source.clone(),
            field,
            message,
        }));
        clean
    }
}

impl LifeTable {
    /// The bases, moves and moves-form activities of `db` (a use counts only if `uses` holds it). A record with a
    /// problem is skipped whole, with its issues.
    #[must_use]
    pub fn from_db(db: &RecordDb, uses: &ObjectUseTable) -> (Self, Vec<DataIssue>) {
        let (mut table, mut issues) = (Self::default(), Vec::new());
        for (id, data) in db.iter::<ClipFamilyData>() {
            let Some(base) = &data.base else { continue };
            let mut p = Problems { kind: CLIP_FAMILY_KIND, list: Vec::new() };
            let parts = table.parts(&mut p, "base.parts", &base.parts, &PropScope::None, base.at == BaseAt::Slot);
            let holds = channels(&base.holds);
            let settle_in = table.settles(&mut p, "base.settle_in", &base.settle_in);
            let settle_out = table.settles(&mut p, "base.settle_out", &base.settle_out);
            if let Some(s) = base.blend_s.filter(|s| !(s.is_finite() && *s >= 0.0)) {
                p.bad("base.blend_s", format!("{s} is no time"));
            }
            if !settle_out.is_empty() && settle_in.is_empty() {
                p.bad("base.settle_out", "a base that unsettles settles in first: give it a settle_in".into());
            }
            if p.flush::<ClipFamilyData>(db, id, &mut issues) {
                let base = Base { id: id.clone(), at: base.at, holds, sleeps: base.sleeps, hips_on_top: base.hips_on_top, parts, blend_s: base.blend_s, settle_in, settle_out };
                table.bases.insert(id.clone(), Arc::new(base));
            }
        }
        for (id, data) in db.iter::<UseData>() {
            let Some(object_use) = uses.get(id) else { continue };
            let mut p = Problems { kind: USE_KIND, list: Vec::new() };
            let m = table.move_(&mut p, id, data, object_use.on_leave.clone());
            if p.flush::<UseData>(db, id, &mut issues) {
                table.moves.insert(id.clone(), Arc::new(m));
            }
        }
        for (id, data) in db.iter::<ActivityData>() {
            let mut p = Problems { kind: ACTIVITY_KIND, list: Vec::new() };
            let a = table.activity(&mut p, id, data);
            if p.flush::<ActivityData>(db, id, &mut issues) {
                table.activities.insert(id.clone(), Arc::new(a));
            }
        }
        (table, issues)
    }

    fn condition(&mut self, p: &mut Problems, field: &str, texts: &[String], scope: &PropScope) -> Condition {
        let condition = match Condition::parse_all(texts, &mut self.facts, &LifeNamespaces) {
            Ok(c) => c,
            Err((i, e)) => {
                p.bad(&format!("{field}[{i}]"), e.to_string());
                return Condition::always();
            }
        };
        let mut keys = Vec::new();
        condition.keys(&mut keys);
        for key in keys {
            let text = self.facts.text(key);
            let Some(rest) = text.strip_prefix("prop.") else { continue };
            let Some((role, quantity)) = rest.split_once('.').filter(|(r, q)| !r.is_empty() && !q.is_empty() && !q.contains('.'))
            else {
                p.bad(field, format!("{text:?}: a prop fact is prop.<role>.<quantity>"));
                continue;
            };
            let known = match scope {
                PropScope::None => Err("no prop here".to_owned()),
                PropScope::Target if role == TARGET => Ok(()),
                PropScope::Target => Err(format!("a move reads its own thing as prop.{TARGET}.<quantity>")),
                PropScope::Roles(declared) => match declared.get(role) {
                    None => Err(format!("no role {role:?}")),
                    Some(qs) if qs.contains(quantity) => Ok(()),
                    Some(_) => Err(format!("role {role:?} has no quantity {quantity:?} (start it, or have a move change it)")),
                },
            };
            match known {
                Ok(()) => {
                    let entry = (role.to_owned(), quantity.to_owned());
                    self.prop_keys.insert(key, entry);
                }
                Err(why) => p.bad(field, format!("{text:?}: {why}")),
            }
        }
        condition
    }

    fn alts(&mut self, p: &mut Problems, field: &str, alts: &[PartData], scope: &PropScope) -> Vec<Alt> {
        let mut out = Vec::with_capacity(alts.len());
        for (i, a) in alts.iter().enumerate() {
            let field = format!("{field}[{i}]");
            if a.clip.is_empty() || !(a.weight.is_finite() && a.weight > 0.0) {
                p.bad(&field, "an alternative needs a clip and a weight above 0".into());
            }
            let when = self.condition(p, &format!("{field}.when"), &a.when, scope);
            out.push(Alt { clip: a.clip.clone(), when, weight: a.weight });
        }
        out
    }

    fn settles(&mut self, p: &mut Problems, field: &str, alts: &[SettleData]) -> Vec<SettleAlt> {
        let mut out = Vec::with_capacity(alts.len());
        for (i, a) in alts.iter().enumerate() {
            let field = format!("{field}[{i}]");
            if a.use_.is_empty() || a.use_.contains('.') || !(a.weight.is_finite() && a.weight > 0.0) {
                p.bad(&field, "an alternative needs a use name (after the object's class, no dot) and a weight above 0".into());
            }
            let when = self.condition(p, &format!("{field}.when"), &a.when, &PropScope::None);
            out.push(SettleAlt { use_name: a.use_.clone(), when, weight: a.weight });
        }
        out
    }

    fn parts(&mut self, p: &mut Problems, field: &str, d: &PartsData, scope: &PropScope, needs_loop: bool) -> Parts {
        if needs_loop && d.loop_.is_empty() {
            p.bad(&format!("{field}.loop"), "a loop is required".into());
        }
        Parts {
            loop_: self.alts(p, &format!("{field}.loop"), &d.loop_, scope),
            enter: self.alts(p, &format!("{field}.enter"), &d.enter, scope),
            exit: self.alts(p, &format!("{field}.exit"), &d.exit, scope),
            fast_exit: self.alts(p, &format!("{field}.fast_exit"), &d.fast_exit, scope),
            variations: self.alts(p, &format!("{field}.variations"), &d.variations, scope),
            reaction: self.alts(p, &format!("{field}.reaction"), &d.reaction, scope),
        }
    }

    fn move_(&mut self, p: &mut Problems, id: &RecordId, d: &UseData, undo: Option<RecordId>) -> Move {
        let parts = match &d.parts {
            Some(parts) => self.parts(p, "parts", parts, &PropScope::Target, true),
            None => Parts {
                loop_: vec![Alt { clip: d.clips.clone(), when: Condition::always(), weight: 1.0 }],
                ..Parts::default()
            },
        };
        let channels = if d.channels.is_empty() { use_channels(d.hands, d.layer) } else { channels(&d.channels) };
        if let Some(len) = d.length_s.filter(|l| !(l.is_finite() && *l > 0.0)) {
            p.bad("length_s", format!("{len} is no length"));
        }
        let mut marks: Vec<Mark> =
            d.marks.iter().map(|(name, m)| Mark { name: name.clone(), at_s: m.at_s, safe: m.safe }).collect();
        marks.sort_by(|a, b| a.at_s.total_cmp(&b.at_s).then_with(|| a.name.cmp(&b.name)));
        for m in &marks {
            if !(m.at_s.is_finite() && m.at_s >= 0.0 && d.length_s.is_none_or(|l| m.at_s <= l)) {
                p.bad(&format!("marks.{}", m.name), format!("{} s is outside the move", m.at_s));
            }
        }
        let mut effects = Vec::with_capacity(d.effects.len());
        for (i, e) in d.effects.iter().enumerate() {
            let field = format!("effects[{i}]");
            let at = match e {
                EffectData::Add { at, .. } | EffectData::Set { at, .. } | EffectData::Host { at, .. } => at,
            };
            let Some(mark) = marks.iter().position(|m| &m.name == at) else {
                p.bad(&field, format!("no mark {at:?}"));
                continue;
            };
            effects.push(match e {
                EffectData::Add { quantity, by, .. } if by.is_finite() && !quantity.is_empty() => {
                    Effect::Add { mark, quantity: quantity.clone(), by: *by }
                }
                EffectData::Set { quantity, to, .. } if to.is_finite() && *to >= 0.0 && !quantity.is_empty() => {
                    Effect::Set { mark, quantity: quantity.clone(), to: *to }
                }
                EffectData::Host { name, value, .. } if !name.is_empty() => {
                    Effect::Host { mark, name: name.clone(), value: value.clone() }
                }
                _ => {
                    p.bad(&field, "a quantity and a finite value (set: not below 0), or a host effect's name".into());
                    continue;
                }
            });
        }
        Move { id: id.clone(), channels, held: d.held, length_s: d.length_s, marks, effects, undo, parts }
    }

    /// An activity's `spot` over its roles and bases.
    fn spot(&self, p: &mut Problems, d: &SpotData, bases: &[RecordId], roles: &[Role]) -> Option<StandSpot> {
        if !bases.iter().any(|b| self.bases.get(b).is_some_and(|b| b.at == BaseAt::Spot)) {
            p.bad("spot", "none of its bases stands at a spot".into());
        }
        if let Some(r) = d.away_m {
            if !(r[0] >= 0.0 && r[0] <= r[1] && r[1].is_finite()) {
                p.bad("spot.away_m", format!("{r:?} is no range of distances"));
            }
            if !d.before.is_empty() || d.off_m.is_some() {
                p.bad("spot", "before a thing, or away_m from where it is, not both".into());
            }
            return Some(StandSpot::Away(r));
        }
        let before = roles.iter().position(|r| r.name == d.before);
        match before.map(|r| roles[r].kind) {
            Some(RoleKind::Prop) => {}
            Some(RoleKind::Slot | RoleKind::Landmark) if d.off_m.is_some() => {}
            Some(RoleKind::Slot | RoleKind::Landmark) => p.bad("spot.off_m", "before a slot or a landmark it needs a distance (neither has a pick-up)".into()),
            Some(RoleKind::Own) | None => p.bad("spot.before", format!("{:?} is no slot, prop or landmark role", d.before)),
        }
        if let Some(m) = d.off_m.filter(|m| !(m.is_finite() && *m > 0.0)) {
            p.bad("spot.off_m", format!("{m} is no distance"));
        }
        Some(StandSpot::Before { role: before?, off_m: d.off_m })
    }

    /// A `play` entry: a move of its own that is the clip (its loop part).
    fn play(&self, p: &mut Problems, field: &str, (clip, e): (&str, &MoveEntryData), bases: &[RecordId]) -> Do {
        if clip.is_empty() || !bases.iter().any(|b| self.bases.get(b).is_some_and(|b| b.at == BaseAt::Spot)) {
            p.bad(field, "a play needs a clip and, among its bases, one that stands at a spot".into());
        }
        if let Some(len) = e.length_s.filter(|l| !(l.is_finite() && *l > 0.0)) {
            p.bad(field, format!("{len} is no length"));
        }
        let more = e.channels.as_deref().map_or(Channels::GAZE, channels);
        Do::Play(Arc::new(Move {
            id: RecordId::new(clip),
            channels: Channels::POSE.and(Channels::HANDS).and(more),
            held: false,
            length_s: e.length_s,
            marks: Vec::new(),
            effects: Vec::new(),
            undo: None,
            parts: Parts { loop_: vec![Alt { clip: clip.to_owned(), when: Condition::always(), weight: 1.0 }], ..Parts::default() },
        }))
    }

    /// The role `name` of `d`.
    fn role(p: &mut Problems, d: &ActivityData, (name, r): (&String, &RoleData)) -> Role {
        let near = |n: &str| d.roles.keys().position(|k| k == n);
        let (kind, classes, find) = match r {
            RoleData::Slot { all } => (RoleKind::Slot, Vec::new(), Find::Slot { all: all.iter().map(|t| TagId::of(t)).collect() }),
            RoleData::Prop { any, near: n, within_m } => {
                if !(within_m.is_finite() && *within_m > 0.0) || (near(n).is_none() && !n.is_empty()) {
                    p.bad(&format!("roles.{name}"), format!("near {n:?} within {within_m} m: a role (or none: the actor) and a distance above 0"));
                }
                let find = Find::Near { role: near(n), within_m: *within_m };
                (RoleKind::Prop, any.iter().map(|c| RecordId::new(c)).collect(), find)
            }
            RoleData::Own { any } => (RoleKind::Own, any.iter().map(|c| RecordId::new(c)).collect(), Find::Own),
            RoleData::Landmark { is, within_m } => {
                if is.is_empty() || !(within_m.is_finite() && *within_m > 0.0) {
                    p.bad(&format!("roles.{name}"), format!("{is:?} within {within_m} m: what it is, and a distance above 0"));
                }
                (RoleKind::Landmark, Vec::new(), Find::Landmark { is: is.clone(), within_m: *within_m })
            }
        };
        if kind.takes_class() && classes.is_empty() {
            p.bad(&format!("roles.{name}"), "a prop or own role needs a class".into());
        }
        Role { name: name.clone(), kind, find, classes, start: Vec::new() }
    }

    fn activity(&mut self, p: &mut Problems, id: &RecordId, d: &ActivityData) -> Activity {
        let mut roles: Vec<Role> = d.roles.iter().map(|r| Self::role(p, d, r)).collect();
        for (role, quantities) in &d.start {
            let Some(r) = roles.iter_mut().find(|r| &r.name == role) else {
                p.bad(&format!("start.{role}"), format!("no role {role:?}"));
                continue;
            };
            for (q, v) in quantities {
                if !(v.is_finite() && *v >= 0.0) {
                    p.bad(&format!("start.{role}.{q}"), format!("{v} is no quantity (0 or more)"));
                }
                r.start.push((q.clone(), *v));
            }
        }
        let bases: Vec<RecordId> = d.bases.iter().map(|b| RecordId::new(b)).collect();
        for b in &bases {
            if !self.bases.keys().any(|k| k == b || clip_kind(k.as_str()) == b.as_str()) {
                p.bad("bases", format!("no base {:?} (a clip_family record with a base)", b.as_str()));
            }
        }
        let spot = d.spot.as_ref().and_then(|s| self.spot(p, s, &bases, &roles));
        // Quantities each role has: started, or changed by a move on it.
        let mut declared: BTreeMap<String, BTreeSet<String>> =
            roles.iter().map(|r| (r.name.clone(), r.start.iter().map(|(q, _)| q.clone()).collect())).collect();
        let mut entries = Vec::with_capacity(d.moves.len());
        let mut whens = Vec::with_capacity(d.moves.len());
        for (i, e) in d.moves.iter().enumerate() {
            let field = format!("moves[{i}]");
            if !(e.weight.is_finite() && e.weight > 0.0) {
                p.bad(&field, format!("weight {} is not above 0", e.weight));
            }
            if e.play.is_none() && (e.channels.is_some() || e.length_s.is_some()) {
                p.bad(&field, "channels and length_s are of a play (a use has its own)".into());
            }
            let what = match (&e.use_, &e.role, e.rest, &e.play) {
                (None, None, None, Some(clip)) => self.play(p, &field, (clip, e), &bases),
                (Some(name), Some(role), None, None) => {
                    let Some(r) = roles.iter().position(|x| &x.name == role) else {
                        p.bad(&field, format!("no role {role:?}"));
                        continue;
                    };
                    if roles[r].kind == RoleKind::Landmark {
                        p.bad(&field, format!("{role:?} is a landmark: it only says where"));
                    }
                    for class in &roles[r].classes {
                        let use_id = RecordId::new(&format!("{}.{name}", class.as_str()));
                        match self.moves.get(&use_id) {
                            None => p.list.push((Problem::UnknownUse, field.clone(), format!("class {:?} has no use {name:?}", class.as_str()))),
                            Some(m) => {
                                let qs = declared.entry(role.clone()).or_default();
                                qs.extend(m.effects.iter().filter_map(|e| match e {
                                    Effect::Add { quantity, .. } | Effect::Set { quantity, .. } => Some(quantity.clone()),
                                    Effect::Host { .. } => None,
                                }));
                            }
                        }
                    }
                    Do::Use { name: name.clone(), role: r }
                }
                (None, None, Some(s), None) => {
                    if !(s[0] >= 0.0 && s[0] <= s[1] && s[1].is_finite()) {
                        p.bad(&field, format!("{s:?} is no range of seconds"));
                    }
                    Do::Rest(s)
                }
                _ => {
                    p.bad(&field, "a move is use + role, play, or rest".into());
                    continue;
                }
            };
            entries.push(Entry { what, weight: e.weight, when: Condition::always() });
            whens.push((field, &e.when));
        }
        if d.moves.is_empty() {
            p.bad("moves", "no moves".into());
        }
        let scope = PropScope::Roles(&declared);
        for (entry, (field, when)) in entries.iter_mut().zip(whens) {
            entry.when = self.condition(p, &format!("{field}.when"), when, &scope);
        }
        let goal = (!d.goal.is_empty()).then(|| self.condition(p, "goal", &d.goal, &scope));
        Activity { id: id.clone(), bases, spot, roles, goal, entries }
    }
}

fn channels(list: &[ChannelData]) -> Channels {
    list.iter().fold(Channels::NONE, |all, c| all.and(Channels::of(c.channel())))
}

/// A use without `channels`: the hands it grips with (`either`: the right, the dominant one by default), and the
/// pose on a full-body layer.
fn use_channels(hands: Hands, layer: UseLayer) -> Channels {
    let hands = match hands {
        Hands::Left => Channels::HAND_L,
        Hands::Right | Hands::Either => Channels::HAND_R,
        Hands::Both => Channels::HANDS,
    };
    hands.and(Channels::of(Channel::Pose).when(layer == UseLayer::Full))
}
