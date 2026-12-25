//! Morrowind INFO filters compiled onto the framework rule database (rpg-adapter.md "Rule
//! compilation (DQ-24) and Voice barks (DQ-25)"; dialogue-rules.md). Every INFO becomes one rule
//! in its own priority tier, in `OpenMW` INFO order, so the first passing INFO wins as in
//! `Filter::list(.., searchAll = false)`; criteria follow `OpenMW` `apps/openmw/mwdialogue/
//! filter.cpp` at 4e718b50 (`testActor` :83, `testPlayer` :166, `testSelectStructs` :209,
//! `testDisposition` :218) with the disposition test soft, so a pick that failed only on it is a
//! near miss (Info Refusal). [`MwFacts`] answers the keys from the same [`MwView`] calls
//! [`crate::MwDialogueRules`] makes, which stays the equivalence oracle (DQ-24a).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use sf_records::RecordId;
use sf_rpg::checks::CheckDb;
use sf_rpg::rules::{
    CmpOp, Concept, Criterion, FactKey, FactPath, FactResolver, FactSpec, FactValue, Facts, KeyError, LineRef, MemoryView,
    MissingIs, Mode, NoMemory, NoResolver, PRIORITY_CONTENT, Query, QueryCtx, QuestField, Rule, RuleDb, RuleDbBuilder,
    RuleError, RuleIdx, Selection, Test, event, sym,
};
use sf_rpg::{ConversationCtx, DialogueDb, TopicKind};
use tes3::esp::{DialogueInfo, Filter, FilterComparison, FilterFunction, FilterType, FilterValue, Sex};

use crate::barter::SERVICE_REFUSAL_TOPIC;
use crate::checks::{DialoguePack, unknown_stats};
use crate::db::INFO_REFUSAL;
use crate::filter::{ActorFacts, MwView, starts_with_ci};
use crate::stats::stat_function;

/// Voice DIAL id -> bark concept (rpg-adapter.md "Voice barks").
pub const VOICE_CONCEPTS: [(&str, &str); 8] = [
    ("hello", "bark.greet"),
    ("idle", "bark.idle"),
    ("attack", "bark.attack"),
    ("hit", "bark.hit"),
    ("flee", "bark.flee"),
    ("thief", "bark.thief"),
    ("intruder", "bark.intruder"),
    ("alarm", "bark.alarm"),
];

/// The service-refusal search (inverted disposition), `event.choice` = the service type.
pub const SERVICE_REFUSAL_CONCEPT: &str = "mw.service_refusal";

/// The bark concept of a Voice topic (`mw.voice.<id>` for one Morrowind never shipped).
pub fn voice_concept(topic: &str) -> RecordId {
    VOICE_CONCEPTS
        .iter()
        .find(|(t, _)| t.eq_ignore_ascii_case(topic))
        .map_or_else(|| RecordId::from(format!("mw.voice.{}", topic.to_ascii_lowercase())), |(_, c)| RecordId::new(c))
}

/// An adapter (`mw.*`) key: the checks with no framework namespace, and fallbacks for ids the
/// dotted key form cannot carry (a `.` at an end or doubled).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MwKey {
    /// The player's rank in the speaker's faction (INFO player rank without a faction).
    PcRankSpeakerFaction,
    /// The player's cell name starts with (INFO cell; `OpenMW` `testPlayer`).
    PlayerCellPrefix(String),
    /// The speaker's cell name starts with (`NotCell`).
    SpeakerCellPrefix(String),
    Function(FilterFunction),
    Global(RecordId),
    Local(RecordId),
    Journal(RecordId),
    Item(RecordId),
    Dead(RecordId),
    PlayerFactionRank(RecordId),
}

/// Interns `mw.*` key texts while compiling.
#[derive(Default)]
struct KeyResolver {
    keys: RefCell<Vec<MwKey>>,
    by_text: RefCell<HashMap<String, u32>>,
}

impl KeyResolver {
    fn register(&self, text: &str, key: MwKey) {
        let mut by_text = self.by_text.borrow_mut();
        if !by_text.contains_key(text) {
            let mut keys = self.keys.borrow_mut();
            by_text.insert(text.to_owned(), u32::try_from(keys.len()).unwrap_or(u32::MAX));
            keys.push(key);
        }
    }
}

