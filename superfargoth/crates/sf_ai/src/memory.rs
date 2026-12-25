//! What people know about deeds, and how word of them gets round (`AI13`, `AI43` core; `docs/specs/ai-memory.md`).
//!
//! - [`Fact`]: one deed, kept once in the [`MemoryStore`]; its content never changes in the telling. A kind that is
//!   `aggregate` counts repeats in one fact per (who, kind, to whom).
//! - [`Known`]: one holder's view of it: seen (`hops` 0) or told (by whom, how sure). It fades with the kind's half-life
//!   ([`FactKind::salience_at`]); nothing ticks, reads compute it.
//! - [`MemoryStore::swap`]: two people who meet tell each other their most telling facts. No dice; both sides offer from
//!   what they knew before the meeting. When people meet is the host's.
//! - [`MemoryStore::retract`]: the deed leaves the table (a pardon). Ids are never used again, so a holder's reference to it
//!   is dead and dropped on its next change. [`MemoryStore::forget_one`]: one person keeps quiet, the others still know.
//! - [`Recall`]: dialogue's view ([`RecallSource`]), so a person speaks only of what reached them.
//!
//! **Canonical technique:** knowledge per holder with its source and strength, passed on when people meet (Ryan and others
//! 2015, "Toward Characters Who Observe, Tell, Misremember, and Lie"), without their misremembering (owner). Bevy-free.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_ids::{ActorKey, PlayerKey};
use sf_records::{RecordDb, RecordId};
use sf_rpg::GameTime;
use sf_rpg::recall::{FactRef, KnownView, RecallSource};
use smallvec::SmallVec;

/// `sf_records` kind of the fact kinds.
pub const FACT_KIND_KIND: &str = "sf.ai.fact_kind";

/// A deed in the [`MemoryStore`]; never used twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FactId(pub u64);

/// An `sf.ai.fact_kind` record (the kind is its id).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactKind {
    /// Whether people pass it on.
    pub shareable: bool,
    /// How many mouths it goes through at most.
    pub max_hops: u8,
    /// How much it is worth telling while fresh, 0 to 1.
    pub salience: f32,
    /// Days until it is worth half as much.
    pub half_life_days: f32,
    /// Repeats count up in one fact.
    #[serde(default)]
    pub aggregate: bool,
}

impl FactKind {
    /// What is wrong with the record's numbers.
    fn refuse(&self) -> Option<&'static str> {
        if !(0.0..=1.0).contains(&self.salience) {
            return Some("`salience` is not between 0 and 1");
        }
        (!self.half_life_days.is_finite() || self.half_life_days <= 0.0).then_some("`half_life_days` is not above 0")
    }

    /// How much it is worth telling at `now` to somebody who learned it at `learned`.
    #[must_use]
    pub fn salience_at(&self, learned: GameTime, now: GameTime) -> f32 {
        self.salience * 0.5_f32.powf(days(learned, now) / self.half_life_days)
    }
}

#[allow(clippy::cast_precision_loss)] // game days
fn days(from: GameTime, to: GameTime) -> f32 {
    to.total_minutes().saturating_sub(from.total_minutes()) as f32 / 1440.0
}

/// The loaded fact kinds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FactKinds(BTreeMap<RecordId, FactKind>);

impl FactKinds {
    /// # Errors
    /// The kind is registered already.
    pub fn register(db: &mut RecordDb) -> Result<(), sf_records::RecordError> {
        db.register_serde::<FactKind>(FACT_KIND_KIND)
    }

    /// The kinds of `db`; the second value lists the refused rows.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<String>) {
        let (mut kinds, mut errors) = (Self::default(), Vec::new());
        for (id, kind) in db.iter::<FactKind>() {
            match kind.refuse() {
                Some(why) => errors.push(format!("{FACT_KIND_KIND} {id}: {why}; ignored")),
                None => _ = kinds.0.insert(id.clone(), kind.clone()),
            }
        }
        (kinds, errors)
    }

    #[must_use]
    pub fn get(&self, kind: &RecordId) -> Option<&FactKind> {
        self.0.get(kind)
    }

    /// Each kind and whether people pass it on (for [`sf_rpg::recall::validate`]).
    pub fn iter(&self) -> impl Iterator<Item = (&RecordId, &FactKind)> {
        self.0.iter()
    }
}

/// Limits and rates (the host binds them; all guesses until played).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MemoryConfig {
    /// Facts one person keeps.
    pub per_npc: usize,
    /// Deeds the world keeps.
    pub facts_max: usize,
    /// Worth telling below this: forgotten.
    pub forget_below: f32,
    /// How much surer the teller is than who hears it.
    pub confidence_mul: f32,
    /// Ceiling over every kind's `max_hops`.
    pub max_hops: u8,
    /// Facts each tells at one meeting.
    pub swap_n: usize,
    /// Less sure than this: not passed on.
    pub min_share_confidence: u8,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self { per_npc: 32, facts_max: 16384, forget_below: 0.05, confidence_mul: 0.7, max_hops: 3, swap_n: 2, min_share_confidence: 64 }
    }
}

