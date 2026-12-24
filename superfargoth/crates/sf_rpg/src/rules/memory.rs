//! `DialogueMemory`: once marks, last-fired stamps (recency and cooldown) and `memory.*` facts
//! (dialogue-rules.md "Memory, once, cooldown, writes"; Valve response groups `speakonce`,
//! `respeakdelay`, `applycontext`). Host world state, saved as `sf/dialogue` v1 with ticks as
//! ages so no global tick persists ("Co-op, determinism, saves").

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

use serde::{Deserialize, Serialize};
use sf_records::RecordId;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use super::facts::{FactSpec, FactValue, MemScope, MemScopeKind, QueryCtx};
use super::rule::{WriteOp, secs_to_ticks};
use super::{DialogueTick, MemoryView, RuleDb, RuleIdx, scope_of};
use crate::checks::{CheckMark, check_key};
use crate::ids::{ActorKey, MAX_PLAYERS, PlayerId, PlayerKey};

/// The save section ([`DialogueMemorySave`]); `sf_save_bevy` registers it.
pub const DIALOGUE_SECTION: &str = "sf/dialogue";
/// Schema version of [`DIALOGUE_SECTION`].
pub const DIALOGUE_VERSION: u32 = 1;
/// Player-scope memory name of a heard exchange line: `heard.<rule id>` = 1, no expiry
/// ([`DialogueMemory::record_heard`]); rules read it as `memory.player.heard.<rule id>`.
pub const HEARD_PREFIX: &str = "heard.";

pub const RECENCY_WINDOW_S: Def<f32> = def!(float "dialogue.recency_window_s" = 900.0)
    .range(0.0, 14_400.0)
    .unit(Unit::Seconds)
    .help("How long a fired line counts as recent for the least-recently-used tie-break")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const MAX_ENTRIES: Def<u32> = def!(count "dialogue.memory.max_entries" = 8192)
    .range(256, 65_536)
    .unit(Unit::Count)
    .help("Dialogue memory entries (once marks, stamps, facts) before the oldest stamps are evicted")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const PER_SPEAKER: Def<u32> = def!(count "dialogue.memory.per_speaker" = 16)
    .range(1, 256)
    .unit(Unit::Count)
    .help("Dialogue memory entries one actor may hold before its oldest stamps are evicted")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// A memory scope as saved: players by their persistent key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MemScopeKey {
    World,
    Speaker(ActorKey),
    Player(PlayerKey),
}

/// A `memory.*` fact. Stamps are signed: after a load they may predate the session's tick 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MemFact {
    value: i64,
    expires: Option<i64>,
}

/// Bounds and windows in ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryParams {
    pub recency_window_ticks: u64,
    pub max_entries: u32,
    pub per_speaker: u32,
}

impl MemoryParams {
    /// From the tunables' seconds at the host's fixed rate.
    pub fn new(recency_window_s: f32, max_entries: u32, per_speaker: u32, tick_hz: f32) -> Self {
        let recency_window_ticks = if recency_window_s > 0.0 { u64::from(secs_to_ticks(recency_window_s, tick_hz)) } else { 0 };
        Self { recency_window_ticks, max_entries, per_speaker }
    }

    /// The tunables' defaults at `tick_hz`.
    pub fn defaults(tick_hz: f32) -> Self {
        Self::new(RECENCY_WINDOW_S.default_value(), MAX_ENTRIES.default_value(), PER_SPEAKER.default_value(), tick_hz)
    }
}

/// A rule fired: the caller of [`RuleDb::select`] reports picks whose [`super::Pick::fire`] is
/// set. Host-only, on its tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleFired {
    pub rule: RuleIdx,
    pub ctx: QueryCtx,
    pub tick: DialogueTick,
    /// The pick's `event.fact` ([`super::Pick::fact`]): a per-fact `once` marks it.
    pub fact: Option<crate::recall::FactRef>,
}

