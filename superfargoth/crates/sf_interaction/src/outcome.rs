//! What a use does, as data (interaction-outcomes.md, IN49a): the `sf.interact.outcome` record kind, its
//! validation into [`DataIssue`]s, and which outcome answers a verb on an object. Bevy-free; the shell
//! (`sf_interaction_bevy::outcome`) runs it.
//!
//! - [`Outcomes::from_db`] turns names into tags once per rebuild. A bad entry is skipped with one issue, the rest
//!   of the record applies. A bad `verb`, `match`, `def`, need, price or change of state skips the whole record
//!   instead: without what bounds it, an outcome would give for nothing, or without end.
//! - [`Outcomes::resolve`]: the most specific outcome of the verb wins: the object's record, then a def layer it
//!   has, then model, prefix and class as bindings match, then the outcome that matches everything.
//! - States ([`Outcome::adds`]) are declared by being added: `Vocabulary::add_records` makes each a known tag.
//!   A state one of the systems keeps itself (`lit`, `door.open`, the host's own) can be tested, never set.
//! - `held` ([`HeldData`]): the use goes on until something ends it. The states it adds last that long at most, so it has
//!   to add one; the verb that stops it is any other that `requires` that state and `removes` it.
//! - Text, sounds, gestures, effects, items, stats and screens stay names ([`HostEffects`]): only the host knows them.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

use crate::data::{
    Bound, Checker, DEF_KIND, DataIssue, DefData, FilterData, MatchData, MatchIndex, Matcher, ObjectFacts, Problem,
    Vocabulary, last_source,
};
use crate::def::{TagFilter, TagId};
use crate::states::Ttl;

/// Record kind of an outcome ([`OutcomeData`]).
pub const OUTCOME_KIND: &str = "sf.interact.outcome";
/// The noise kind of an outcome that names none.
pub const NOISE_USE: TagId = TagId::of("noise.use");

/// `sf.interact.outcome`: what a use of `verb` does; record id = the outcome's own name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutcomeData {
    /// The verb it answers.
    pub verb: String,
    /// Which objects: at most one key; none = every object whose def has the verb (one without a def has no verbs).
    #[serde(rename = "match")]
    pub matcher: MatchData,
    /// Instead of `match`: the objects an `sf.interact.def` layer applies to.
    pub def: Option<RecordId>,
    /// Checked in order before the use: the first whose tags fail refuses it.
    pub needs: Vec<NeedData>,
    /// Object states added, by name.
    pub adds: BTreeMap<String, Ttl>,
    /// Object states removed (before `adds`).
    pub removes: Vec<String>,
    pub noise: Option<NoiseData>,
    /// Text key shown to the user.
    pub say: Option<String>,
    pub sound: Option<String>,
    /// A short gesture of the user.
    pub clip: Option<String>,
    /// Particles at the object.
    pub effect: Option<String>,
    /// A screen of the host's.
    pub opens: Option<String>,
    /// Tags that arrive at the object, as if a spell struck it alone (magic.md "The world reacts"): `element.fire` lights it.
    pub meets: Vec<String>,
    /// Items the user gets: name to count.
    pub gives: BTreeMap<String, u32>,
    /// Items the user loses: name to count.
    pub takes: BTreeMap<String, u32>,
    /// The user's stats changed by an amount.
    pub stats: BTreeMap<String, f32>,
    /// The use goes on (an instrument played) until one of its states goes or the user does what `until` says.
    pub held: Option<HeldData>,
}

/// How a use that goes on ends by itself. It always ends with its object, its user, or the user knocked down.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeldData {
    /// What the user does, or suffers, that ends it; all of them when not given.
    pub until: Vec<HoldEnd>,
}

impl Default for HeldData {
    fn default() -> Self {
        Self { until: vec![HoldEnd::Move, HoldEnd::Jump, HoldEnd::Hit] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HoldEnd {
    /// The user walks.
    Move,
    Jump,
    /// A hit that takes the user's body.
    Hit,
}

/// One condition of a use, over the object's states and the user's tags together.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeedData {
    pub tags: FilterData,
    /// Text key of the refusal.
    pub say: String,
}

/// The noise a use makes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoiseData {
    /// How far it is heard in open air, m.
    pub reach_m: f32,
    /// The noise kind the host maps; absent = [`NOISE_USE`].
    #[serde(default)]
    pub kind: Option<String>,
    /// Listeners learn who made it, not only where.
    #[serde(default = "reveals")]
    pub reveals_maker: bool,
}

/// A use is seen as its user's doing, like a door's.
fn reveals() -> bool {
    true
}

/// A validated condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub tags: TagFilter,
    /// The refusal's reason tag; its text key is [`Outcomes::reason_text`].
    pub reason: TagId,
}

/// A validated noise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoiseMade {
    pub reach_m: f32,
    pub kind: TagId,
    pub reveals_maker: bool,
}