/// What the rules of memory are, and when it is.
#[derive(Clone, Copy, Debug)]
pub struct MemoryRules<'a> {
    pub kinds: &'a FactKinds,
    pub config: &'a MemoryConfig,
    pub now: GameTime,
}

/// Something somebody did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deed {
    /// An `sf.ai.fact_kind`.
    pub kind: RecordId,
    /// Who did it ([`ActorKey::player`] for a player).
    pub subject: ActorKey,
    /// To whom.
    pub about: Option<ActorKey>,
    /// The settlement.
    pub place: Option<RecordId>,
    /// A count, a sum.
    pub value: i32,
}

/// A deed in the store.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fact {
    pub deed: Deed,
    /// The last time it was done.
    pub at: GameTime,
}

/// One holder's view of one fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    pub fact: FactId,
    /// `None`: seen, or told by a script or a quest.
    pub heard_from: Option<ActorKey>,
    /// 0: seen.
    pub hops: u8,
    /// 255: certain.
    pub confidence: u8,
    /// The value as heard.
    pub value: i32,
    /// When it was last done, as heard.
    pub at: GameTime,
    pub learned_at: GameTime,
}

impl Known {
    /// Newer than `old`, or as new and surer.
    fn beats(&self, old: &Self) -> bool {
        (self.at, self.confidence) > (old.at, old.confidence)
    }
}

/// Every deed anybody may know of, and who knows what. Plain data: this is also what a save holds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryStore {
    facts: BTreeMap<FactId, Fact>,
    next: u64,
    known: BTreeMap<ActorKey, Vec<Known>>,
}

impl MemoryStore {
    #[must_use]
    pub fn fact(&self, id: FactId) -> Option<&Fact> {
        self.facts.get(&id)
    }

    /// Records a deed that somebody saw or will be told of; `None` for an unknown kind. Nobody knows it yet.
    pub fn record(&mut self, deed: Deed, rules: &MemoryRules) -> Option<FactId> {
        let kind = rules.kinds.get(&deed.kind)?;
        let same = |f: &Deed| f.kind == deed.kind && f.subject == deed.subject && f.about == deed.about;
        if kind.aggregate
            && let Some((id, fact)) = self.facts.iter_mut().find(|(_, f)| same(&f.deed))
        {
            fact.deed.value = fact.deed.value.saturating_add(deed.value);
            fact.deed.place = deed.place;
            fact.at = fact.at.max(rules.now);
            return Some(*id);
        }
        if self.facts.len() >= rules.config.facts_max.max(1) {
            self.make_room(rules.config.facts_max.max(1) - 1);
        }
        let id = FactId(self.next);
        self.next += 1;
        self.facts.insert(id, Fact { deed, at: rules.now });
        Some(id)
    }

    /// Down to `keep` facts: first those nobody knows, then the oldest.
    fn make_room(&mut self, keep: usize) {
        let held: std::collections::BTreeSet<FactId> = self.known.values().flatten().map(|k| k.fact).collect();
        self.facts.retain(|id, _| held.contains(id));
        let mut by_age: Vec<(GameTime, FactId)> = self.facts.iter().map(|(id, f)| (f.at, *id)).collect();
        by_age.sort_unstable();
        for (_, id) in by_age.iter().take(self.facts.len().saturating_sub(keep)) {
            self.facts.remove(id);
        }
    }

    /// `holder` saw it happen, this sure.
    pub fn witness(&mut self, holder: ActorKey, fact: FactId, confidence: u8, rules: &MemoryRules) -> bool {
        self.told(holder, fact, None, 0, confidence, rules)
    }

    /// `holder` learns of it as it is now, from `heard_from` (`None`: a script, a quest, or its own eyes at 0 hops).
    /// `false`: it knew better already, or there is no such fact.
    pub fn told(&mut self, holder: ActorKey, fact: FactId, heard_from: Option<ActorKey>, hops: u8, confidence: u8, rules: &MemoryRules) -> bool {
        let Some(f) = self.facts.get(&fact) else { return false };
        let known = Known { fact, heard_from, hops, confidence, value: f.deed.value, at: f.at, learned_at: rules.now };
        self.learn(holder, known, rules)
    }

    fn learn(&mut self, holder: ActorKey, new: Known, rules: &MemoryRules) -> bool {
        let Self { facts, known, .. } = self;
        let mine = known.entry(holder).or_default();
        let worth = |k: &Known| worth(facts, k, rules);
        mine.retain(|k| worth(k).is_some());
        match mine.iter_mut().find(|k| k.fact == new.fact) {
            Some(old) if new.beats(old) => *old = new,
            Some(_) => return false,
            None => mine.push(new),
        }
        while mine.len() > rules.config.per_npc {
            let least = mine.iter().enumerate().min_by(|(_, a), (_, b)| {
                worth(a).unwrap_or(0.0).total_cmp(&worth(b).unwrap_or(0.0)).then(a.fact.cmp(&b.fact))
            });
            let Some(least) = least.map(|(i, _)| i) else { break };
            mine.remove(least);
        }
        mine.iter().any(|k| k.fact == new.fact)
    }