impl FactResolver for KeyResolver {
    fn resolve(&self, text: &str) -> Option<u32> {
        self.by_text.borrow().get(text).copied()
    }
}

/// Load counts (the equivalence test prints them).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompileStats {
    pub rules: usize,
    pub criteria: usize,
    /// Keys that fell back to a raw `mw.raw.<n>` key.
    pub raw_keys: usize,
}

/// The compiled rules and the `mw.*` keys they use. Built once at load with the `MwDialogue`.
#[derive(Debug)]
pub struct MwRules {
    pub db: RuleDb,
    keys: Vec<MwKey>,
    conversation: HashSet<RecordId>,
    pub stats: CompileStats,
    /// The pack's check records (DQ-42b), keys in `db`'s table.
    pub checks: CheckDb,
    /// Pack rules by id (an INFO's rule is never looked up by id).
    pack: HashMap<RecordId, RuleIdx>,
    /// Pack lines whose rule offers an option set, by response id ([`MwRules::line_options`]).
    option_lines: HashMap<RecordId, RuleIdx>,
}

struct Compiler {
    b: RuleDbBuilder,
    resolver: KeyResolver,
    stats: CompileStats,
}

impl Compiler {
    fn finish(self, conversation: HashSet<RecordId>, checks: CheckDb, pack: &HashSet<RecordId>) -> MwRules {
        let keys = self.resolver.keys.borrow().clone();
        let db = self.b.build();
        let mut by_id = HashMap::new();
        let mut option_lines = HashMap::new();
        for i in 0..u32::try_from(db.len()).unwrap_or(u32::MAX) {
            let idx = RuleIdx(i);
            let rule = db.rule(idx);
            if !pack.contains(&rule.id) {
                continue;
            }
            by_id.insert(rule.id.clone(), idx);
            if let (Some(line), Some(_)) = (&rule.response.line, &rule.response.options) {
                option_lines.insert(line.response.clone(), idx);
            }
        }
        MwRules { db, keys, conversation, stats: self.stats, checks, pack: by_id, option_lines }
    }

    /// A framework key, or a raw `mw.*` key when the text does not parse.
    fn key(&mut self, text: &str, fallback: MwKey) -> FactKey {
        if let Ok(k) = self.b.table().intern(text, &self.resolver) {
            return k;
        }
        self.raw(fallback)
    }

    /// A framework key whose text always parses (`speaker.id`, `speaker.race`, ...).
    fn fixed(&mut self, text: &str) -> FactKey {
        // Infallible for these texts; an unknown key would make `insert` refuse the rule.
        self.b.table().intern(text, &NoResolver).unwrap_or(FactKey(u32::MAX))
    }

    /// An adapter key under its readable text, else a raw one.
    fn mw(&mut self, text: &str, key: MwKey) -> FactKey {
        let lower = text.to_ascii_lowercase();
        self.resolver.register(&lower, key.clone());
        match self.b.table().intern(&lower, &self.resolver) {
            Ok(k) => k,
            Err(_) => self.raw(key),
        }
    }

    fn raw(&mut self, key: MwKey) -> FactKey {
        self.stats.raw_keys += 1;
        let text = format!("mw.raw.{}", self.resolver.keys.borrow().len());
        self.resolver.register(&text, key);
        // Infallible: the raw text is a well-formed `mw.*` key the resolver now knows.
        self.b.table().intern(&text, &self.resolver).unwrap_or(FactKey(u32::MAX))
    }

    fn crit(key: FactKey, test: Test, on_missing: MissingIs) -> Criterion {
        Criterion { on_missing, ..Criterion::new(key, test) }
    }

