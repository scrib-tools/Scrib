//! Magic as text files (magic.md "Record formats"): the records `sf.effects.effect`, `sf.effects.word` and
//! `sf.effects.spell`, and [`MagicTables`], what a load makes of them. A bad record is left out and named; the rest loads.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};
use sf_stats::{StatKey, StatKind, StatTable};

use crate::book::SourceDef;
use crate::casting::Casting;
use crate::def::{ArgKind, ArgRef, Archetype, EffectDef, EffectFlags, EffectKey, EffectTable, StackPolicy, StatTarget, Tag};
use crate::facts::Conditions;
use crate::settings::Limits;
use crate::trigger::{Toward, When};
use crate::words::{Words, compile};
use crate::world::{REACTION_RECORD, ReactionData, STATE_RECORD, StateData, THING_RECORD, ThingData};

/// The record kind of [`EffectData`].
pub const EFFECT_RECORD: &str = "sf.effects.effect";
/// The record kind of [`WordData`].
pub const WORD_RECORD: &str = "sf.effects.word";
/// The record kind of [`SpellData`].
pub const SPELL_RECORD: &str = "sf.effects.spell";

fn one() -> f32 {
    1.0 // tunables: const (a record field's default: no change)
}

fn once() -> u8 {
    1 // tunables: const (a record field's default: a word that says nothing stands once in a sentence)
}

fn no_arg() -> ArgKind {
    ArgKind::None
}

/// An [`EffectDef`] in file form.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectData {
    pub does: Archetype,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub grants: Vec<Tag>,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub flags: EffectFlags,
    #[serde(default = "no_arg")]
    pub arg: ArgKind,
    #[serde(default)]
    pub base_cost: f32,
    #[serde(default)]
    pub resisted_by: Vec<StatKey>,
    #[serde(default)]
    pub weakened_by: Vec<StatKey>,
    #[serde(default)]
    pub stack: Option<StackPolicy>,
    /// A key of the game's texts.
    #[serde(default)]
    pub title: String,
}

/// One word a spell can be made of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WordData {
    /// Keys of the game's texts: the name, and what it does.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    pub word: Word,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub cost: f32,
    #[serde(default = "one")]
    pub cost_times: f32,
    /// How often it may stand in one sentence.
    #[serde(default = "once")]
    pub max: u8,
    #[serde(default)]
    pub learn: Learn,
}

/// What a word says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Word {
    /// How the spell gets there, and the way of casting of a spell that names none.
    Travels {
        shape: Shape,
        #[serde(default)]
        casting: Option<Casting>,
    },
    /// What it does: an effect with its numbers.
    Does {
        effect: String,
        /// What the effect acts on, when it leaves that to its entry: `Stat("a.stat")` or `Record("a_record")`.
        #[serde(default)]
        arg: Option<ArgRef>,
        #[serde(default)]
        magnitude: (f32, f32),
        #[serde(default)]
        duration_s: f32,
        #[serde(default)]
        area_m: f32,
    },
    /// Numbers of the word before it; `fits`: only words with one of these tags (none: all).
    Changes {
        #[serde(default)]
        fits: Vec<Tag>,
        what: Vec<Change>,
    },
    /// While its mark `effect` runs, `on` releases the sentence behind it.
    Then {
        effect: String,
        duration_s: f32,
        on: When,
        to: Toward,
        #[serde(default)]
        when: Vec<String>,
        #[serde(default = "one")]
        chance: f32,
        #[serde(default)]
        cooldown_s: f32,
    },
    /// How the spell is cast, right behind its first word; `what` changes every part.
    Casts {
        casting: Casting,
        #[serde(default)]
        what: Vec<Change>,
    },
}

impl Word {
    /// What it changes of other words' numbers.
    #[must_use]
    pub fn changes(&self) -> &[Change] {
        match self {
            Self::Changes { what, .. } | Self::Casts { what, .. } => what,
            Self::Travels { .. } | Self::Does { .. } | Self::Then { .. } => &[],
        }
    }
}

/// How a spell gets to whom it strikes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    OnSelf,
    Touch,
    /// A projectile record of the game.
    Bolt(String),
    /// Everybody round the caster. This and what follows strikes at once (magic.md "Travel shapes"); lengths in m, and an entry's
    /// area makes the shape bigger.
    Around { radius_m: f32 },
    /// Everybody in front; `angle_deg` from side to side.
    Cone { angle_deg: f32, length_m: f32 },
    /// Everybody along a line, up to the first wall.
    Beam { length_m: f32, radius_m: f32 },
    /// Everybody round the point aimed at.
    AtPoint { range_m: f32, radius_m: f32 },
}

