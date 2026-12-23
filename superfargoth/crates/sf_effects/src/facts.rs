//! What `needs` and `when` ask (magic.md "Conditions"): the one condition language ([`Condition`]) over the facts of a
//! landing or of a trigger. Keys are resolved once when the texts are read; a key nobody answers is an error there, never
//! a condition that silently fails.

use std::fmt;

use serde::{Deserialize, Serialize};
use sf_rpg::rules::{Condition, FactKey, FactResolver, FactTable, FactValue, KeyError, RuleError};
use sf_stats::{Role, SheetRead, StatKey, StatKind, StatTable};

use crate::active::{ActiveSet, ActorRef};
use crate::def::{EffectTable, Tag};
use crate::tags::{Carried, Tagged};

/// Who a fact is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Caster,
    Target,
    Me,
}

/// One resolved key.
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    Tag(Side, Tag),
    /// The stat, and whether as a share of a pool (`.pct`).
    Stat(Side, StatKey, bool),
    Amount,
    Distance,
}

impl Asked {
    fn parse(key: &str) -> Option<Self> {
        // content: code (namespaces of the condition language)
        let (side, rest) = match key.split_once('.')? {
            ("caster", rest) => (Side::Caster, rest),
            ("target", rest) => (Side::Target, rest),
            ("self", rest) => (Side::Me, rest),
            ("event", "amount") => return Some(Self::Amount),
            ("event", "distance_m") => return Some(Self::Distance),
            _ => return None,
        };
        match rest.split_once('.')? {
            ("tag", tag) => Some(Self::Tag(side, Tag::new(tag))),
            ("stat", stat) => {
                let share = stat.strip_suffix(".pct");
                Some(Self::Stat(side, StatKey::new(share.unwrap_or(stat)), share.is_some()))
            }
            _ => None,
        }
    }
}

/// The namespaces `caster`, `target` and `self`.
#[derive(Clone, Copy, Debug, Default)]
pub struct MagicNamespaces;

impl FactResolver for MagicNamespaces {
    fn resolve(&self, text: &str) -> Option<u32> {
        Asked::parse(text).map(|_| 0)
    }
}

/// One side's answers.
#[derive(Clone, Copy)]
pub struct Party<'a> {
    /// `None`: its stats are missing facts.
    pub sheet: Option<SheetRead<'a>>,
    pub tags: &'a dyn Tagged,
}

impl fmt::Debug for Party<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Party").field("sheet", &self.sheet.is_some()).finish_non_exhaustive()
    }
}

/// A character as the host knows it, for the step and the triggers.
#[derive(Clone, Copy)]
pub struct Body<'a> {
    pub sheet: Option<SheetRead<'a>>,
    /// The tags content gives it.
    pub tags: &'a [Tag],
    pub active: &'a ActiveSet,
}

impl<'a> Body<'a> {
    /// Its health is depleted; without stats nobody is dead.
    #[must_use]
    pub fn is_dead(&self) -> bool {
        self.sheet.is_some_and(|s| s.table().role(Role::Health).is_some_and(|health| s.is_depleted(health)))
    }

    /// All it carries.
    #[must_use]
    pub fn carried(&self, defs: &'a EffectTable) -> Carried<'a> {
        Carried { own: self.tags, active: self.active, defs }
    }
}

impl fmt::Debug for Body<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Body").field("sheet", &self.sheet.is_some()).field("tags", &self.tags).finish_non_exhaustive()
    }
}

/// A host that knows no other characters.
#[must_use]
pub fn nobody<'a>(_who: ActorRef) -> Option<Body<'a>> {
    None
}

/// The facts of one landing or one trigger; whoever is not there has no facts.
#[derive(Clone, Copy, Debug, Default)]
pub struct MagicFacts<'a> {
    pub caster: Option<Party<'a>>,
    pub target: Option<Party<'a>>,
    /// Who carries the trigger (or will carry the effect).
    pub me: Option<Party<'a>>,
    pub amount: Option<f32>,
    pub distance_m: Option<f32>,
}