    /// The actor, player and select checks of one INFO, in `OpenMW`'s order.
    fn static_criteria(&mut self, info: &DialogueInfo) -> Vec<Criterion> {
        let mut out = Vec::new();
        let id = |s: &str| RecordId::new(s);
        // testActor: a named speaker, else NPCs only (creatures fail INFOs that don't name them).
        if info.speaker_id.is_empty() {
            let k = self.fixed("speaker.npc");
            out.push(Self::crit(k, Test::Cmp(CmpOp::Eq, 1.0), MissingIs::Fail));
        } else {
            let k = self.fixed("speaker.id");
            out.push(Self::crit(k, Test::Is(id(&info.speaker_id)), MissingIs::Fail));
        }
        for (field, text) in [(&info.speaker_race, "speaker.race"), (&info.speaker_class, "speaker.class"), (&info.speaker_faction, "speaker.faction")] {
            if !field.is_empty() {
                let k = self.fixed(text);
                out.push(Self::crit(k, Test::Is(id(field)), MissingIs::Pass));
            }
        }
        if info.data.speaker_rank != -1 {
            let k = self.fixed("speaker.rank");
            out.push(Self::crit(k, Test::Cmp(CmpOp::Ge, f64::from(info.data.speaker_rank)), MissingIs::Pass));
        }
        match info.data.speaker_sex {
            Sex::Any => {}
            sex => {
                let k = self.fixed("speaker.female");
                out.push(Self::crit(k, Test::Cmp(CmpOp::Eq, if sex == Sex::Female { 1.0 } else { 0.0 }), MissingIs::Pass));
            }
        }
        // testPlayer.
        let required = f64::from(info.data.player_rank);
        if !info.player_faction.is_empty() {
            let f = id(&info.player_faction);
            let k = self.key(&format!("player.faction.{f}.rank"), MwKey::PlayerFactionRank(f));
            out.push(Self::crit(k, Test::Cmp(CmpOp::Ge, required), MissingIs::Fail));
        } else if info.data.player_rank != -1 {
            let k = self.mw("mw.pc_rank_speaker_faction", MwKey::PcRankSpeakerFaction);
            out.push(Self::crit(k, Test::Cmp(CmpOp::Ge, required), MissingIs::Fail));
        }
        if !info.speaker_cell.is_empty() {
            let s = info.speaker_cell.to_ascii_lowercase();
            let k = self.mw(&format!("mw.player_cell_prefix.{s}"), MwKey::PlayerCellPrefix(s));
            out.push(Self::crit(k, Test::Cmp(CmpOp::Eq, 1.0), MissingIs::Fail));
        }
        // testSelectStructs.
        for f in &info.filters {
            if let Some(c) = self.select(f) {
                out.push(c);
            }
        }
        out
    }

    /// `OpenMW` `testSelectStruct`. Inverted kinds (`Not*`) ignore the comparison.
    fn select(&mut self, f: &Filter) -> Option<Criterion> {
        let id = RecordId::new(&f.id);
        let cmp = Test::Cmp(cmp_op(f.comparison), literal(f.value));
        Some(match f.filter_type {
            FilterType::None => return None,
            FilterType::NotId => Self::crit(self.fixed("speaker.id"), Test::IsNot(id), MissingIs::Pass),
            FilterType::NotFaction => Self::crit(self.fixed("speaker.faction"), Test::IsNot(id), MissingIs::Pass),
            FilterType::NotClass => Self::crit(self.fixed("speaker.class"), Test::IsNot(id), MissingIs::Pass),
            FilterType::NotRace => Self::crit(self.fixed("speaker.race"), Test::IsNot(id), MissingIs::Pass),
            FilterType::NotCell => {
                let s = f.id.to_ascii_lowercase();
                let k = self.mw(&format!("mw.speaker_cell_prefix.{s}"), MwKey::SpeakerCellPrefix(s));
                Self::crit(k, Test::Cmp(CmpOp::Eq, 0.0), MissingIs::Fail)
            }
            FilterType::NotLocal => Self::crit(self.key(&format!("speaker.var.{id}"), MwKey::Local(id)), Test::Absent, MissingIs::Fail),
            FilterType::Local => Self::crit(self.key(&format!("speaker.var.{id}"), MwKey::Local(id)), cmp, MissingIs::Fail),
            // A missing global is ignored (OpenMW).
            FilterType::Global => Self::crit(self.key(&format!("world.var.{id}"), MwKey::Global(id)), cmp, MissingIs::Pass),
            FilterType::Journal => Self::crit(self.key(&format!("quest.{id}.stage"), MwKey::Journal(id)), cmp, MissingIs::Fail),
            FilterType::Item => Self::crit(self.key(&format!("player.item.{id}"), MwKey::Item(id)), cmp, MissingIs::Fail),
            FilterType::Dead => Self::crit(self.key(&format!("world.dead.{id}"), MwKey::Dead(id)), cmp, MissingIs::Fail),
            // Outside a choice every `Choice` condition fails (`mChoice == -1`).
            FilterType::Function if f.function == FilterFunction::Choice => Self::crit(event::CHOICE, cmp, MissingIs::Fail),
            FilterType::Function => {
                let name = format!("{:?}", f.function).to_ascii_lowercase();
                Self::crit(self.mw(&format!("mw.fn.{name}"), MwKey::Function(f.function)), cmp, MissingIs::Fail)
            }
        })
    }