impl Shape {
    fn check(&self) -> Result<(), String> {
        match *self {
            Self::OnSelf | Self::Touch | Self::Bolt(_) => Ok(()),
            Self::Around { radius_m } => over_0("radius_m", radius_m),
            Self::Cone { angle_deg, length_m } => {
                over_0("angle_deg", angle_deg)?;
                if angle_deg > 180.0 {
                    return Err(format!("angle_deg: must be 180 or less, not {angle_deg}; `Around` strikes on every side"));
                }
                over_0("length_m", length_m)
            }
            Self::Beam { length_m, radius_m } => over_0("length_m", length_m).and(over_0("radius_m", radius_m)),
            Self::AtPoint { range_m, radius_m } => over_0("range_m", range_m).and(over_0("radius_m", radius_m)),
        }
    }
}

/// One number a word changes: `(it + plus) x times`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub of: Quantity,
    #[serde(default)]
    pub plus: f32,
    #[serde(default = "one")]
    pub times: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantity {
    Magnitude,
    Duration,
    Area,
    /// The whole spell's.
    WindUp,
}

/// How a word is come by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Learn {
    /// A trainer may sell it.
    #[default]
    Basic,
    /// Only found in the world.
    Rare,
    /// Not for players.
    Hidden,
}

/// A finished sentence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellData {
    /// A key of the game's texts.
    #[serde(default)]
    pub title: String,
    /// Records of [`WORD_RECORD`], in order.
    pub words: Vec<String>,
    /// Else the travel word's, else [`Casting::Instant`].
    #[serde(default)]
    pub casting: Option<Casting>,
    /// Else what its words cost.
    #[serde(default)]
    pub cost: Option<f32>,
    /// The pool that pays; else the sheet's `Mana` role.
    #[serde(default)]
    pub cost_of: Option<StatKey>,
    #[serde(default)]
    pub skill: Option<StatKey>,
    #[serde(default)]
    pub cooldown_s: f32,
    #[serde(default)]
    pub tags: Vec<Tag>,
}

/// Registers [`EFFECT_RECORD`], [`WORD_RECORD`], [`SPELL_RECORD`], [`STATE_RECORD`], [`REACTION_RECORD`] and
/// [`THING_RECORD`].
///
/// # Errors
/// A kind of that name that is there already.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<EffectData>(EFFECT_RECORD)?;
    db.register_serde::<WordData>(WORD_RECORD)?;
    db.register_serde::<SpellData>(SPELL_RECORD)?;
    db.register_serde::<StateData>(STATE_RECORD)?;
    db.register_serde::<ReactionData>(REACTION_RECORD)?;
    db.register_serde::<ThingData>(THING_RECORD)
}

/// A record that was left out, and why. Shown: kind, record, field and cure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MagicIssue {
    pub kind: &'static str,
    pub id: RecordId,
    pub message: String,
    /// The content source that wrote the record last; empty for a spell made in play.
    pub by: String,
}

impl fmt::Display for MagicIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} `{}`: {}", self.kind, self.id, self.message)
    }
}

/// What the magic records of a load come to. The game adds `effects` and `sources` to its own tables.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MagicTables {
    pub effects: Vec<EffectDef>,
    pub words: Words,
    /// The spells, each followed by the sentences it releases (`<spell>/then`).
    pub sources: Vec<SourceDef>,
}

impl MagicTables {
    /// Reads the records of `db` against the stats they name.
    #[must_use]
    pub fn build(db: &RecordDb, stats: &StatTable, limits: &Limits) -> (Self, Vec<MagicIssue>) {
        let mut issues = Vec::new();
        let mut effects = Vec::new();
        for (id, data) in db.iter::<EffectData>() {
            match effect(id, data, stats) {
                Ok(def) => effects.push(def),
                Err(message) => issues.push(issue::<EffectData>(db, EFFECT_RECORD, id, message)),
            }
        }
        // One record is one key, so only their number can fail.
        effects.truncate(usize::from(u16::MAX));
        let table = EffectTable::new(effects.clone()).unwrap_or_default();
        let mut words = Words::default();
        for (id, data) in db.iter::<WordData>() {
            match check_word(data, &table, stats) {
                Ok(()) => words.insert(id.clone(), data.clone()),
                Err(message) => issues.push(issue::<WordData>(db, WORD_RECORD, id, message)),
            }
        }
        // A spell comes before those named like what it releases (`<spell>/then`), whose name it takes; told in file order.
        let mut spells: Vec<_> = db.iter::<SpellData>().enumerate().collect();
        spells.sort_by_key(|(_, (id, _))| id.as_str().len());
        let (mut compiled, mut released) = (BTreeMap::new(), BTreeSet::new());
        for (at, (id, data)) in spells {
            let made = if released.contains(id) {
                Err("another spell releases a sentence of this name; give this one another id".to_owned())
            } else {
                check_spell(data, stats).and_then(|()| compile(id, data, &words, &table, limits).map_err(|i| i.message))
            };
            released.extend(made.iter().flat_map(|made| &made[1..]).map(|s| s.id.clone()));
            compiled.insert(at, (id, made));
        }
        let mut sources = Vec::new();
        for (id, made) in compiled.into_values() {
            match made {
                Ok(made) => sources.extend(made),
                Err(message) => issues.push(issue::<SpellData>(db, SPELL_RECORD, id, message)),
            }
        }
        (Self { effects, words, sources }, issues)
    }