/// The part of an outcome the host carries out, as the names the record gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostEffects {
    pub say: Option<String>,
    pub sound: Option<String>,
    pub clip: Option<String>,
    pub effect: Option<String>,
    pub opens: Option<String>,
    pub meets: Vec<String>,
    pub gives: Vec<(String, u32)>,
    pub takes: Vec<(String, u32)>,
    pub stats: Vec<(String, f32)>,
}

/// A validated outcome.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub id: RecordId,
    pub needs: Vec<Need>,
    pub adds: Vec<(TagId, Ttl)>,
    pub removes: Vec<TagId>,
    pub noise: Option<NoiseMade>,
    pub host: Arc<HostEffects>,
    pub held: Option<HeldData>,
}

impl Outcome {
    /// The first need that `tags` (the object's states and the user's tags) fail.
    #[must_use]
    pub fn refusal(&self, tags: &[TagId]) -> Option<&Need> {
        self.needs.iter().find(|n| !n.tags.matches(tags))
    }
}

/// `data` checked; `None` when the whole record is skipped (module docs).
fn compile(c: &mut Checker<'_>, data: &OutcomeData) -> Option<Outcome> {
    if !c.verb("verb", &data.verb) {
        return None;
    }
    let names = [&data.say, &data.sound, &data.clip, &data.effect, &data.opens];
    if names.iter().all(|n| n.is_none()) && data.adds.is_empty() && data.removes.is_empty() && data.meets.is_empty() {
        let message = "nothing the player could notice (say, sound, clip, effect, opens, meets, adds, removes)";
        c.issue(Problem::Unnoticed, "", message.into());
        return None;
    }
    let mut needs = Vec::new();
    for (i, need) in data.needs.iter().enumerate() {
        let tags = c.filter(&format!("needs.{i}.tags"), &need.tags)?;
        if need.say.is_empty() {
            c.issue(Problem::BadValue, &format!("needs.{i}.say"), "a refusal needs its text key".into());
            return None;
        }
        needs.push(Need { tags, reason: TagId::of(&need.say) });
    }
    let mut adds = Vec::new();
    for (name, ttl) in &data.adds {
        let field = format!("adds.{name}");
        if !c.key(&field, name) || !settable(c, &field, name) {
            return None;
        }
        if let Ttl::Secs(s) = *ttl
            && !(s.is_finite() && s > 0.0)
        {
            c.issue(Problem::BadValue, &field, format!("not a time: {s} s"));
            return None;
        }
        adds.push((TagId::of(name), *ttl));
    }
    let mut removes = Vec::new();
    for (i, name) in data.removes.iter().enumerate() {
        if !settable(c, &format!("removes.{i}"), name) {
            return None;
        }
        removes.push(TagId::of(name));
    }
    if data.held.is_some() && adds.is_empty() {
        c.issue(Problem::BadValue, "held", "a use that goes on needs a state in `adds`: it lasts as long as that".into());
        return None;
    }
    let noise = data.noise.as_ref().and_then(|n| {
        if !(n.reach_m.is_finite() && n.reach_m > 0.0) {
            c.issue(Problem::BadValue, "noise.reach_m", format!("not a distance: {} m", n.reach_m));
            return None;
        }
        let kind = n.kind.as_deref().map_or(NOISE_USE, TagId::of);
        Some(NoiseMade { reach_m: n.reach_m, kind, reveals_maker: n.reveals_maker })
    });
    let takes = amounts(c, "takes", &data.takes, |n| n > 0);
    if takes.len() < data.takes.len() {
        return None;
    }
    let host = HostEffects {
        say: named(c, "say", data.say.as_ref()),
        sound: named(c, "sound", data.sound.as_ref()),
        clip: named(c, "clip", data.clip.as_ref()),
        effect: named(c, "effect", data.effect.as_ref()),
        opens: named(c, "opens", data.opens.as_ref()),
        meets: data.meets.clone(),
        gives: amounts(c, "gives", &data.gives, |n| n > 0),
        takes,
        stats: amounts(c, "stats", &data.stats, f32::is_finite),
    };
    Some(Outcome { id: c.record.clone(), needs, adds, removes, noise, host: Arc::new(host), held: data.held.clone() })
}

/// Whether an outcome may set the state `name`.
fn settable(c: &mut Checker<'_>, field: &str, name: &str) -> bool {
    if !c.vocab.tags.contains(name) {
        c.issue(Problem::UnknownTag, field, format!("unknown state {name:?}"));
        return false;
    }
    if c.vocab.owns(TagId::of(name)) {
        c.issue(Problem::BadValue, field, format!("state {name:?} is kept by its own system: data may only test it"));
        return false;
    }
    true
}

fn named(c: &mut Checker<'_>, field: &str, value: Option<&String>) -> Option<String> {
    let value = value?;
    if value.is_empty() {
        c.issue(Problem::BadValue, field, "an empty name".into());
        return None;
    }
    Some(value.clone())
}

