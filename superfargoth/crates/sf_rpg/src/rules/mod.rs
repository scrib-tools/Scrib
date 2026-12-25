//! The dialogue rule database (dialogue-rules.md; Ruskin, GDC 2012 "Rule Databases for
//! Contextual Dialogue and Game Logic"): a query (concept + who + event facts) is matched
//! against rules bucketed by concept and sorted best-first; the highest priority, then the most
//! specific, then the least recently used, then a seeded pick wins. Pure and host-only: no RNG
//! state, never per frame.
//!
//! DQ-23a: facts, rules, the database and selection. DQ-23b: [`DialogueMemory`] (once, cooldown,
//! recency, writes, the `sf/dialogue` save), which selection reads through [`MemoryView`].

mod condition;
mod facts;
mod memory;
mod rule;

pub(crate) use rule::fnv1a64;

use std::collections::{HashMap, HashSet};

use smallvec::SmallVec;
use sf_records::RecordId;

pub use condition::Condition;
pub use facts::{
    FactKey, FactPath, FactResolver, FactSpec, FactTable, FactValue, Facts, KeyError, MemScope, MemScopeKind,
    NoResolver, Outside, QueryCtx, QuestField, QuestPath, Sym, event, frame, quest_fact, sym,
};
pub use memory::{
    DIALOGUE_SECTION, DIALOGUE_VERSION, DialogueMemory, DialogueMemorySave, HEARD_PREFIX, MAX_ENTRIES, MemScopeKey, MemoryChanged,
    MemoryParams, PER_SPEAKER, RECENCY_WINDOW_S, RuleFired,
};
pub use rule::{
    CmpOp, Concept, Cooldown, CooldownDef, Criterion, DialogueEffect, FactWrite, FollowUp, FollowUpDef, FollowWho, LineRef, Lock,
    MissingIs, OncePer, PRIORITY_CONTENT, PRIORITY_FALLBACK, PRIORITY_OVERRIDE, RULE_RECORD, Response, Rule, RuleDef, RuleError, Test,
    WriteDef, WriteOp, secs_to_ticks,
};

/// The host's fixed-tick counter selection and memory count in (pattern: `AiExecTick`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct DialogueTick(pub u64);

/// Index of a rule in its [`RuleDb`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RuleIdx(pub u32);

/// Read access to `DialogueMemory` (DQ-23b implements it).
pub trait MemoryView {
    /// The rule's `once` is spent for `scope`.
    fn once_spent(&self, rule: &RecordId, scope: MemScope) -> bool;
    /// The rule fired in `scope` less than `ticks` ago.
    fn cooling(&self, rule: &RecordId, scope: MemScope, ticks: u32, now: DialogueTick) -> bool;
    /// Ticks since the rule last fired in `scope`, if still inside the recency window (`None`:
    /// never, or forgotten; the oldest).
    fn fired_ago(&self, rule: &RecordId, scope: MemScope, now: DialogueTick) -> Option<u64>;
    /// A `memory.*` fact by name (`Missing` when unset or expired).
    fn fact(&self, scope: MemScope, name: &str, now: DialogueTick) -> FactValue;
}

/// An empty memory: nothing spent, cooling or remembered.
pub struct NoMemory;

impl MemoryView for NoMemory {
    fn once_spent(&self, _: &RecordId, _: MemScope) -> bool {
        false
    }
    fn cooling(&self, _: &RecordId, _: MemScope, _: u32, _: DialogueTick) -> bool {
        false
    }
    fn fired_ago(&self, _: &RecordId, _: MemScope, _: DialogueTick) -> Option<u64> {
        None
    }
    fn fact(&self, _: MemScope, _: &str, _: DialogueTick) -> FactValue {
        FactValue::Missing
    }
}

/// How many winners a query wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The best rule (tie group broken by recency, then the seed).
    Best,
    /// Any passing rule (topic list).
    Exists,
    /// The best rule per `slot`, up to `max`, in rank order (quick replies).
    Ranked { max: u8 },
}

/// A query: concept, who, the host tick (the seed) and the emitter's facts (Valve's query bag).
#[derive(Clone, Debug)]
pub struct Query {
    pub concept: Concept,
    pub ctx: QueryCtx,
    pub tick: DialogueTick,
    pub event: SmallVec<[(FactKey, FactValue); 8]>,
    pub mode: Mode,
}