/// What a fire changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryChanged {
    pub rule: Option<RecordId>,
    /// `memory.*` keys written, in order.
    pub keys: Vec<String>,
    /// Stamps and expired facts dropped to stay under the caps.
    pub evicted: u32,
    /// A cap is exceeded by once marks and live facts alone (they are never evicted): log it.
    pub capped: bool,
}

/// The host's dialogue memory (a `Resource` behind the `bevy` feature).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct DialogueMemory {
    params: MemoryParams,
    /// Session slot -> persistent key (bound at join; not saved).
    players: [Option<PlayerKey>; MAX_PLAYERS as usize],
    once: BTreeSet<(MemScopeKey, RecordId)>,
    last: BTreeMap<(MemScopeKey, RecordId), i64>,
    facts: BTreeMap<MemScopeKey, BTreeMap<String, MemFact>>,
    fact_count: usize,
}

fn signed(t: DialogueTick) -> i64 {
    i64::try_from(t.0).unwrap_or(i64::MAX)
}

/// Speaker-scope memory name of the meeting cap: `recall.<player key, hex>`.
fn recall_name(player: PlayerKey) -> String {
    format!("{RECALL_PREFIX}{:x}", player.0)
}

/// Prefix of the meeting-cap memory name ([`DialogueMemory::mark_recall`]).
pub const RECALL_PREFIX: &str = "recall.";

/// First key of `scope` in a `(scope, id)` map.
fn scope_start(scope: MemScopeKey) -> Bound<(MemScopeKey, RecordId)> {
    Bound::Included((scope, RecordId::new("")))
}

impl DialogueMemory {
    pub fn new(params: MemoryParams) -> Self {
        Self {
            params,
            players: [None; MAX_PLAYERS as usize],
            once: BTreeSet::new(),
            last: BTreeMap::new(),
            facts: BTreeMap::new(),
            fact_count: 0,
        }
    }

    pub fn params(&self) -> MemoryParams {
        self.params
    }

    /// New bounds and window (the tunables changed): the window applies to the next read, the
    /// caps to the next insert.
    pub fn set_params(&mut self, params: MemoryParams) {
        self.params = params;
    }

    /// Binds a session slot to its player's persistent key (host, at join).
    pub fn bind_player(&mut self, id: PlayerId, key: PlayerKey) {
        self.players[usize::from(id.index())] = Some(key);
    }

    /// The saved scope of a query scope. An unbound player slot keys on its index.
    pub fn key(&self, scope: MemScope) -> MemScopeKey {
        match scope {
            MemScope::World => MemScopeKey::World,
            MemScope::Speaker(a) => MemScopeKey::Speaker(a),
            MemScope::Player(p) => MemScopeKey::Player(self.player_key(p)),
        }
    }

    /// A session slot's persistent key (an unbound slot keys on its index): the check roll's seed.
    pub fn player_key(&self, id: PlayerId) -> PlayerKey {
        self.players[usize::from(id.index())].unwrap_or(PlayerKey(u128::from(id.index())))
    }

