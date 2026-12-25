//! Fact keys, values and the one read path (dialogue-rules.md "Facts").
//!
//! A key's text (`speaker.race`, `player.item.gold_001`, `quest.a1_1.stage`) is interned once at
//! load by [`FactTable`] into a [`FactKey`] (criteria compare integers) and parsed into a
//! [`FactSpec`] (who answers it). Framework key segments and event keys are pre-interned
//! constants ([`sym`], [`event`]), so emitters and adapters match on integers without the table.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sf_records::RecordId;

use crate::ids::{ActorKey, Holder, PlayerId};
use crate::quest::QuestLog;

/// An interned fact key. Criteria compare keys as integers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FactKey(pub u32);

/// An interned key segment (`race`, `item`, a memory fact's name).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Sym(pub u32);

/// A fact's value. `Missing` is a value: each criterion says what it does on it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum FactValue {
    #[default]
    Missing,
    Int(i64),
    Float(f32),
    Id(RecordId),
}

impl FactValue {
    /// The value as a number (`Int`, `Float`), else `None`.
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Int(v) => {
                #[expect(clippy::cast_precision_loss, reason = "fact integers are far below 2^53")]
                let n = *v as f64;
                Some(n)
            }
            Self::Float(v) => Some(f64::from(*v)),
            Self::Missing | Self::Id(_) => None,
        }
    }
}

/// Which memory a `memory.*` key or a rule's `once`/`cooldown` refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MemScopeKind {
    World,
    Speaker,
    Player,
}

/// A memory scope resolved against a query (`DialogueMemory` keys on it, DQ-23b).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MemScope {
    World,
    Speaker(ActorKey),
    Player(PlayerId),
}

/// A parameterised key path under a namespace: `head[.arg][.tail]` (`item.<id>`,
/// `faction.<id>.rank`, `var.<name>`, `race`). Segments between head and tail form the arg, so
/// ids with dots survive.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FactPath {
    pub head: Sym,
    pub arg: Option<RecordId>,
    pub tail: Option<Sym>,
}

/// A `quest.*` key (quests.md "Quest facts"). Until DQ-17a only `stage` and `status` resolve.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QuestPath {
    pub quest: RecordId,
    pub field: QuestField,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum QuestField {
    Stage,
    Status,
    /// `objective.<obj>`, `alias.<name>`: `Missing` until DQ-17a.
    Other(String),
}

/// Who answers a key, parsed once at intern time.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FactSpec {
    Speaker(FactPath),
    Listener(FactPath),
    Player(FactPath),
    World(FactPath),
    Quest(QuestPath),
    /// Read from the query's own context (`Query::event`).
    Event(Sym),
    /// Read from `DialogueMemory` (DQ-23b).
    Memory { scope: MemScopeKind, name: Sym },
    /// An adapter namespace, resolved by its [`FactResolver`].
    Ext(u32),
}

impl FactSpec {
    pub fn is_event(&self) -> bool {
        matches!(self, Self::Event(_))
    }

    pub fn is_memory(&self) -> bool {
        matches!(self, Self::Memory { .. })
    }
}

/// Adapter namespaces (`mw.*`): key text to the adapter's own index, `None` when not its key.
pub trait FactResolver {
    fn resolve(&self, text: &str) -> Option<u32>;
}

/// No adapter namespaces.
pub struct NoResolver;

impl FactResolver for NoResolver {
    fn resolve(&self, _text: &str) -> Option<u32> {
        None
    }
}

/// Who a query is about. `player` is the context player, never a singleton.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryCtx {
    pub player: PlayerId,
    pub speaker: Option<ActorKey>,
    pub speaker_base: Option<RecordId>,
    pub listener: Option<Holder>,
}

impl From<&crate::dialogue::ConversationCtx> for QueryCtx {
    /// A conversation query: the speaker talks to the player (the pending choice goes to
    /// `event.choice`, not here).
    fn from(c: &crate::dialogue::ConversationCtx) -> Self {
        Self {
            player: c.player,
            speaker: Some(c.speaker),
            speaker_base: Some(c.speaker_base.clone()),
            listener: Some(Holder::Player(c.player)),
        }
    }
}

/// The one read path for everything but `event.*` and `memory.*`, owned by the systems that
/// own the state (quests, AI memory, stats, the adapter's world view).
pub trait Facts {
    fn get(&self, ctx: &QueryCtx, key: FactKey, spec: &FactSpec) -> FactValue;