    fn insert(&mut self, id: RecordId, concept: Concept, priority: i32, line: LineRef, criteria: Vec<Criterion>) {
        let mut rule = Rule::new(id, concept);
        rule.priority = priority;
        rule.response.line = Some(line);
        self.stats.criteria += criteria.len();
        rule.criteria = criteria.into_iter().collect();
        // Infallible: every key above was interned in this builder's table.
        if self.b.insert(rule).is_ok() {
            self.stats.rules += 1;
        }
    }

    fn disposition(&mut self) -> FactKey {
        self.fixed("speaker.disposition")
    }

    /// One topic's INFOs from `first` priority down.
    fn topic(&mut self, topic: &RecordId, concept: &Concept, responses: &[RecordId], infos: &HashMap<RecordId, DialogueInfo>, first: i32) -> i32 {
        let mut priority = first;
        for response in responses {
            let Some(info) = infos.get(response) else { continue };
            let mut criteria = self.static_criteria(info);
            // testDisposition, soft (the near miss): creatures pass.
            let k = self.disposition();
            criteria.push(Criterion { soft: true, ..Self::crit(k, Test::Cmp(CmpOp::Ge, f64::from(info.data.disposition)), MissingIs::Pass) });
            let line = LineRef { topic: topic.clone(), response: response.clone() };
            self.insert(response.clone(), concept.clone(), priority, line, criteria);
            priority -= 1;
        }
        priority
    }
}

fn cmp_op(c: FilterComparison) -> CmpOp {
    match c {
        FilterComparison::Equal => CmpOp::Eq,
        FilterComparison::NotEqual => CmpOp::Ne,
        FilterComparison::Greater => CmpOp::Gt,
        FilterComparison::GreaterEqual => CmpOp::Ge,
        FilterComparison::Less => CmpOp::Lt,
        FilterComparison::LessEqual => CmpOp::Le,
    }
}

fn literal(v: FilterValue) -> f64 {
    match v {
        FilterValue::Integer(i) => f64::from(i),
        FilterValue::Float(f) => f64::from(f),
    }
}

/// A pack rule (`sf.dialogue.rule`) the compile refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PackRuleError {
    #[error("pack rule {id}: {error}")]
    Rule { id: RecordId, error: RuleError },
    #[error("pack check {id}: {error}")]
    Check { id: RecordId, error: KeyError },
    /// `player.stat.<id>` names no attribute or skill.
    #[error("pack {id}: `{key}` names no attribute or skill")]
    UnknownStat { id: RecordId, key: String },
}

impl MwRules {
    /// Compiles every topic of `db` (INFOs from `infos`, in the order `db` holds them).
    pub fn compile(db: &DialogueDb, infos: &HashMap<RecordId, DialogueInfo>) -> Self {
        let (c, conversation) = Self::infos(db, infos);
        c.finish(conversation, CheckDb::new(), &HashSet::new())
    }

    /// [`Self::compile`] plus a pack's own rules and checks beside the INFOs (quick replies,
    /// DQ-39c: `replies.<concept>` attachers, `reply.<set>` options, outcome lines; option sets
    /// and checks, DQ-42b), their seconds in ticks at the host's `tick_hz`. One build: the DB is
    /// immutable once built. A `player.stat.<id>` naming no attribute or skill is refused.
    pub fn compile_with(
        db: &DialogueDb,
        infos: &HashMap<RecordId, DialogueInfo>,
        pack: &DialoguePack,
        tick_hz: f32,
    ) -> Result<Self, PackRuleError> {
        if let Some((id, key)) = unknown_stats(pack).into_iter().next() {
            return Err(PackRuleError::UnknownStat { id, key });
        }
        let (mut c, conversation) = Self::infos(db, infos);
        for def in &pack.rules {
            c.b.insert_def(def, &c.resolver, tick_hz).map_err(|error| PackRuleError::Rule { id: def.id.clone(), error })?;
        }
        let mut checks = CheckDb::new();
        for def in &pack.checks {
            checks
                .insert_def(def, c.b.table(), &c.resolver)
                .map_err(|error| PackRuleError::Check { id: def.id.clone(), error })?;
        }
        let ids = pack.rules.iter().map(|r| r.id.clone()).collect();
        Ok(c.finish(conversation, checks, &ids))
    }