    /// Entries held (once marks + stamps + facts).
    pub fn len(&self) -> usize {
        self.once.len() + self.last.len() + self.fact_count
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Records a fire: marks `once`, stamps recency (speaker, else world) and the cooldown scope,
    /// applies writes in order (expired facts of the written scope are dropped first), then
    /// enforces the caps.
    pub fn fire(&mut self, db: &RuleDb, fired: &RuleFired) -> MemoryChanged {
        let rule = db.rule(fired.rule);
        let now = signed(fired.tick);
        let mut changed = MemoryChanged { rule: Some(rule.id.clone()), ..MemoryChanged::default() };
        if let Some(kind) = rule.once
            && let Some(mark) = rule.once_mark(fired.fact)
        {
            self.once.insert((self.key(scope_of(kind, &fired.ctx)), mark.into_owned()));
        }
        self.last.insert((self.key(scope_of(MemScopeKind::Speaker, &fired.ctx)), rule.id.clone()), now);
        if let Some(c) = rule.cooldown {
            self.last.insert((self.key(scope_of(c.scope, &fired.ctx)), rule.id.clone()), now);
        }
        for w in &rule.writes {
            let Some(FactSpec::Memory { scope, name }) = db.table().spec(w.key) else { continue };
            if *scope == MemScopeKind::Speaker && fired.ctx.speaker.is_none() {
                continue;
            }
            let key = self.key(scope_of(*scope, &fired.ctx));
            let name = db.table().sym_text(*name).to_owned();
            self.drop_expired(key, now);
            let map = self.facts.entry(key).or_default();
            let old = map.get(&name).map_or(0, |f| f.value);
            let expires = w.expires_ticks.map(|t| now.saturating_add(i64::from(t)));
            let value = match w.op {
                WriteOp::Set(v) => Some(v),
                WriteOp::Add(v) => Some(old.saturating_add(v)),
                WriteOp::Clear => None,
            };
            let before = map.len();
            match value {
                Some(value) => {
                    map.insert(name, MemFact { value, expires });
                }
                None => {
                    map.remove(&name);
                }
            }
            let after = map.len();
            if after == 0 {
                self.facts.remove(&key);
            }
            self.fact_count = self.fact_count + after - before;
            changed.keys.push(db.table().text(w.key).to_owned());
        }
        if let Some(a) = fired.ctx.speaker {
            self.enforce_speaker(MemScopeKey::Speaker(a), now, &mut changed);
        }
        self.enforce_total(now, &mut changed);
        changed
    }

    /// Records one check try in the player's scope (dialogue-checks.md "Checks", memory): `.result`
    /// (1 pass, -1 fail), `.attempts` + 1, `.stat_at` and each retry fact `.f<i>` (no key when it
    /// was `Missing`), keyed per speaker, no expiry. The only write path besides rule `writes`.
    pub fn record_check(&mut self, player: PlayerId, mark: &CheckMark, now: DialogueTick) -> MemoryChanged {
        let key = self.key(MemScope::Player(player));
        let now = signed(now);
        let name = |field: &str| check_key(&mark.check, mark.speaker, field);
        let attempts = self.facts.get(&key).and_then(|m| m.get(&name("attempts"))).map_or(0, |f| f.value);
        let mut writes = vec![
            (name("result"), Some(if mark.passed { 1 } else { -1 })),
            (name("attempts"), Some(attempts.saturating_add(1))),
            (name("stat_at"), Some(mark.stat_at)),
        ];
        writes.extend(mark.facts.iter().enumerate().map(|(i, v)| (name(&format!("f{i}")), *v)));
        let mut changed = MemoryChanged::default();
        for (n, v) in writes {
            let map = self.facts.entry(key).or_default();
            let before = map.len();
            match v {
                Some(value) => {
                    map.insert(n.clone(), MemFact { value, expires: None });
                }
                None => {
                    map.remove(&n);
                }
            }
            let after = map.len();
            if after == 0 {
                self.facts.remove(&key);
            }
            self.fact_count = self.fact_count + after - before;
            changed.keys.push(n);
        }
        self.enforce_total(now, &mut changed);
        changed
    }

    /// A player heard an exchange line of `rule` (dialogue-exchanges.md "Overhearing"): writes
    /// `heard.<rule>` = 1 in the player's scope, no expiry. True the first time (the host then
    /// sends the rule's `Learn` effects). The host calls it only for rules some criterion reads
    /// ([`RuleDb::heard_read`]) or that teach, so ambient chatter fills nothing.
    pub fn record_heard(&mut self, player: PlayerId, rule: &RecordId, now: DialogueTick) -> bool {
        let key = self.key(MemScope::Player(player));
        let name = format!("{HEARD_PREFIX}{}", rule.as_str());
        let map = self.facts.entry(key).or_default();
        if map.get(&name).is_some_and(|f| f.value == 1 && f.expires.is_none()) {
            return false;
        }
        let before = map.len();
        map.insert(name, MemFact { value: 1, expires: None });
        self.fact_count = self.fact_count + map.len() - before;
        self.enforce_total(signed(now), &mut MemoryChanged::default());
        true
    }

    /// A recall was said by `speaker` to `player` (dialogue-recall.md "Meeting cap"): writes
    /// `recall.<player key, hex>` = 1 in the speaker's scope, expiring after `gap_ticks`. No rule
    /// reads the name; [`DialogueMemory::recall_live`] does.
    pub fn mark_recall(&mut self, speaker: ActorKey, player: PlayerKey, gap_ticks: u32, now: DialogueTick) {
        let key = MemScopeKey::Speaker(speaker);
        let now = signed(now);
        self.drop_expired(key, now);
        let map = self.facts.entry(key).or_default();
        let before = map.len();
        map.insert(recall_name(player), MemFact { value: 1, expires: Some(now.saturating_add(i64::from(gap_ticks))) });
        self.fact_count = self.fact_count + map.len() - before;
        self.enforce_total(now, &mut MemoryChanged::default());
    }

    /// `speaker` said a recall to `player` less than its gap ago: one recall per meeting.
    pub fn recall_live(&self, speaker: ActorKey, player: PlayerKey, now: DialogueTick) -> bool {
        self.facts
            .get(&MemScopeKey::Speaker(speaker))
            .and_then(|m| m.get(&recall_name(player)))
            .is_some_and(|f| f.expires.is_none_or(|e| e > signed(now)))
    }

    fn drop_expired(&mut self, key: MemScopeKey, now: i64) {
        if let Some(map) = self.facts.get_mut(&key) {
            let before = map.len();
            map.retain(|_, f| f.expires.is_none_or(|e| e > now));
            self.fact_count -= before - map.len();
            if map.is_empty() {
                self.facts.remove(&key);
            }
        }
    }

    fn speaker_len(&self, key: MemScopeKey) -> usize {
        let range = (scope_start(key), Bound::Unbounded);
        self.once.range(range.clone()).take_while(|(k, _)| *k == key).count()
            + self.last.range(range).take_while(|((k, _), _)| *k == key).count()
            + self.facts.get(&key).map_or(0, BTreeMap::len)
    }

    /// Per actor: oldest stamps of that actor first, then its expired facts.
    fn enforce_speaker(&mut self, key: MemScopeKey, now: i64, changed: &mut MemoryChanged) {
        let cap = self.params.per_speaker as usize;
        while self.speaker_len(key) > cap {
            let oldest = self
                .last
                .range((scope_start(key), Bound::Unbounded))
                .take_while(|((k, _), _)| *k == key)
                .min_by_key(|(_, t)| **t)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.last.remove(&k);
            } else {
                let before = self.fact_count;
                self.drop_expired(key, now);
                if before == self.fact_count {
                    changed.capped = true;
                    return;
                }
            }
            changed.evicted += 1;
        }
    }