    /// Leaves out what the game has already: an effect it has, and a whole spell when it has the spell's id or that of a
    /// sentence it releases.
    pub fn refuse_taken(&mut self, db: &RecordDb, effect: impl Fn(&EffectKey) -> bool, source: impl Fn(&RecordId) -> bool) -> Vec<MagicIssue> {
        let mut issues = Vec::new();
        self.effects.retain(|def| {
            let taken = effect(&def.key);
            if taken {
                let message = "the game has one of this name; give this one another id".to_owned();
                issues.push(issue::<EffectData>(db, EFFECT_RECORD, &RecordId::new(def.key.as_str()), message));
            }
            !taken
        });
        let mut left = std::mem::take(&mut self.sources).into_iter().peekable();
        while let Some(first) = left.next() {
            let mut spell = vec![first];
            // A sentence that was released comes right behind the one whose trigger names it.
            while let Some(next) = left.next_if(|next| spell[spell.len() - 1].triggers.iter().any(|t| t.then == next.id)) {
                spell.push(next);
            }
            let id = &spell[0].id;
            match spell.iter().find(|s| source(&s.id)) {
                None => self.sources.extend(spell),
                Some(taken) => {
                    let which = if taken.id == *id { "one of this name".to_owned() } else { format!("a `{}`, which this one releases", taken.id) };
                    issues.push(issue::<SpellData>(db, SPELL_RECORD, id, format!("the game has {which}; give this one another id")));
                }
            }
        }
        issues
    }
}

/// The issue of a record of type `T`, with the source that wrote it last.
pub(crate) fn issue<T: Send + Sync + 'static>(db: &RecordDb, kind: &'static str, id: &RecordId, message: String) -> MagicIssue {
    let by = db.entry::<T>(id).map(|e| db.source(e.last_touched_by()).name.clone()).unwrap_or_default();
    MagicIssue { kind, id: id.clone(), message, by }
}

fn stat_there(field: &str, key: &StatKey, stats: &StatTable) -> Result<(), String> {
    stats.idx(key).map(|_| ()).ok_or_else(|| format!("{field}: there is no stat `{key}`"))
}

/// A number that is there and not below 0.
fn not_below_0(field: &str, v: f32) -> Result<(), String> {
    if v.is_finite() && v >= 0.0 { Ok(()) } else { Err(format!("{field}: must be 0 or more, not {v}")) }
}

fn over_0(field: &str, v: f32) -> Result<(), String> {
    if v.is_finite() && v > 0.0 { Ok(()) } else { Err(format!("{field}: must be over 0, not {v}")) }
}

fn all_not_below_0(fields: &[(&str, f32)]) -> Result<(), String> {
    fields.iter().try_for_each(|(field, v)| not_below_0(field, *v))
}

fn effect(id: &RecordId, data: &EffectData, stats: &StatTable) -> Result<EffectDef, String> {
    not_below_0("base_cost", data.base_cost)?;
    if data.does.stat_target() == Some(&StatTarget::Arg) && !matches!(data.arg, ArgKind::Stat(_)) {
        return Err("does: leaves its stat to whoever uses the effect; say of which group, as `arg: Stat(\"<group>\")`".to_owned());
    }
    if let Some(StatTarget::Fixed(key)) = data.does.stat_target() {
        stat_there("does", key, stats)?;
    }
    for (field, keys) in [("resisted_by", &data.resisted_by), ("weakened_by", &data.weakened_by)] {
        keys.iter().try_for_each(|key| stat_there(field, key, stats))?;
    }
    Ok(EffectDef {
        arg: data.arg.clone(),
        flags: data.flags,
        base_cost: data.base_cost,
        resisted_by: data.resisted_by.iter().cloned().collect(),
        weakened_by: data.weakened_by.iter().cloned().collect(),
        stack: data.stack,
        label: data.title.clone(),
        tags: data.tags.iter().cloned().collect(),
        grants: data.grants.iter().cloned().collect(),
        needs: Conditions::parse(&data.needs, Some(stats)).map_err(|e| format!("needs{e}"))?,
        ..EffectDef::new(id.as_str(), data.does.clone())
    })
}