/// The valid entries of `map`. A name with a `.` is fine here (names are the host's), though no patch path reaches it.
fn amounts<T: Copy + std::fmt::Display>(
    c: &mut Checker<'_>,
    field: &str,
    map: &BTreeMap<String, T>,
    ok: impl Fn(T) -> bool,
) -> Vec<(String, T)> {
    let mut out = Vec::new();
    for (name, &amount) in map {
        if name.is_empty() || !ok(amount) {
            c.issue(Problem::BadValue, &format!("{field}.{name}"), format!("not an amount: {amount} of {name:?}"));
        } else {
            out.push((name.clone(), amount));
        }
    }
    out
}

/// Which objects an outcome answers on.
enum Target {
    Match(Matcher),
    Def(RecordId),
    Every,
}

fn target(c: &mut Checker<'_>, db: &RecordDb, data: &OutcomeData) -> Option<Target> {
    let open = data.matcher == MatchData::default();
    match (&data.def, Matcher::of(&data.matcher)) {
        (Some(def), _) if open => {
            if db.get::<DefData>(def).is_none() {
                c.issue(Problem::MissingDef, "def", format!("no {DEF_KIND} record {:?}", def.as_str()));
                return None;
            }
            Some(Target::Def(def.clone()))
        }
        (None, Some(m)) => Some(Target::Match(m)),
        (None, None) if open => Some(Target::Every),
        _ => {
            c.issue(Problem::MatchKeys, "match", "at most one of record, model, prefix, class, or `def`".into());
            None
        }
    }
}

/// One verb's outcomes by what they match.
#[derive(Clone, Debug, Default, PartialEq)]
struct OfVerb {
    index: MatchIndex,
    by_def: BTreeMap<RecordId, Bound>,
    every: Option<Bound>,
}

/// Every valid outcome of the records.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcomes {
    by_id: HashMap<RecordId, Arc<Outcome>>,
    by_verb: HashMap<TagId, OfVerb>,
    /// Reason tag to its text key.
    reasons: HashMap<TagId, String>,
}

impl Outcomes {
    /// Every `sf.interact.outcome` record of `db`, checked against `vocab` (with `db`'s records added).
    #[must_use]
    pub fn from_db(db: &RecordDb, vocab: &Vocabulary) -> (Self, Vec<DataIssue>) {
        let mut out = Self::default();
        let mut issues = Vec::new();
        for (id, data) in db.iter::<OutcomeData>() {
            let mut c = Checker { vocab, record_kind: OUTCOME_KIND, record: id, issues: Vec::new() };
            if let Some(target) = target(&mut c, db, data)
                && let Some(outcome) = compile(&mut c, data)
            {
                out.insert(target, Bound::of::<OutcomeData>(db, id, id.clone()), data, outcome);
            }
            let mut found = c.issues;
            if !found.is_empty() {
                let source = last_source::<OutcomeData>(db, id);
                for issue in &mut found {
                    issue.source.clone_from(&source);
                }
                issues.extend(found);
            }
        }
        (out, issues)
    }

    fn insert(&mut self, target: Target, b: Bound, data: &OutcomeData, outcome: Outcome) {
        let of = self.by_verb.entry(TagId::of(&data.verb)).or_default();
        match target {
            Target::Match(m) => of.index.insert(m, b),
            Target::Def(d) => {
                if of.by_def.get(&d).is_none_or(|old| *old < b) {
                    of.by_def.insert(d, b);
                }
            }
            Target::Every => {
                if of.every.as_ref().is_none_or(|old| *old < b) {
                    of.every = Some(b);
                }
            }
        }
        self.reasons.extend(data.needs.iter().map(|n| (TagId::of(&n.say), n.say.clone())));
        self.by_id.insert(outcome.id.clone(), Arc::new(outcome));
    }

    /// The outcome of `verb` on an object with `facts` and the def `layers` (the strongest first): record > def
    /// layer > model > longest prefix > class > every object; equal ones as bindings, the later in load order.
    #[must_use]
    pub fn resolve<'l>(
        &self,
        verb: TagId,
        facts: &ObjectFacts,
        layers: impl IntoIterator<Item = &'l RecordId>,
    ) -> Option<&Arc<Outcome>> {
        let of = self.by_verb.get(&verb)?;
        let id = of
            .index
            .exact(facts)
            .or_else(|| layers.into_iter().find_map(|l| of.by_def.get(l)).map(|b| &b.to))
            .or_else(|| of.index.group(facts))
            .or_else(|| of.every.as_ref().map(|b| &b.to))?;
        self.by_id.get(id)
    }

    /// The text key of a refusal's reason, when a need gave it.
    #[must_use]
    pub fn reason_text(&self, reason: TagId) -> Option<&str> {
        self.reasons.get(&reason).map(String::as_str)
    }

    /// The outcome record `id`, when it is valid.
    #[must_use]
    pub fn get(&self, id: &RecordId) -> Option<&Arc<Outcome>> {
        self.by_id.get(id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}