impl Query {
    pub fn new(concept: Concept, ctx: QueryCtx, tick: DialogueTick) -> Self {
        Self { concept, ctx, tick, event: SmallVec::new(), mode: Mode::Best }
    }

    #[must_use]
    pub fn mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }

    #[must_use]
    pub fn with(mut self, key: FactKey, value: FactValue) -> Self {
        self.event.push((key, value));
        self
    }

    /// The memory scope `kind` means for this query ([`scope_of`]).
    pub fn scope(&self, kind: MemScopeKind) -> MemScope {
        scope_of(kind, &self.ctx)
    }

    /// The recency scope: the speaker when there is one, else the world.
    pub fn recency_scope(&self) -> MemScope {
        self.scope(MemScopeKind::Speaker)
    }

    /// `splitmix64(tick ^ fold(speaker) ^ fnv1a64(concept))` ("Selection" 4).
    pub fn seed(&self) -> u64 {
        let speaker = self.ctx.speaker.map_or(0, |s| {
            #[expect(clippy::cast_possible_truncation, reason = "folding the halves of a u128 key")]
            let folded = (s.0 >> 64) as u64 ^ s.0 as u64;
            folded
        });
        splitmix64(self.tick.0 ^ speaker ^ self.concept.stable_hash())
    }
}

/// The memory scope `kind` means for `ctx`; `Speaker` without a speaker is `World`.
pub fn scope_of(kind: MemScopeKind, ctx: &QueryCtx) -> MemScope {
    match (kind, ctx.speaker) {
        (MemScopeKind::Speaker, Some(s)) => MemScope::Speaker(s),
        (MemScopeKind::Player, _) => MemScope::Player(ctx.player),
        _ => MemScope::World,
    }
}

/// `SplitMix64` finaliser (Steele, Lea, Flood 2014).
pub fn splitmix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// One winner.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub rule: RuleIdx,
    pub response: Response,
    /// Send `RuleFired` to memory: the rule has `once`, `cooldown` or writes, or won a tie
    /// group of more than one (recency).
    pub fire: bool,
    /// The query's `event.fact` (recall, gossip): `RuleFired::fact`, so a per-fact `once` marks
    /// this fact.
    pub fact: Option<crate::recall::FactRef>,
}

/// An unmet requirement: the criterion's key and test, and what was read (dialogue-checks.md
/// "Gates": the option row shows have/need).
#[derive(Clone, Debug, PartialEq)]
pub struct Req {
    pub key: FactKey,
    pub test: Test,
    /// The fact's value (`Missing` when nothing answered).
    pub have: FactValue,
    /// [`Test::CmpFact`]: the other fact's value.
    pub other: Option<FactValue>,
}

impl Req {
    /// The number the criterion needs: a `Cmp` constant or the other fact's value.
    pub fn need(&self) -> Option<f64> {
        match &self.test {
            Test::Cmp(_, v) => Some(*v),
            Test::CmpFact(..) => self.other.as_ref().and_then(FactValue::number),
            _ => None,
        }
    }