    /// `speaker.knows.<kind>[.<detail>]` with the query's `event.fact` (dialogue-recall.md): a
    /// host with a [`crate::recall::RecallSource`] answers through [`crate::recall::knows_fact`].
    /// Default: `Missing` (nothing known, generic greetings).
    fn knows(&self, ctx: &QueryCtx, key: &crate::recall::KnowsKey, fact: Option<crate::recall::FactRef>) -> FactValue {
        let _ = (ctx, key, fact);
        FactValue::Missing
    }
}

/// What it is like outside where the player stands, for the `world.*` facts any game answers alike. The host fills it in
/// when it changes and hands `world.*` paths to [`Self::fact`]; it is worked out anew, not saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outside {
    /// The weather's record: `world.weather is <id>`. `None`: this game has no weather, the fact is missing.
    pub weather: Option<RecordId>,
    pub raining: bool,
    pub night: bool,
}

impl Outside {
    /// `world.weather`, `world.raining` and `world.night`; `None` for every other path.
    pub fn fact(&self, path: &FactPath) -> Option<FactValue> {
        if path.arg.is_some() || path.tail.is_some() {
            return None;
        }
        match path.head {
            sym::WEATHER => Some(self.weather.clone().map_or(FactValue::Missing, FactValue::Id)),
            sym::RAINING => Some(FactValue::Int(i64::from(self.raining))),
            sym::NIGHT => Some(FactValue::Int(i64::from(self.night))),
            _ => None,
        }
    }
}

/// Framework key segments, pre-interned in this order at the head of every [`FactTable`].
pub mod sym {
    use super::Sym;

    pub const ID: Sym = Sym(0);
    pub const REF: Sym = Sym(1);
    pub const NPC: Sym = Sym(2);
    pub const RACE: Sym = Sym(3);
    pub const CLASS: Sym = Sym(4);
    pub const FACTION: Sym = Sym(5);
    pub const RANK: Sym = Sym(6);
    pub const FEMALE: Sym = Sym(7);
    pub const PLACE: Sym = Sym(8);
    pub const HEALTH_PCT: Sym = Sym(9);
    pub const IN_COMBAT: Sym = Sym(10);
    pub const DISPOSITION: Sym = Sym(11);
    pub const TALKED_TO: Sym = Sym(12);
    pub const VAR: Sym = Sym(13);
    pub const KNOWS: Sym = Sym(14);
    pub const BUSY: Sym = Sym(15);
    pub const CAN_SPEAK: Sym = Sym(16);
    pub const IS_PLAYER: Sym = Sym(17);
    pub const LEVEL: Sym = Sym(18);
    pub const GOLD: Sym = Sym(19);
    pub const ITEM: Sym = Sym(20);
    pub const STAT: Sym = Sym(21);
    pub const CRIME: Sym = Sym(22);
    pub const REP: Sym = Sym(23);
    pub const HOUR: Sym = Sym(24);
    pub const DAY: Sym = Sym(25);
    pub const WEATHER: Sym = Sym(26);
    pub const DEAD: Sym = Sym(27);
    pub const RAINING: Sym = Sym(28);
    pub const NIGHT: Sym = Sym(29);
    pub const REASON: Sym = Sym(30);
    pub const TARGET: Sym = Sym(31);
    pub const OFFENCE: Sym = Sym(32);
    pub const DAMAGE: Sym = Sym(33);
    pub const DISTANCE_M: Sym = Sym(34);
    pub const ROLL: Sym = Sym(35);
    pub const CHOICE: Sym = Sym(36);
    pub const TOPIC: Sym = Sym(37);
    /// `player.look.<field>` (dialogue-checks.md "`player.look.*`", DQ-43b).
    pub const LOOK: Sym = Sym(38);

    /// Texts of the constants above, index = `Sym.0`.
    pub(crate) const TEXTS: [&str; 39] = [
        "id",
        "ref",
        "npc",
        "race",
        "class",
        "faction",
        "rank",
        "female",
        "place",
        "health_pct",
        "in_combat",
        "disposition",
        "talked_to",
        "var",
        "knows",
        "busy",
        "can_speak",
        "is_player",
        "level",
        "gold",
        "item",
        "stat",
        "crime",
        "rep",
        "hour",
        "day",
        "weather",
        "dead",
        "raining",
        "night",
        "reason",
        "target",
        "offence",
        "damage",
        "distance_m",
        "roll",
        "choice",
        "topic",
        "look",
    ];
}