    /// Total: oldest stamps first, then expired facts anywhere.
    fn enforce_total(&mut self, now: i64, changed: &mut MemoryChanged) {
        let cap = self.params.max_entries as usize;
        while self.len() > cap {
            let oldest = self.last.iter().min_by_key(|(_, t)| **t).map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                self.last.remove(&k);
            } else {
                let before = self.fact_count;
                let scopes: Vec<MemScopeKey> = self.facts.keys().copied().collect();
                for s in scopes {
                    self.drop_expired(s, now);
                }
                if before == self.fact_count {
                    changed.capped = true;
                    return;
                }
            }
            changed.evicted += 1;
        }
    }

    /// The save: stamps as ages and expiries as remaining ticks at `now`; expired facts are left
    /// out. Ordered (`BTreeMap`), so the same memory saves the same bytes.
    pub fn to_save(&self, now: DialogueTick) -> DialogueMemorySave {
        let now = signed(now);
        let age = |t: i64| u64::try_from(now.saturating_sub(t)).unwrap_or(0);
        DialogueMemorySave {
            once: self.once.iter().cloned().collect(),
            last: self.last.iter().map(|((s, id), t)| (*s, id.clone(), age(*t))).collect(),
            facts: self
                .facts
                .iter()
                .flat_map(|(s, map)| {
                    map.iter().filter(|(_, f)| f.expires.is_none_or(|e| e > now)).map(move |(n, f)| {
                        let left = f.expires.map(|e| u64::try_from(e.saturating_sub(now)).unwrap_or(0));
                        (*s, n.clone(), f.value, left)
                    })
                })
                .collect(),
        }
    }

    /// Reports the rules a step of a conversation fired ([`crate::OptionPicked::fired`]), in order.
    pub fn fire_all(&mut self, db: &RuleDb, fired: &[RuleIdx], ctx: &QueryCtx, now: DialogueTick) {
        for &rule in fired {
            self.fire(db, &RuleFired { rule, ctx: ctx.clone(), tick: now, fact: None });
        }
    }

    /// Rebuilds memory from a save at the session's `now` (stamps may land before tick 0). Rule
    /// ids no rule has any more are kept (dormant mod data); the total cap applies.
    pub fn restore(save: &DialogueMemorySave, now: DialogueTick, params: MemoryParams) -> Self {
        let mut mem = Self::new(params);
        let now = signed(now);
        let back = |age: u64| now.saturating_sub(i64::try_from(age).unwrap_or(i64::MAX));
        mem.once = save.once.iter().cloned().collect();
        mem.last = save.last.iter().map(|(s, id, age)| ((*s, id.clone()), back(*age))).collect();
        for (s, name, value, left) in &save.facts {
            let expires = left.map(|l| now.saturating_add(i64::try_from(l).unwrap_or(i64::MAX)));
            if mem.facts.entry(*s).or_default().insert(name.clone(), MemFact { value: *value, expires }).is_none() {
                mem.fact_count += 1;
            }
        }
        mem.enforce_total(now, &mut MemoryChanged::default());
        mem
    }
}