    /// The player's number (`None`: `Missing` or not a number).
    pub fn have(&self) -> Option<f64> {
        self.have.number()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Selection {
    Picked(SmallVec<[Pick; 1]>),
    /// Nothing passed. `near_miss`: some rule failed only on soft criteria (Info Refusal).
    None { near_miss: bool },
}

impl Selection {
    /// The first pick's rule, if any.
    pub fn first(&self) -> Option<RuleIdx> {
        match self {
            Self::Picked(p) => p.first().map(|p| p.rule),
            Self::None { .. } => None,
        }
    }
}

/// Rules of one concept sorted by rank, split by speaker id.
#[derive(Clone, Debug, Default)]
struct Bucket {
    by_speaker: HashMap<RecordId, Vec<RuleIdx>>,
    general: Vec<RuleIdx>,
}

/// Collects rules at load; [`RuleDbBuilder::build`] sorts them into buckets.
#[derive(Debug, Default)]
pub struct RuleDbBuilder {
    table: FactTable,
    rules: Vec<Rule>,
    ids: HashMap<RecordId, usize>,
    replaced: Vec<RecordId>,
    fact_once_elsewhere: Vec<RecordId>,
}

impl RuleDbBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// The key table, to intern keys and segments before inserting compiled rules.
    pub fn table(&mut self) -> &mut FactTable {
        &mut self.table
    }

    /// Compiles and inserts a record (`sf.dialogue.rule`).
    pub fn insert_def(&mut self, def: &RuleDef, resolver: &dyn FactResolver, tick_hz: f32) -> Result<(), RuleError> {
        let rule = def.compile(&mut self.table, resolver, tick_hz)?;
        self.insert(rule)
    }

    /// Why a `chat.*` rule (a two-NPC exchange line, dialogue-exchanges.md "Content rules") can't
    /// load: exchanges take no player input, teach only, and the query's player is only the
    /// nearest one, so nothing may land in a player's scope.
    fn chat_refusal(&self, rule: &Rule) -> Option<&'static str> {
        let Concept::Named(id) = &rule.concept else { return None };
        if !id.as_str().starts_with(crate::exchange::CHAT_PREFIX) {
            return None;
        }
        if rule.response.replies.is_some() || rule.response.options.is_some() || rule.check.is_some() {
            return Some("exchanges take no player input (no replies, options or check)");
        }
        if rule.effects.iter().any(|e| !matches!(e, DialogueEffect::Learn(_))) {
            return Some("exchange lines carry no effect but `Learn`");
        }
        let player_write = rule
            .writes
            .iter()
            .any(|w| matches!(self.table.spec(w.key), Some(FactSpec::Memory { scope: MemScopeKind::Player, .. })));
        if rule.once == Some(MemScopeKind::Player)
            || rule.cooldown.as_ref().is_some_and(|c| c.scope == MemScopeKind::Player)
            || player_write
        {
            return Some("no player-scoped once, cooldown or write (the query's player is only the nearest)");
        }
        None
    }

    /// Inserts a rule (adapters insert compiled rules directly). A duplicate id replaces the
    /// earlier rule in place (last mod wins; listed by [`RuleDbBuilder::replaced`]). Refuses a
    /// write outside `memory.*` and keys the table does not know.
    pub fn insert(&mut self, mut rule: Rule) -> Result<(), RuleError> {
        for w in &rule.writes {
            match self.table.spec(w.key) {
                Some(s) if s.is_memory() => {}
                Some(_) => {
                    return Err(RuleError::WriteOutsideMemory { rule: rule.id, key: self.table.text(w.key).to_owned() });
                }
                None => return Err(RuleError::UnknownKey { rule: rule.id, key: w.key.0 }),
            }
        }
        if let Some(why) = self.chat_refusal(&rule) {
            return Err(RuleError::Chat { rule: rule.id, why });
        }
        self.recall_voice(&mut rule)?;
        let concept = match &rule.concept {
            Concept::Named(id) => id.as_str(),
            _ => "",
        };
        if rule.once.is_some()
            && rule.once_per == OncePer::Fact
            && crate::recall::recall_kind(concept).is_none()
            && concept != crate::recall::CHAT_GOSSIP
            && !self.fact_once_elsewhere.contains(&rule.id)
        {
            self.fact_once_elsewhere.push(rule.id.clone());
        }
        for c in rule.criteria.iter().chain(&rule.requires) {
            for key in std::iter::once(c.key).chain(match c.test {
                Test::CmpFact(_, other) => Some(other),
                _ => None,
            }) {
                if self.table.spec(key).is_none() {
                    return Err(RuleError::UnknownKey { rule: rule.id.clone(), key: key.0 });
                }
            }
        }
        let mut classes = Vec::with_capacity(rule.criteria.len());
        for c in &rule.criteria {
            let spec = self.table.spec(c.key).ok_or(RuleError::UnknownKey { rule: rule.id.clone(), key: c.key.0 })?;
            classes.push(rule::criterion_class(c, spec));
        }
        let mut paired: SmallVec<[(u8, Criterion); 6]> = classes.into_iter().zip(rule.criteria.drain(..)).collect();
        paired.sort_by_key(|(class, _)| *class);
        rule.criteria = paired.into_iter().map(|(_, c)| c).collect();
        rule.specificity = rule.criteria.iter().map(|c| u32::from(c.weight)).sum();
        if let Some(&i) = self.ids.get(&rule.id) {
            rule.order = self.rules[i].order;
            self.replaced.push(rule.id.clone());
            self.rules[i] = rule;
        } else {
            rule.order = u32::try_from(self.rules.len()).unwrap_or(u32::MAX);
            self.ids.insert(rule.id.clone(), self.rules.len());
            self.rules.push(rule);
        }
        Ok(())
    }