    /// The deed is no longer true (a pardon): nobody speaks of it any more.
    pub fn retract(&mut self, fact: FactId) -> bool {
        self.facts.remove(&fact).is_some()
    }

    /// One person keeps quiet about it. Whoever it told already still knows.
    pub fn forget_one(&mut self, holder: ActorKey, fact: FactId) -> bool {
        let Some(mine) = self.known.get_mut(&holder) else { return false };
        let before = mine.len();
        mine.retain(|k| k.fact != fact);
        mine.len() < before
    }

    /// What `holder` still knows, the most telling first.
    #[must_use]
    pub fn known(&self, holder: ActorKey, rules: &MemoryRules) -> Vec<Known> {
        let mut mine: Vec<(f32, Known)> =
            self.known.get(&holder).into_iter().flatten().filter_map(|k| Some((worth(&self.facts, k, rules)?, *k))).collect();
        mine.sort_by(|(a, x), (b, y)| b.total_cmp(a).then(x.fact.cmp(&y.fact)));
        mine.into_iter().map(|(_, k)| k).collect()
    }

    /// `a` and `b` meet and talk. Who learned what, `b`'s news for `a` last.
    pub fn swap(&mut self, a: ActorKey, b: ActorKey, rules: &MemoryRules) -> Vec<(ActorKey, FactId)> {
        if a == b {
            return Vec::new();
        }
        let (of_a, of_b) = (self.known(a, rules), self.known(b, rules));
        let told: Vec<_> = self.offer(a, &of_a, &of_b, rules).into_iter().map(|k| (b, k)).chain(self.offer(b, &of_b, &of_a, rules).into_iter().map(|k| (a, k))).collect();
        told.into_iter().filter(|(who, k)| self.learn(*who, *k, rules)).map(|(who, k)| (who, k.fact)).collect()
    }

    /// What `teller` has to tell somebody who knows `theirs`, as that one will know it.
    fn offer(&self, teller: ActorKey, mine: &[Known], theirs: &[Known], rules: &MemoryRules) -> Vec<Known> {
        let news = mine.iter().filter_map(|k| {
            let kind = rules.kinds.get(&self.facts.get(&k.fact)?.deed.kind)?;
            let may = kind.shareable && k.hops < kind.max_hops.min(rules.config.max_hops) && k.confidence >= rules.config.min_share_confidence;
            let as_told = Known { heard_from: Some(teller), hops: k.hops + u8::from(may), confidence: less_sure(k.confidence, rules.config.confidence_mul), learned_at: rules.now, ..*k };
            (may && theirs.iter().find(|t| t.fact == k.fact).is_none_or(|t| as_told.beats(t))).then_some(as_told)
        });
        news.take(rules.config.swap_n).collect()
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to a byte
fn less_sure(confidence: u8, mul: f32) -> u8 {
    (f32::from(confidence) * mul).round().clamp(0.0, 255.0) as u8
}

/// How telling an entry is; `None`: forgotten, or its deed is gone.
fn worth(facts: &BTreeMap<FactId, Fact>, k: &Known, rules: &MemoryRules) -> Option<f32> {
    let salience = rules.kinds.get(&facts.get(&k.fact)?.deed.kind)?.salience_at(k.learned_at, rules.now);
    (salience >= rules.config.forget_below).then(|| salience * f32::from(k.confidence) / 255.0)
}

/// Dialogue's view of the store at one moment.
#[derive(Clone, Copy, Debug)]
pub struct Recall<'a> {
    pub store: &'a MemoryStore,
    pub rules: MemoryRules<'a>,
}

impl Recall<'_> {
    fn view(&self, fact: &Fact, k: &Known) -> KnownView {
        KnownView {
            fact: FactRef(k.fact.0),
            kind: fact.deed.kind.clone(),
            hops: k.hops,
            conf: k.confidence,
            age_days: self.rules.now.day.saturating_sub(k.at.day),
            value: k.value,
            teller: k.heard_from,
            place: fact.deed.place.clone(),
        }
    }
}

impl RecallSource for Recall<'_> {
    fn known_about(&self, holder: ActorKey, player: PlayerKey, out: &mut SmallVec<[KnownView; 8]>) {
        let about = self.store.known(holder, &self.rules);
        let views = about.iter().filter_map(|k| {
            let fact = self.store.fact(k.fact)?;
            (fact.deed.subject == ActorKey::player(player)).then(|| self.view(fact, k))
        });
        out.extend(views.take(out.inline_size()));
    }

    fn deeds_of(&self, player: PlayerKey, out: &mut SmallVec<[KnownView; 8]>) {
        // The player knows their own deeds for certain, the latest first.
        let mut deeds: Vec<_> = self.store.facts.iter().filter(|(_, f)| f.deed.subject == ActorKey::player(player)).collect();
        deeds.sort_by_key(|(id, f)| std::cmp::Reverse((f.at, **id)));
        let own = |(id, f): (&FactId, &Fact)| {
            self.view(f, &Known { fact: *id, heard_from: None, hops: 0, confidence: u8::MAX, value: f.deed.value, at: f.at, learned_at: f.at })
        };
        out.extend(deeds.into_iter().take(out.inline_size()).map(own));
    }
}