fn check_word(data: &WordData, effects: &EffectTable, stats: &StatTable) -> Result<(), String> {
    let known = |effect: &str| effects.get(&EffectKey::new(effect)).ok_or_else(|| format!("effect `{effect}` is not defined"));
    all_not_below_0(&[("cost", data.cost), ("cost_times", data.cost_times)])?;
    match &data.word {
        Word::Travels { shape, casting } => shape.check().map_err(|e| format!("shape: {e}")).and(casting.as_ref().map_or(Ok(()), check_casting)),
        Word::Does { effect, arg, magnitude: (low, high), duration_s, area_m } => {
            all_not_below_0(&[("magnitude", *low), ("magnitude", *high), ("duration_s", *duration_s), ("area_m", *area_m)])?;
            if low > high {
                return Err(format!("magnitude: goes from {low} down to {high}; the lower one comes first"));
            }
            check_arg(effect, known(effect)?, arg.as_ref(), stats)
        }
        Word::Changes { what, .. } => what.iter().try_for_each(check_change),
        Word::Casts { casting, what } => check_casting(casting).and_then(|()| what.iter().try_for_each(check_change)),
        Word::Then { effect, duration_s, on, to, when, chance, cooldown_s } => {
            over_0("duration_s", *duration_s)?;
            not_below_0("cooldown_s", *cooldown_s)?;
            if !(0.0..=1.0).contains(chance) {
                return Err(format!("chance: must be from 0 to 1, not {chance}"));
            }
            if known(effect)?.archetype != Archetype::Mark {
                return Err(format!("effect `{effect}` is no `Mark`; the effect of a `Then` word only stands there while it waits"));
            }
            on.check()?;
            if matches!((on, to), (When::Every(_), Toward::Other)) {
                return Err("to: with `Every` there is no `Other`; say `Me`".to_owned());
            }
            Conditions::parse(when, Some(stats)).map(|_| ()).map_err(|e| format!("when{e}"))
        }
    }
}

fn check_change(change: &Change) -> Result<(), String> {
    not_below_0("times", change.times)?;
    if change.plus.is_finite() { Ok(()) } else { Err(format!("plus: must be a number, not {}", change.plus)) }
}

/// The argument of a `Does` word is of the kind its effect asks for.
fn check_arg(effect: &str, def: &EffectDef, arg: Option<&ArgRef>, stats: &StatTable) -> Result<(), String> {
    match (&def.arg, arg) {
        (ArgKind::None, None) | (ArgKind::Record(_), Some(ArgRef::Record(_))) => Ok(()),
        (ArgKind::None, Some(_)) => Err(format!("arg: effect `{effect}` takes none; leave it out")),
        (ArgKind::Stat(group), Some(ArgRef::Stat(key))) => {
            stat_there("arg", key, stats)?;
            if stats.idx(key).is_some_and(|i| stats.def(i).group != *group) {
                return Err(format!("arg: `{key}` is not of the group `{group}`, on which effect `{effect}` acts"));
            }
            Ok(())
        }
        (ArgKind::Stat(group), _) => Err(format!("arg: effect `{effect}` acts on a stat of the group `{group}`; name it, as `arg: Stat(\"<stat>\")`")),
        (ArgKind::Record(kind), _) => Err(format!("arg: effect `{effect}` acts on a record of the kind `{kind}`; name it, as `arg: Record(\"<record>\")`")),
    }
}

fn check_casting(casting: &Casting) -> Result<(), String> {
    let done = match casting {
        Casting::Instant => Ok(()),
        Casting::WindUp { seconds, .. } => not_below_0("`seconds`", *seconds),
        Casting::Held { wind_up_s, every_s, longest_s, .. } => {
            not_below_0("`wind_up_s`", *wind_up_s).and(over_0("`every_s`", *every_s)).and(over_0("`longest_s`", *longest_s))
        }
    };
    done.map_err(|e| format!("casting: {e}"))
}

fn check_spell(data: &SpellData, stats: &StatTable) -> Result<(), String> {
    data.casting.as_ref().map_or(Ok(()), check_casting)?;
    all_not_below_0(&[("cost", data.cost.unwrap_or_default()), ("cooldown_s", data.cooldown_s)])?;
    if let Some(key) = &data.skill {
        stat_there("skill", key, stats)?;
    }
    if let Some(key) = &data.cost_of {
        stat_there("cost_of", key, stats)?;
        if stats.idx(key).is_some_and(|i| !matches!(stats.def(i).kind, StatKind::Pool { .. })) {
            return Err(format!("cost_of: `{key}` is no pool"));
        }
    }
    Ok(())
}