    /// A pack rule by id (the effects of a picked quick reply, DQ-39c).
    pub fn pack_rule(&self, id: &RecordId) -> Option<RuleIdx> {
        self.pack.get(id).copied()
    }

    /// The rule that said a pack line and names its option set (an option's answer leading to
    /// more options; dialogue-checks.md "Gates": the line's own `Response.options` first).
    pub fn line_options(&self, response: &RecordId) -> Option<RuleIdx> {
        self.option_lines.get(response).copied()
    }

    /// Every INFO compiled into a builder not yet built.
    fn infos(db: &DialogueDb, infos: &HashMap<RecordId, DialogueInfo>) -> (Compiler, HashSet<RecordId>) {
        let mut c = Compiler { b: RuleDbBuilder::new(), resolver: KeyResolver::default(), stats: CompileStats::default() };
        let mut conversation = HashSet::new();
        // Greetings: one concept, the index running across `greeting 0..9` in order
        // (`select_greeting`'s `find_map`).
        let mut greeting = PRIORITY_CONTENT;
        for g in db.greetings() {
            if let Some(entry) = db.topic(g) {
                greeting = c.topic(g, &Concept::Greeting, &entry.responses, infos, greeting);
            }
        }
        for (id, entry) in db.topics() {
            let concept = match entry.kind {
                TopicKind::Greeting => continue,
                TopicKind::Conversation => {
                    conversation.insert(id.clone());
                    Concept::Topic(id.clone())
                }
                TopicKind::Service => Concept::Topic(id.clone()),
                TopicKind::Bark => Concept::Named(voice_concept(id.as_str())),
            };
            c.topic(id, &concept, &entry.responses, infos, PRIORITY_CONTENT);
            if id.as_str() == SERVICE_REFUSAL_TOPIC {
                c.service_refusals(id, &entry.responses, infos);
            }
        }
        (c, conversation)
    }

    pub fn key(&self, i: u32) -> Option<&MwKey> {
        self.keys.get(i as usize)
    }

    fn best(&self, concept: Concept, ctx: &ConversationCtx, facts: &dyn Facts, mem: &dyn MemoryView) -> Selection {
        let mut q = Query::new(concept, QueryCtx::from(ctx), sf_rpg::rules::DialogueTick(0)).mode(Mode::Best);
        if let Some(choice) = ctx.choice {
            q = q.with(event::CHOICE, FactValue::Int(i64::from(choice)));
        }
        self.db.select(&q, facts, mem)
    }

    fn line(&self, s: &Selection) -> Option<(RecordId, RecordId)> {
        let i = s.first()?;
        self.db.rule(i).response.line.as_ref().map(|l| (l.topic.clone(), l.response.clone()))
    }

    /// A topic's line, with `OpenMW`'s Info Refusal when a Conversation topic failed only on
    /// disposition (`DialogueDb::select` + `MwDialogueRules::fallback`).
    pub fn topic(&self, ctx: &ConversationCtx, topic: &RecordId, facts: &dyn Facts) -> Option<(RecordId, RecordId)> {
        match self.topic_pick(ctx, topic, facts) {
            Ok(line) => Some(line),
            Err(near_miss) => self.info_refusal(ctx, topic, near_miss, facts),
        }
    }

    /// A topic's own line (`DialogueDb::select`), or whether its best INFO failed only on
    /// disposition (`Err(true)`: a near miss).
    pub fn topic_pick(&self, ctx: &ConversationCtx, topic: &RecordId, facts: &dyn Facts) -> Result<(RecordId, RecordId), bool> {
        let s = self.best(Concept::Topic(topic.clone()), ctx, facts, &NoMemory);
        self.line(&s).ok_or(matches!(s, Selection::None { near_miss: true }))
    }

    /// The Info Refusal line after a near miss on a Conversation topic (`MwDialogueRules::
    /// fallback`; none for other kinds, `OpenMW` `startDialogue` :175).
    pub fn info_refusal(
        &self,
        ctx: &ConversationCtx,
        topic: &RecordId,
        near_miss: bool,
        facts: &dyn Facts,
    ) -> Option<(RecordId, RecordId)> {
        if !near_miss || !self.conversation.contains(topic) {
            return None;
        }
        self.line(&self.best(Concept::Topic(RecordId::new(INFO_REFUSAL)), ctx, facts, &NoMemory))
    }