impl MemoryView for DialogueMemory {
    fn once_spent(&self, rule: &RecordId, scope: MemScope) -> bool {
        self.once.contains(&(self.key(scope), rule.clone()))
    }

    fn cooling(&self, rule: &RecordId, scope: MemScope, ticks: u32, now: DialogueTick) -> bool {
        self.last.get(&(self.key(scope), rule.clone())).is_some_and(|t| signed(now).saturating_sub(*t) < i64::from(ticks))
    }

    fn fired_ago(&self, rule: &RecordId, scope: MemScope, now: DialogueTick) -> Option<u64> {
        let t = *self.last.get(&(self.key(scope), rule.clone()))?;
        let age = u64::try_from(signed(now).saturating_sub(t)).unwrap_or(0);
        (age <= self.params.recency_window_ticks).then_some(age)
    }

    fn fact(&self, scope: MemScope, name: &str, now: DialogueTick) -> FactValue {
        self.facts
            .get(&self.key(scope))
            .and_then(|m| m.get(name))
            .filter(|f| f.expires.is_none_or(|e| e > signed(now)))
            .map_or(FactValue::Missing, |f| FactValue::Int(f.value))
    }
}

/// `sf/dialogue` v1: ages (ticks before the save) and remaining ticks, never absolute ticks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueMemorySave {
    pub once: Vec<(MemScopeKey, RecordId)>,
    /// (scope, rule, age in ticks).
    pub last: Vec<(MemScopeKey, RecordId, u64)>,
    /// (scope, name, value, ticks left before it expires).
    pub facts: Vec<(MemScopeKey, String, i64, Option<u64>)>,
}

impl DialogueMemorySave {
    pub fn is_empty(&self) -> bool {
        self.once.is_empty() && self.last.is_empty() && self.facts.is_empty()
    }
}