/// Standard event keys, pre-interned at the head of every [`FactTable`] (`FactKey.0` = index),
/// so emitters fill a cue's context without the table.
pub mod event {
    use super::FactKey;

    pub const REASON: FactKey = FactKey(0);
    pub const TARGET: FactKey = FactKey(1);
    pub const OFFENCE: FactKey = FactKey(2);
    pub const DAMAGE: FactKey = FactKey(3);
    pub const DISTANCE_M: FactKey = FactKey(4);
    pub const ROLL: FactKey = FactKey(5);
    pub const CHOICE: FactKey = FactKey(6);
    pub const TOPIC: FactKey = FactKey(7);
    /// `1` on a greeting asked within the resume window after an interrupt (DQ-31a).
    pub const RESUMED: FactKey = FactKey(8);
    /// The slot id of the quick reply the player picked (DQ-39), on its outcome cue.
    pub const REPLY: FactKey = FactKey(9);
    /// A check's margin (pass >= 0), on its outcome query (DQ-41c).
    pub const MARGIN: FactKey = FactKey(10);

    pub(crate) const TEXTS: [&str; 11] = [
        "event.reason",
        "event.target",
        "event.offence",
        "event.damage",
        "event.distance_m",
        "event.roll",
        "event.choice",
        "event.topic",
        "event.resumed",
        "event.reply",
        "event.margin",
    ];

    // Exchange keys (dialogue-exchanges.md, DQ-45a), interned after `frame` so no earlier key moves
    // (`FactKey.0` = 12 + index).
    /// The line's index in its exchange, from 0.
    pub const LINE: FactKey = FactKey(12);
    /// `1` when a player hears the line (DQ-45b).
    pub const OVERHEARD: FactKey = FactKey(13);
    /// The fact a gossip exchange presents (from the AI swap record, `AI42b`).
    pub const FACT: FactKey = FactKey(14);
    /// Who told the gossiping speaker (`AI42b`).
    pub const TELLER: FactKey = FactKey(15);
    /// How many tellings the fact has passed through (`AI42b`).
    pub const HOPS: FactKey = FactKey(16);

    pub(crate) const EXCHANGE_TEXTS: [&str; 5] = ["event.line", "event.overheard", "event.fact", "event.teller", "event.hops"];
}

/// Framework keys a host reads itself (not only rules), pre-interned after [`event`]
/// (`FactKey.0` = 11 + index).
pub mod frame {
    use super::FactKey;

    /// `speaker.can_speak`: the bark gate (0 swimming, unconscious, dead; DQ-25a).
    pub const SPEAKER_CAN_SPEAK: FactKey = FactKey(11);

    pub(crate) const TEXTS: [&str; 1] = ["speaker.can_speak"];
}

/// Why a key text was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    #[error("fact key `{0}`: unknown namespace")]
    UnknownNamespace(String),
    #[error("fact key `{0}`: malformed")]
    Malformed(String),
}

/// Interns key texts and segments. Built at load, read-only during play.
#[derive(Clone, Debug)]
pub struct FactTable {
    keys: HashMap<String, FactKey>,
    specs: Vec<FactSpec>,
    texts: Vec<String>,
    syms: HashMap<String, Sym>,
    sym_texts: Vec<String>,
}

impl Default for FactTable {
    fn default() -> Self {
        let mut t = Self {
            keys: HashMap::new(),
            specs: Vec::new(),
            texts: Vec::new(),
            syms: HashMap::new(),
            sym_texts: Vec::new(),
        };
        for s in sym::TEXTS {
            t.sym(s);
        }
        for k in event::TEXTS.iter().chain(frame::TEXTS.iter()).chain(event::EXCHANGE_TEXTS.iter()) {
            // Infallible: the pre-interned event and framework keys are well formed.
            let _ = t.intern(k, &NoResolver);
        }
        t
    }
}

impl FactTable {
    pub fn new() -> Self {
        Self::default()
    }

    /// Interns a key segment (adapters intern their own at load and match on the result).
    pub fn sym(&mut self, text: &str) -> Sym {
        if let Some(s) = self.syms.get(text) {
            return *s;
        }
        let s = Sym(u32::try_from(self.sym_texts.len()).unwrap_or(u32::MAX));
        self.syms.insert(text.to_owned(), s);
        self.sym_texts.push(text.to_owned());
        s
    }