    /// Ids a later insert replaced (load log).
    pub fn replaced(&self) -> &[RecordId] {
        &self.replaced
    }

    /// Rules with a per-fact `once` on a concept queried without `event.fact` (neither recall nor
    /// `chat.gossip`): they never match (load warning).
    pub fn fact_once_elsewhere(&self) -> &[RecordId] {
        &self.fact_once_elsewhere
    }

    /// A recall rule must declare its voice; `saw` and `heard` gain the hops criterion
    /// (`speaker.knows.<kind>.hops == 0` / `>= 1`, dialogue-recall.md "Honest voice").
    fn recall_voice(&mut self, rule: &mut Rule) -> Result<(), RuleError> {
        let Concept::Named(id) = &rule.concept else { return Ok(()) };
        let Some(kind) = crate::recall::recall_kind(id.as_str()) else { return Ok(()) };
        let test = match rule.voice {
            None => return Err(RuleError::RecallVoice { rule: rule.id.clone() }),
            Some(crate::recall::RecallVoice::Any) => return Ok(()),
            Some(crate::recall::RecallVoice::Saw) => Test::Cmp(CmpOp::Eq, 0.0),
            Some(crate::recall::RecallVoice::Heard) => Test::Cmp(CmpOp::Ge, 1.0),
        };
        let key = self.table.intern(&format!("speaker.knows.{kind}.hops"), &NoResolver)?;
        rule.criteria.push(Criterion::new(key, test));
        Ok(())
    }

    pub fn build(self) -> RuleDb {
        let mut buckets: HashMap<Concept, Bucket> = HashMap::new();
        for (i, r) in self.rules.iter().enumerate() {
            let idx = RuleIdx(u32::try_from(i).unwrap_or(u32::MAX));
            let bucket = buckets.entry(r.concept.clone()).or_default();
            match speaker_id_test(r, &self.table) {
                Some(id) => bucket.by_speaker.entry(id).or_default().push(idx),
                None => bucket.general.push(idx),
            }
        }
        let rank = |i: &RuleIdx| {
            let r = &self.rules[i.0 as usize];
            (std::cmp::Reverse(r.priority), std::cmp::Reverse(r.specificity), r.order)
        };
        for b in buckets.values_mut() {
            b.general.sort_by_key(rank);
            for list in b.by_speaker.values_mut() {
                list.sort_by_key(rank);
            }
        }
        let heard = heard_reads(&self.rules, &self.table);
        RuleDb { table: self.table, rules: self.rules, buckets, heard }
    }
}

/// Rule ids some criterion reads as `memory.player.heard.<rule id>` (overhearing: only these
/// lines, and those that teach, are remembered when heard; dialogue-exchanges.md).
fn heard_reads(rules: &[Rule], table: &FactTable) -> HashSet<RecordId> {
    let mut heard = HashSet::new();
    for c in rules.iter().flat_map(|r| r.criteria.iter().chain(&r.requires)) {
        let other = match c.test {
            Test::CmpFact(_, other) => Some(other),
            _ => None,
        };
        for key in std::iter::once(c.key).chain(other) {
            if let Some(FactSpec::Memory { scope: MemScopeKind::Player, name }) = table.spec(key)
                && let Some(rule) = table.sym_text(*name).strip_prefix(HEARD_PREFIX)
            {
                heard.insert(RecordId::new(rule));
            }
        }
    }
    heard
}

/// The speaker id a rule requires (a non-soft `speaker.id is X`), for the speaker sub-bucket.
fn speaker_id_test(r: &Rule, table: &FactTable) -> Option<RecordId> {
    r.criteria.iter().find_map(|c| match (&c.test, table.spec(c.key)) {
        (Test::Is(id), Some(FactSpec::Speaker(p))) if !c.soft && p.head == sym::ID && p.arg.is_none() => Some(id.clone()),
        _ => None,
    })
}