    /// The greeting (`DialogueDb::select_greeting`): no Info Refusal.
    pub fn greeting(&self, ctx: &ConversationCtx, facts: &dyn Facts) -> Option<(RecordId, RecordId)> {
        self.line(&self.best(Concept::Greeting, ctx, facts, &NoMemory))
    }

    /// A Voice topic's line (no Info Refusal).
    pub fn voice(&self, ctx: &ConversationCtx, topic: &str, facts: &dyn Facts) -> Option<(RecordId, RecordId)> {
        self.line(&self.best(Concept::Named(voice_concept(topic)), ctx, facts, &NoMemory))
    }

    /// `MwDialogueRules::service_refusal`: `ctx.choice` is the service type.
    pub fn service_refusal(&self, ctx: &ConversationCtx, facts: &dyn Facts) -> Option<RecordId> {
        self.line(&self.best(Concept::Named(RecordId::new(SERVICE_REFUSAL_CONCEPT)), ctx, facts, &NoMemory)).map(|(_, r)| r)
    }
}

impl Compiler {
    /// The "Service Refusal" INFOs again, with `OpenMW`'s inverted disposition test (hard):
    /// an NPC passes below the INFO's disposition, a 0 always passes, creatures pass.
    fn service_refusals(&mut self, topic: &RecordId, responses: &[RecordId], infos: &HashMap<RecordId, DialogueInfo>) {
        let concept = Concept::Named(RecordId::new(SERVICE_REFUSAL_CONCEPT));
        let mut priority = PRIORITY_CONTENT;
        for response in responses {
            let Some(info) = infos.get(response) else { continue };
            let mut criteria = self.static_criteria(info);
            if info.data.disposition != 0 {
                let k = self.disposition();
                criteria.push(Self::crit(k, Test::Cmp(CmpOp::Lt, f64::from(info.data.disposition)), MissingIs::Pass));
            }
            let id = RecordId::from(format!("{response}\u{1f}refused"));
            self.insert(id, concept.clone(), priority, LineRef { topic: topic.clone(), response: response.clone() }, criteria);
            priority -= 1;
        }
    }
}

/// [`Facts`] over an [`MwView`]: each key answers from the call [`crate::MwDialogueRules`]
/// makes. Functions the view does not implement read a neutral 0 and are recorded.
pub struct MwFacts<'a> {
    rules: &'a MwRules,
    view: &'a dyn MwView,
    neutral: RefCell<HashSet<FilterFunction>>,
}

impl<'a> MwFacts<'a> {
    pub fn new(rules: &'a MwRules, view: &'a dyn MwView) -> Self {
        Self { rules, view, neutral: RefCell::new(HashSet::new()) }
    }

    /// Filter functions read as a neutral 0 so far (for the host's log).
    pub fn neutral_functions(&self) -> Vec<FilterFunction> {
        self.neutral.borrow().iter().copied().collect()
    }

    fn speaker_fact(&self, s: &ActorFacts, c: &ConversationCtx, p: &FactPath) -> FactValue {
        let id = |v: Option<&RecordId>| FactValue::Id(v.cloned().unwrap_or_else(|| RecordId::new("")));
        // Creatures pass the NPC-only checks: their race, class, faction, rank, sex and
        // disposition read `Missing`.
        let npc_only = |v: FactValue| if s.npc { v } else { FactValue::Missing };
        match p.head {
            h if h == sym::ID => FactValue::Id(s.id.clone()),
            h if h == sym::NPC => FactValue::Int(i64::from(s.npc)),
            h if h == sym::RACE => npc_only(id(s.race.as_ref())),
            h if h == sym::CLASS => npc_only(id(s.class.as_ref())),
            h if h == sym::FACTION => npc_only(id(s.faction.as_ref())),
            // Without a faction every rank test fails (`testActor`).
            h if h == sym::RANK => npc_only(FactValue::Int(if s.faction.is_some() { i64::from(s.rank) } else { i64::from(i32::MIN) })),
            h if h == sym::FEMALE => npc_only(FactValue::Int(i64::from(s.female))),
            h if h == sym::DISPOSITION => npc_only(FactValue::Int(i64::from(self.view.disposition(c)))),
            h if h == sym::VAR => p.arg.as_ref().map_or(FactValue::Missing, |v| self.local(c, v)),
            _ => FactValue::Missing,
        }
    }