    /// A segment's text.
    pub fn sym_text(&self, s: Sym) -> &str {
        self.sym_texts.get(s.0 as usize).map_or("", String::as_str)
    }

    /// Interns a key text (lowercase, dotted, `<namespace>.<path>`), parsing who answers it.
    pub fn intern(&mut self, text: &str, resolver: &dyn FactResolver) -> Result<FactKey, KeyError> {
        let text = text.trim().to_ascii_lowercase();
        if let Some(k) = self.keys.get(&text) {
            return Ok(*k);
        }
        let spec = self.parse(&text, resolver)?;
        let k = FactKey(u32::try_from(self.specs.len()).unwrap_or(u32::MAX));
        self.keys.insert(text.clone(), k);
        self.specs.push(spec);
        self.texts.push(text);
        Ok(k)
    }

    /// The key of an interned text, if any.
    pub fn key(&self, text: &str) -> Option<FactKey> {
        self.keys.get(&text.trim().to_ascii_lowercase()).copied()
    }

    pub fn spec(&self, k: FactKey) -> Option<&FactSpec> {
        self.specs.get(k.0 as usize)
    }

    pub fn text(&self, k: FactKey) -> &str {
        self.texts.get(k.0 as usize).map_or("", String::as_str)
    }

    fn parse(&mut self, text: &str, resolver: &dyn FactResolver) -> Result<FactSpec, KeyError> {
        let malformed = || KeyError::Malformed(text.to_owned());
        let Some((ns, rest)) = text.split_once('.') else {
            return Err(malformed());
        };
        if rest.is_empty() || rest.split('.').any(str::is_empty) {
            return Err(malformed());
        }
        Ok(match ns {
            "speaker" => FactSpec::Speaker(self.path(rest)),
            "listener" => FactSpec::Listener(self.path(rest)),
            "player" => FactSpec::Player(self.path(rest)),
            "world" => FactSpec::World(self.path(rest)),
            "event" => {
                if rest.contains('.') {
                    return Err(malformed());
                }
                FactSpec::Event(self.sym(rest))
            }
            "memory" => {
                let (scope, name) = rest.split_once('.').ok_or_else(malformed)?;
                let scope = match scope {
                    "world" => MemScopeKind::World,
                    "speaker" => MemScopeKind::Speaker,
                    "player" => MemScopeKind::Player,
                    _ => return Err(malformed()),
                };
                FactSpec::Memory { scope, name: self.sym(name) }
            }
            "quest" => FactSpec::Quest(quest_path(rest).ok_or_else(malformed)?),
            _ => FactSpec::Ext(resolver.resolve(text).ok_or_else(|| KeyError::UnknownNamespace(text.to_owned()))?),
        })
    }

    fn path(&mut self, rest: &str) -> FactPath {
        let segs: Vec<&str> = rest.split('.').collect();
        let head = self.sym(segs[0]);
        match segs.len() {
            1 => FactPath { head, arg: None, tail: None },
            2 => FactPath { head, arg: Some(RecordId::new(segs[1])), tail: None },
            n => FactPath {
                head,
                arg: Some(RecordId::new(&segs[1..n - 1].join("."))),
                tail: Some(self.sym(segs[n - 1])),
            },
        }
    }
}

fn quest_path(rest: &str) -> Option<QuestPath> {
    for (suffix, field) in [(".stage", QuestField::Stage), (".status", QuestField::Status)] {
        if let Some(q) = rest.strip_suffix(suffix) {
            return Some(QuestPath { quest: RecordId::new(q), field });
        }
    }
    for marker in [".objective.", ".alias."] {
        if let Some((q, tail)) = rest.split_once(marker) {
            return Some(QuestPath { quest: RecordId::new(q), field: QuestField::Other(format!("{}{tail}", &marker[1..])) });
        }
    }
    None
}

/// The `quest.*` shim over today's store (dialogue-rules.md "Facts", DQ-REV): `stage`, and
/// `status` 0 not started (stage 0, not finished), 1 active, 2 finished; everything else
/// `Missing` until DQ-17a's `quest_fact` replaces it.
pub fn quest_fact(log: &QuestLog, q: &QuestPath) -> FactValue {
    let state = log.get(&q.quest);
    match q.field {
        QuestField::Stage => FactValue::Int(i64::from(state.stage)),
        QuestField::Status => FactValue::Int(if state.finished { 2 } else { i64::from(state.stage != 0) }),
        QuestField::Other(_) => FactValue::Missing,
    }
}