/// The built database. Read-only during play.
#[derive(Debug)]
pub struct RuleDb {
    table: FactTable,
    rules: Vec<Rule>,
    buckets: HashMap<Concept, Bucket>,
    /// Rules read as `memory.player.heard.<id>` ([`RuleDb::heard_read`]).
    heard: HashSet<RecordId>,
}

/// Per-query memo of fact reads: 16 inline slots, then a map.
#[derive(Default)]
struct QueryMemo {
    inline: SmallVec<[(FactKey, FactValue); 16]>,
    spill: HashMap<FactKey, FactValue>,
}

impl QueryMemo {
    fn get_or(&mut self, key: FactKey, read: impl FnOnce() -> FactValue) -> FactValue {
        if let Some((_, v)) = self.inline.iter().find(|(k, _)| *k == key) {
            return v.clone();
        }
        if let Some(v) = self.spill.get(&key) {
            return v.clone();
        }
        let v = read();
        if self.inline.len() < self.inline.inline_size() {
            self.inline.push((key, v.clone()));
        } else {
            self.spill.insert(key, v.clone());
        }
        v
    }
}

/// How a rule fared against a query.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Eval {
    Pass,
    Fail,
    /// Every non-soft criterion passed, a soft one failed.
    NearMiss,
}

impl RuleDb {
    pub fn table(&self) -> &FactTable {
        &self.table
    }

    pub fn rule(&self, i: RuleIdx) -> &Rule {
        &self.rules[i.0 as usize]
    }

    /// Whether some criterion reads `memory.player.heard.<rule>`: a heard line of it is
    /// remembered ([`DialogueMemory::record_heard`]).
    pub fn heard_read(&self, rule: &RecordId) -> bool {
        self.heard.contains(rule)
    }