    fn local(&self, c: &ConversationCtx, name: &RecordId) -> FactValue {
        self.view.local(c.speaker, name).map_or(FactValue::Missing, FactValue::Float)
    }

    fn global(&self, id: &RecordId) -> FactValue {
        self.view.global(id).map_or(FactValue::Missing, |g| FactValue::Float(g.as_f32()))
    }

    fn item(&self, c: &ConversationCtx, id: &RecordId) -> FactValue {
        FactValue::Int(i64::try_from(self.view.item_count(c.player, id)).unwrap_or(i64::MAX))
    }

    fn rank(&self, c: &ConversationCtx, faction: &RecordId) -> FactValue {
        self.view.player_rank(c.player, faction).map_or(FactValue::Missing, |r| FactValue::Int(i64::from(r)))
    }

    fn mw(&self, s: &ActorFacts, c: &ConversationCtx, key: &MwKey) -> FactValue {
        match key {
            MwKey::PcRankSpeakerFaction => s.faction.as_ref().map_or(FactValue::Missing, |f| self.rank(c, f)),
            MwKey::PlayerCellPrefix(p) => {
                let cell = self.view.player(c.player).map_or("", |a| a.cell.as_str());
                FactValue::Int(i64::from(starts_with_ci(cell, p)))
            }
            MwKey::SpeakerCellPrefix(p) => FactValue::Int(i64::from(starts_with_ci(&s.cell, p))),
            MwKey::Function(f) => FactValue::Float(self.view.function(c, *f).unwrap_or_else(|| {
                self.neutral.borrow_mut().insert(*f);
                0.0
            })),
            MwKey::Global(id) => self.global(id),
            MwKey::Local(id) => self.local(c, id),
            MwKey::Journal(id) => FactValue::Int(i64::from(self.view.quest_stage(id))),
            MwKey::Item(id) => self.item(c, id),
            MwKey::Dead(id) => FactValue::Int(i64::from(self.view.dead_count(id))),
            MwKey::PlayerFactionRank(f) => self.rank(c, f),
        }
    }
}

impl Facts for MwFacts<'_> {
    fn get(&self, ctx: &QueryCtx, _key: FactKey, spec: &FactSpec) -> FactValue {
        let (Some(speaker), Some(base)) = (ctx.speaker, ctx.speaker_base.clone()) else { return FactValue::Missing };
        let conv = ConversationCtx { player: ctx.player, speaker, speaker_base: base, choice: None };
        let Some(who) = self.view.speaker(&conv) else { return FactValue::Missing };
        match spec {
            FactSpec::Speaker(path) => self.speaker_fact(who, &conv, path),
            FactSpec::Player(path) => match (path.head, &path.arg, path.tail) {
                (head, Some(item), None) if head == sym::ITEM => self.item(&conv, item),
                // `player.stat.<id>`: the `Pc<Attribute>` / `Pc<Skill>` filter function (DQ-42b).
                (head, Some(stat), None) if head == sym::STAT => stat_function(stat.as_str())
                    .map_or(FactValue::Missing, |f| self.mw(who, &conv, &MwKey::Function(f))),
                (head, Some(faction), Some(tail)) if head == sym::FACTION && tail == sym::RANK => self.rank(&conv, faction),
                // `player.look.<field>`: the host's worn items over `MwLookRules` (DQ-43b).
                (head, _, _) if head == sym::LOOK => self.view.look(conv.player, path),
                _ => FactValue::Missing,
            },
            FactSpec::World(path) => match (path.head, &path.arg) {
                (head, Some(var)) if head == sym::VAR => self.global(var),
                (head, Some(base)) if head == sym::DEAD => FactValue::Int(i64::from(self.view.dead_count(base))),
                _ => self.view.outside().and_then(|o| o.fact(path)).unwrap_or_default(),
            },
            FactSpec::Quest(quest) if quest.field == QuestField::Stage => {
                FactValue::Int(i64::from(self.view.quest_stage(&quest.quest)))
            }
            FactSpec::Ext(index) => self.rules.key(*index).map_or(FactValue::Missing, |key| self.mw(who, &conv, key)),
            _ => FactValue::Missing,
        }
    }
}