impl MagicFacts<'_> {
    fn read(&self, asked: &Asked) -> FactValue {
        let side = |side: &Side| match side {
            Side::Caster => self.caster,
            Side::Target => self.target,
            Side::Me => self.me,
        };
        let number = |v: Option<f32>| v.map_or(FactValue::Missing, FactValue::Float);
        match asked {
            Asked::Tag(who, tag) if side(who).is_some_and(|p| p.tags.has(tag)) => FactValue::Int(1),
            Asked::Tag(..) => FactValue::Missing,
            Asked::Stat(who, key, share) => number(side(who).and_then(|p| p.sheet).and_then(|sheet| {
                let stat = sheet.table().idx(key)?;
                let value = sheet.current(stat);
                Some(if *share { 100.0 * value / sheet.modified(stat).max(f32::EPSILON) } else { value })
            })),
            Asked::Amount => number(self.amount),
            Asked::Distance => number(self.distance_m),
        }
    }
}

/// A list of condition texts, all of which must hold; none: always. Written and read as its texts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<String>", into = "Vec<String>")]
pub struct Conditions {
    texts: Vec<String>,
    all: Condition,
    keys: Vec<(FactKey, Asked)>,
}

impl Conditions {
    /// Reads `texts`; with `stats` the stats they ask for must be in the table (and a pool for `.pct`).
    ///
    /// # Errors
    /// Which text cannot be read, the text, and why: `` [0] `self.stat.life <`: malformed condition ``.
    pub fn parse(texts: &[String], stats: Option<&StatTable>) -> Result<Self, String> {
        let mut table = FactTable::default();
        let mut out = Self { texts: texts.to_vec(), ..Self::default() };
        let mut all = Vec::new();
        for (i, text) in texts.iter().enumerate() {
            let bad = |why: String| format!("[{i}] `{text}`: {why}");
            let one = Condition::parse(text, &mut table, &MagicNamespaces).map_err(|e| {
                bad(match e {
                    RuleError::Key(KeyError::UnknownNamespace(key)) => format!("nobody answers `{key}`"),
                    _ => "malformed condition".to_owned(),
                })
            })?;
            let mut keys = Vec::new();
            one.keys(&mut keys);
            for key in keys {
                let name = table.text(key);
                let asked = Asked::parse(name).ok_or_else(|| bad(format!("nobody answers `{name}`")))?;
                if let (Asked::Stat(_, stat, share), Some(stats)) = (&asked, stats) {
                    let Some(idx) = stats.idx(stat) else { return Err(bad(format!("there is no stat `{stat}`"))) };
                    if *share && !matches!(stats.def(idx).kind, StatKind::Pool { .. }) {
                        return Err(bad(format!("`{stat}` is no pool, so it has no `.pct`")));
                    }
                }
                if !out.keys.iter().any(|(k, _)| *k == key) {
                    out.keys.push((key, asked));
                }
            }
            all.push(one);
        }
        out.all = Condition::All(all);
        Ok(out)
    }

    /// There is nothing to ask.
    #[must_use]
    pub fn is_always(&self) -> bool {
        self.all.is_always()
    }

    /// Every one holds.
    #[must_use]
    pub fn hold(&self, facts: &MagicFacts<'_>) -> bool {
        self.all.holds(&mut |key| {
            self.keys.iter().find(|(k, _)| *k == key).map_or(FactValue::Missing, |(_, asked)| facts.read(asked))
        })
    }
}

impl TryFrom<Vec<String>> for Conditions {
    type Error = String;

    fn try_from(texts: Vec<String>) -> Result<Self, String> {
        Self::parse(&texts, None)
    }
}

impl From<Conditions> for Vec<String> {
    fn from(c: Conditions) -> Self {
        c.texts
    }
}