    /// A plain greeting a recall line may replace (dialogue-recall.md "Order and band variants"):
    /// no effects, check, `then`, replies or options, and no criterion or `requires` on `quest.*`
    /// or `player.crime`. Quest and functional greetings (an arrest) are always shown. The host
    /// also keeps a winner whose response runs an adapter result script.
    pub fn yields_to_recall(&self, i: RuleIdx) -> bool {
        let r = self.rule(i);
        let story = |c: &Criterion| {
            let other = match c.test {
                Test::CmpFact(_, other) => Some(other),
                _ => None,
            };
            std::iter::once(c.key).chain(other).any(|k| match self.table.spec(k) {
                Some(FactSpec::Quest(_)) => true,
                Some(FactSpec::Player(p)) => p.head == sym::CRIME,
                _ => false,
            })
        };
        r.effects.is_empty()
            && r.check.is_none()
            && r.response.then.is_none()
            && r.response.replies.is_none()
            && r.response.options.is_none()
            && !r.criteria.iter().chain(&r.requires).any(story)
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Rules of a concept in rank order, merging the speaker's list into the general one.
    fn walk<'a>(&'a self, query: &Query) -> impl Iterator<Item = RuleIdx> + 'a {
        let bucket = self.buckets.get(&query.concept);
        let general: &[RuleIdx] = bucket.map_or(&[], |b| &b.general);
        let own: &[RuleIdx] = match (bucket, &query.ctx.speaker_base) {
            (Some(b), Some(id)) => b.by_speaker.get(id).map_or(&[], Vec::as_slice),
            _ => &[],
        };
        let (mut at_general, mut at_own) = (0, 0);
        std::iter::from_fn(move || match (general.get(at_general), own.get(at_own)) {
            (Some(&from_general), Some(&from_own)) if self.rank(from_general) <= self.rank(from_own) => {
                at_general += 1;
                Some(from_general)
            }
            (_, Some(&from_own)) => {
                at_own += 1;
                Some(from_own)
            }
            (Some(&from_general), None) => {
                at_general += 1;
                Some(from_general)
            }
            (None, None) => None,
        })
    }

    /// Sort key: priority desc, specificity desc, insertion order asc.
    fn rank(&self, i: RuleIdx) -> (std::cmp::Reverse<i32>, std::cmp::Reverse<u32>, u32) {
        let r = self.rule(i);
        (std::cmp::Reverse(r.priority), std::cmp::Reverse(r.specificity), r.order)
    }

    /// Selects per [`Query::mode`] ("Selection" 1-4). Pure: same query, facts and memory give the
    /// same picks.
    pub fn select(&self, q: &Query, facts: &dyn Facts, mem: &dyn MemoryView) -> Selection {
        let mut memo = QueryMemo::default();
        let mut near_miss = false;
        match q.mode {
            Mode::Exists => {
                for i in self.walk(q) {
                    match self.eval(i, q, facts, mem, &mut memo) {
                        Eval::Pass => return Selection::Picked(SmallVec::from_elem(self.pick(i, false, q), 1)),
                        Eval::NearMiss => near_miss = true,
                        Eval::Fail => {}
                    }
                }
                Selection::None { near_miss }
            }
            Mode::Best => {
                let mut group: SmallVec<[RuleIdx; 4]> = SmallVec::new();
                let mut tier = None;
                for i in self.walk(q) {
                    let r = self.rule(i);
                    if tier.is_some_and(|t| t != (r.priority, r.specificity)) {
                        break;
                    }
                    match self.eval(i, q, facts, mem, &mut memo) {
                        Eval::Pass => {
                            tier = Some((r.priority, r.specificity));
                            group.push(i);
                        }
                        Eval::NearMiss => near_miss = true,
                        Eval::Fail => {}
                    }
                }
                match group.len() {
                    0 => Selection::None { near_miss },
                    1 => Selection::Picked(SmallVec::from_elem(self.pick(group[0], false, q), 1)),
                    _ => Selection::Picked(SmallVec::from_elem(self.pick(self.tie_break(&group, q, mem), true, q), 1)),
                }
            }
            Mode::Ranked { max } => {
                let mut picks: SmallVec<[Pick; 1]> = SmallVec::new();
                let mut slots: SmallVec<[RecordId; 4]> = SmallVec::new();
                for i in self.walk(q) {
                    if picks.len() >= usize::from(max) {
                        break;
                    }
                    let r = self.rule(i);
                    let slot = r.slot.as_ref().unwrap_or(&r.id);
                    if slots.contains(slot) {
                        continue;
                    }
                    match self.eval(i, q, facts, mem, &mut memo) {
                        Eval::Pass => {
                            slots.push(slot.clone());
                            picks.push(self.pick(i, false, q));
                        }
                        Eval::NearMiss => near_miss = true,
                        Eval::Fail => {}
                    }
                }
                if picks.is_empty() { Selection::None { near_miss } } else { Selection::Picked(picks) }
            }
        }
    }

    fn pick(&self, i: RuleIdx, tie: bool, q: &Query) -> Pick {
        let r = self.rule(i);
        Pick { rule: i, response: r.response.clone(), fire: tie || r.writes_memory(), fact: crate::recall::event_fact(q) }
    }

    /// Least recently fired first (never = oldest), then `seed % k` among the equally old, in
    /// rank order.
    fn tie_break(&self, group: &[RuleIdx], q: &Query, mem: &dyn MemoryView) -> RuleIdx {
        let scope = q.recency_scope();
        let ages: SmallVec<[u64; 4]> =
            group.iter().map(|&i| mem.fired_ago(&self.rule(i).id, scope, q.tick).unwrap_or(u64::MAX)).collect();
        let oldest = ages.iter().max().copied().unwrap_or(u64::MAX);
        let candidates: SmallVec<[RuleIdx; 4]> =
            group.iter().zip(&ages).filter(|(_, a)| **a == oldest).map(|(&i, _)| i).collect();
        #[expect(clippy::cast_possible_truncation, reason = "the remainder is below the group size")]
        let pick = (q.seed() % candidates.len() as u64) as usize;
        candidates[pick]
    }

    fn eval(&self, i: RuleIdx, q: &Query, facts: &dyn Facts, mem: &dyn MemoryView, memo: &mut QueryMemo) -> Eval {
        let r = self.rule(i);
        if let Some(k) = r.once {
            match r.once_mark(crate::recall::event_fact(q)) {
                Some(mark) if !mem.once_spent(&mark, q.scope(k)) => {}
                _ => return Eval::Fail,
            }
        }
        if r.cooldown.is_some_and(|c| mem.cooling(&r.id, q.scope(c.scope), c.ticks, q.tick)) {
            return Eval::Fail;
        }
        for c in &r.criteria {
            if !self.test(c, q, facts, mem, memo).0 {
                return if c.soft { Eval::NearMiss } else { Eval::Fail };
            }
        }
        Eval::Pass
    }

    /// One criterion: whether it holds, its fact's value and, for [`Test::CmpFact`], the other's.
    fn test(
        &self,
        c: &Criterion,
        q: &Query,
        facts: &dyn Facts,
        mem: &dyn MemoryView,
        memo: &mut QueryMemo,
    ) -> (bool, FactValue, Option<FactValue>) {
        let value = self.read(c.key, q, facts, mem, memo);
        let other = match c.test {
            Test::CmpFact(_, other) => Some(self.read(other, q, facts, mem, memo)),
            _ => None,
        };
        (holds(c, &value, other.as_ref()), value, other)
    }

    /// The criteria of `criteria` that fail for `q`, with what they need and what was read (an
    /// option's `requires`, dialogue-checks.md "Gates"). Pure, like [`RuleDb::select`].
    pub fn failing(&self, criteria: &[Criterion], q: &Query, facts: &dyn Facts, mem: &dyn MemoryView) -> SmallVec<[Req; 2]> {
        let mut memo = QueryMemo::default();
        criteria
            .iter()
            .filter_map(|c| {
                let (ok, have, other) = self.test(c, q, facts, mem, &mut memo);
                (!ok).then(|| Req { key: c.key, test: c.test.clone(), have, other })
            })
            .collect()
    }

    /// One fact for `q`, read as criteria read it (`event.*` from the query, `memory.*` from
    /// `mem`, the rest from `facts`): a check's stat and its retry facts (dialogue-checks.md).
    pub fn read_fact(&self, key: FactKey, q: &Query, facts: &dyn Facts, mem: &dyn MemoryView) -> FactValue {
        self.read(key, q, facts, mem, &mut QueryMemo::default())
    }

    fn read(&self, key: FactKey, q: &Query, facts: &dyn Facts, mem: &dyn MemoryView, memo: &mut QueryMemo) -> FactValue {
        let Some(spec) = self.table.spec(key) else { return FactValue::Missing };
        match spec {
            FactSpec::Event(_) => q.event.iter().find(|(k, _)| *k == key).map_or(FactValue::Missing, |(_, v)| v.clone()),
            FactSpec::Memory { scope, name } => {
                if *scope == MemScopeKind::Speaker && q.ctx.speaker.is_none() {
                    return FactValue::Missing;
                }
                mem.fact(q.scope(*scope), self.table.sym_text(*name), q.tick)
            }
            FactSpec::Speaker(p) if p.head == sym::KNOWS => memo.get_or(key, || {
                crate::recall::KnowsKey::parse(p, &self.table)
                    .map_or(FactValue::Missing, |k| facts.knows(&q.ctx, &k, crate::recall::event_fact(q)))
            }),
            _ => memo.get_or(key, || facts.get(&q.ctx, key, spec)),
        }
    }
}

/// Whether a criterion holds for `value` (and, for [`Test::CmpFact`], the `other` fact's value).
fn holds(c: &Criterion, value: &FactValue, other: Option<&FactValue>) -> bool {
    let missing = || c.on_missing == MissingIs::Pass;
    match (&c.test, value) {
        (Test::Present, v) => *v != FactValue::Missing,
        (Test::Absent, v) => *v == FactValue::Missing,
        (_, FactValue::Missing) => missing(),
        (Test::CmpFact(op, _), v) => match other {
            None | Some(FactValue::Missing) => missing(),
            Some(o) => v.number().zip(o.number()).is_some_and(|(a, b)| op.holds(a, b)),
        },
        (Test::Cmp(op, b), v) => v.number().is_some_and(|a| op.holds(a, *b)),
        (Test::Is(id), FactValue::Id(v)) => v == id,
        (Test::IsNot(id), FactValue::Id(v)) => v != id,
        (Test::Is(_), _) => false,
        (Test::IsNot(_), _) => true,
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_condition;
#[cfg(test)]
mod tests_memory;
