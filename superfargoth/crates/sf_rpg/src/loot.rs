//! Loot lists (rpg.md "Loot lists"): what a chest, a body or a trader holds, drawn from weighted, nested lists that are text
//! files. The record is [`LootData`] (`sf.rpg.loot`); [`LootTables`] is what a load makes of them, checked, so that a draw
//! cannot fail and always ends.
//!
//! A draw is a pure function of the tables, the level, the facts and a seed: the same after a load and on every machine. Each
//! list draws from a stream of its own, so what one list gains does not move what its neighbours give.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId, SourceId, Touch, paths_overlap};

use crate::rules::{Condition, FactKey, FactResolver, FactTable, FactValue};

/// The record kind of [`LootData`].
pub const LOOT_RECORD: &str = "sf.rpg.loot";

/// Entries one draw looks at before it stops: lists that multiply each other cannot hang the game.
// tunables: const (capacity: a guard no sensible list reaches)
const MAX_ROLLS: u32 = 4096;

/// A list in file form.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LootData {
    /// How often it is drawn from, from the first to the second number.
    #[serde(default)]
    pub rolls: Times,
    /// Of a hundred draws, how many give nothing.
    #[serde(default)]
    pub nothing: f32,
    #[serde(default)]
    pub pick: Pick,
    /// All must hold, or the list gives nothing.
    #[serde(default)]
    pub when: Vec<String>,
    /// By a name of their own, so that a mod adds, changes or removes one of them.
    #[serde(default)]
    pub entries: BTreeMap<String, LootEntry>,
}

/// What one draw takes of the entries that fit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pick {
    /// One of them, by weight.
    #[default]
    One,
    /// Each of them.
    All,
    /// One, by weight, of those with the highest `level`.
    Highest,
}

/// From the first to the second number, both included, each as likely.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Times(pub u32, pub u32);

impl Default for Times {
    fn default() -> Self {
        Self(1, 1)
    }
}

/// One line of a list: an `item` or another `list`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LootEntry {
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default)]
    pub list: Option<String>,
    /// How many of the item, or how often the other list is drawn from.
    #[serde(default)]
    pub count: Times,
    /// Against the weights of the others; 0 is as if it were not there.
    #[serde(default = "one")]
    pub weight: u32,
    /// From this level on.
    #[serde(default)]
    pub level: u32,
    /// All must hold, or it is as if it were not there.
    #[serde(default)]
    pub when: Vec<String>,
}

fn one() -> u32 {
    1 // tunables: const (a record field's default: as likely as any other)
}

/// Registers [`LOOT_RECORD`].
///
/// # Errors
/// A kind of that name that is there already.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<LootData>(LOOT_RECORD)
}

/// A list or an entry that was left out, or a list too large to be drawn whole, and why. Shown: kind, record, field, cure
/// and source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LootIssue {
    pub id: RecordId,
    pub message: String,
    /// The content source that wrote what is wrong.
    pub by: String,
    /// Nothing was left out: it only may give less than it asks for, so a host tells it and goes on.
    pub harmless: bool,
}

impl fmt::Display for LootIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{LOOT_RECORD} `{}`: {} (written by {})", self.id, self.message, self.by)
    }
}

#[derive(Clone, Debug)]
enum Gives {
    Item(RecordId),
    /// An index of [`LootTables::lists`].
    List(usize),
}

#[derive(Clone, Debug)]
struct Entry {
    /// Its key in the file; the entries of a list are in this order.
    name: String,
    gives: Gives,
    count: Times,
    weight: u32,
    level: u32,
    when: Condition,
}

#[derive(Clone, Debug, Default)]
struct List {
    rolls: Times,
    nothing: f32,
    pick: Pick,
    when: Condition,
    entries: Vec<Entry>,
}

/// Every list of a load, ready to draw from.
#[derive(Clone, Debug, Default)]
pub struct LootTables {
    lists: Vec<List>,
    by_id: HashMap<RecordId, usize>,
    facts: FactTable,
}

/// What a draw is asked about.
pub struct LootAsk<'a> {
    /// The level the entries' `level` is held against.
    pub level: u32,
    /// The value of a fact of [`LootTables::facts`].
    pub facts: &'a mut dyn FnMut(FactKey) -> FactValue,
    /// [`seed`] of what is filled.
    pub seed: u64,
}

impl LootTables {
    /// Reads the lists of `db`. `item` says which items there are, `resolver` which fact names the game adds. What names
    /// nothing, and an entry that closes a ring of lists, is left out and told; of a ring the entry that was written last.
    #[must_use]
    pub fn build(db: &RecordDb, item: impl Fn(&RecordId) -> bool, resolver: &dyn FactResolver) -> (Self, Vec<LootIssue>) {
        let mut out = Self::default();
        let mut issues = Vec::new();
        let mut tell = |id: &RecordId, by: SourceId, message: String| issues.push(LootIssue { id: id.clone(), message, by: db.source(by).name.clone(), harmless: false });
        let mut read = Vec::new();
        for (id, data) in db.iter::<LootData>() {
            match out.head(data, resolver) {
                Ok(list) => {
                    out.by_id.insert(id.clone(), out.lists.len());
                    out.lists.push(list);
                    read.push((id, data));
                }
                Err((field, message)) => tell(id, writer(db, id, field), format!("{field}{message}")),
            }
        }
        // In the order they were written, so that a ring costs the source that closed it its entry, not the one before.
        let mut entries: Vec<_> = read
            .iter()
            .enumerate()
            .flat_map(|(at, (id, data))| data.entries.iter().map(move |(name, entry)| (writer(db, id, &format!("entries.{name}.list")), at, name, entry)))
            .collect();
        entries.sort_by_key(|(by, ..)| *by);
        for (by, at, name, entry) in entries {
            let id = read[at].0;
            match out.entry(entry, &item, resolver) {
                Ok(Entry { gives: Gives::List(to), weight: 1.., .. }) if out.reaches(to, at) => {
                    tell(id, by, format!("entries.{name}: `{}` leads back to this list; one of them must not name the other", read[to].0));
                }
                Ok(entry) => out.lists[at].entries.push(Entry { name: name.clone(), ..entry }),
                Err((field, message)) => tell(id, writer(db, id, &format!("entries.{name}{field}")), format!("entries.{name}{field}{message}")),
            }
        }
        out.lists.iter_mut().for_each(|l| l.entries.sort_by(|a, b| a.name.cmp(&b.name)));
        let mut looks = vec![None; out.lists.len()];
        for (at, (id, _)) in read.iter().enumerate() {
            let most = out.most_looks(at, &mut looks);
            let inner = out.lists[at].entries.iter().any(|e| matches!(e.gives, Gives::List(l) if looks[l] > Some(MAX_ROLLS.into())));
            if most > MAX_ROLLS.into() && !inner {
                let by = db.entry::<LootData>(id).expect("a list of this load").last_touched_by();
                let message = format!("may take {most} draws at once with the lists it names; after {MAX_ROLLS} it gives what it has by then");
                issues.push(LootIssue { id: (*id).clone(), message, by: db.source(by).name.clone(), harmless: true });
            }
        }
        (out, issues)
    }

    /// A list without its entries.
    fn head(&mut self, data: &LootData, resolver: &dyn FactResolver) -> Result<List, Wrong> {
        ordered(data.rolls).map_err(|e| ("rolls", e))?;
        if !(0.0..=100.0).contains(&data.nothing) {
            return Err(("nothing", format!(": must be from 0 to 100, not {}", data.nothing)));
        }
        let when = self.when(&data.when, resolver).map_err(|e| ("when", e))?;
        Ok(List { rolls: data.rolls, nothing: data.nothing, pick: data.pick, when, entries: Vec::new() })
    }

    fn entry(&mut self, data: &LootEntry, item: &dyn Fn(&RecordId) -> bool, resolver: &dyn FactResolver) -> Result<Entry, Wrong> {
        ordered(data.count).map_err(|e| (".count", e))?;
        let gives = match (&data.item, &data.list) {
            (Some(id), None) => Some(RecordId::new(id)).filter(|id| item(id)).map(Gives::Item).ok_or_else(|| (".item", format!(": there is no item `{id}`")))?,
            (None, Some(id)) => self.by_id.get(&RecordId::new(id)).copied().map(Gives::List).ok_or_else(|| (".list", format!(": there is no list `{id}`")))?,
            _ => return Err(("", ": names an `item` or a `list`, one of the two".to_owned())),
        };
        let when = self.when(&data.when, resolver).map_err(|e| (".when", e))?;
        Ok(Entry { name: String::new(), gives, count: data.count, weight: data.weight, level: data.level, when })
    }

    fn when(&mut self, texts: &[String], resolver: &dyn FactResolver) -> Result<Condition, String> {
        Condition::parse_all(texts, &mut self.facts, resolver).map_err(|(i, e)| format!("[{i}] `{}`: {e}", texts[i]))
    }

    /// Whether list `from` is `to` or draws from it, over any number of lists. What has weight 0 is never drawn.
    fn reaches(&self, from: usize, to: usize) -> bool {
        let (mut seen, mut next) = (vec![false; self.lists.len()], vec![from]);
        while let Some(at) = next.pop() {
            if at == to {
                return true;
            }
            if !std::mem::replace(&mut seen[at], true) {
                next.extend(self.lists[at].entries.iter().filter(|e| e.weight > 0).filter_map(|e| if let Gives::List(l) = e.gives { Some(l) } else { None }));
            }
        }
        false
    }

    /// The most looks (`MAX_ROLLS`) one draw from list `at` can take; no ring of lists is left.
    fn most_looks(&self, at: usize, known: &mut [Option<u64>]) -> u64 {
        if let Some(n) = known[at] {
            return n;
        }
        let list = &self.lists[at];
        let each = list.entries.iter().filter(|e| e.weight > 0).map(|e| match e.gives {
            Gives::List(l) => u64::from(e.count.1).saturating_mul(self.most_looks(l, known)),
            Gives::Item(_) => 0,
        });
        let inner = if list.pick == Pick::All { each.fold(0, u64::saturating_add) } else { each.max().unwrap_or_default() };
        let n = u64::from(list.rolls.1).saturating_mul(inner.saturating_add(1)).saturating_add(1);
        known[at] = Some(n);
        n
    }

    /// Which list asks for which fact, for a host that wants to refuse what it cannot answer.
    #[must_use]
    pub fn asks(&self) -> Vec<(&RecordId, FactKey)> {
        let mut out = Vec::new();
        for (id, at) in &self.by_id {
            let list = &self.lists[*at];
            let mut keys = Vec::new();
            std::iter::once(&list.when).chain(list.entries.iter().map(|e| &e.when)).for_each(|c| c.keys(&mut keys));
            out.extend(keys.into_iter().map(|k| (id, k)));
        }
        out.sort();
        out.dedup();
        out
    }

    /// The facts the conditions name.
    #[must_use]
    pub fn facts(&self) -> &FactTable {
        &self.facts
    }

    #[must_use]
    pub fn contains(&self, list: &RecordId) -> bool {
        self.by_id.contains_key(list)
    }

    /// Draws from `list`: the items in the order they were first drawn, each once with its number. A list that is not there
    /// gives nothing.
    pub fn draw(&self, list: &RecordId, ask: &mut LootAsk<'_>) -> Vec<(RecordId, u32)> {
        let (mut out, mut left) = (Vec::new(), MAX_ROLLS);
        if let Some(at) = self.by_id.get(list) {
            self.draw_from(*at, Times::default(), &mut Stream(ask.seed), ask, &mut left, &mut out);
        }
        out
    }

    fn draw_from(&self, at: usize, times: Times, parent: &mut Stream, ask: &mut LootAsk<'_>, left: &mut u32, out: &mut Vec<(RecordId, u32)>) {
        let list = &self.lists[at];
        // Its own stream, taken whether it gives anything or not.
        let mut dice = Stream(parent.next());
        if !list.when.holds(ask.facts) {
            return;
        }
        let fits: Vec<&Entry> = list.entries.iter().filter(|e| e.weight > 0 && e.level <= ask.level && e.when.holds(ask.facts)).collect();
        let highest = fits.iter().map(|e| e.level).max().unwrap_or_default();
        let among: Vec<&Entry> = fits.into_iter().filter(|e| list.pick != Pick::Highest || e.level == highest).collect();
        for _ in 0..dice.times(times) {
            // A list that is never drawn from (`rolls: (0, 0)`) counts too.
            let Some(rest) = left.checked_sub(1) else { return };
            *left = rest;
            for _ in 0..dice.times(list.rolls) {
                let Some(rest) = left.checked_sub(1) else { return };
                *left = rest;
                if dice.percent() < list.nothing {
                    continue;
                }
                match list.pick {
                    Pick::All => among.iter().for_each(|e| self.give(e, &mut dice, ask, left, out)),
                    Pick::One | Pick::Highest => {
                        if let Some(e) = dice.weighted(&among) {
                            self.give(e, &mut dice, ask, left, out);
                        }
                    }
                }
            }
        }
    }

    fn give(&self, entry: &Entry, dice: &mut Stream, ask: &mut LootAsk<'_>, left: &mut u32, out: &mut Vec<(RecordId, u32)>) {
        match &entry.gives {
            Gives::List(at) => self.draw_from(*at, entry.count, dice, ask, left, out),
            Gives::Item(item) => {
                let count = dice.times(entry.count);
                match out.iter_mut().find(|(has, _)| has == item) {
                    Some((_, n)) => *n = n.saturating_add(count),
                    None if count > 0 => out.push((item.clone(), count)),
                    None => {}
                }
            }
        }
    }
}

/// A field, as it goes on from the record's or the entry's name, and what is wrong with it.
type Wrong = (&'static str, String);

/// The source that wrote `field` of list `id` last.
fn writer(db: &RecordDb, id: &RecordId, field: &str) -> SourceId {
    let entry = db.entry::<LootData>(id).expect("a list of this load");
    let wrote = |t: &&Touch| t.fields.as_ref().is_none_or(|all| all.iter().any(|f| paths_overlap(f, field)));
    entry.history.iter().rev().find(wrote).map_or_else(|| entry.last_touched_by(), |t| t.source)
}

fn ordered(Times(low, high): Times) -> Result<(), String> {
    if low <= high { Ok(()) } else { Err(format!(": goes from {low} down to {high}; the lower one comes first")) }
}

/// The seed of one draw from the numbers that tell it from every other: the game's own, the chest's id, how often it was
/// filled before.
#[must_use]
pub fn seed(words: &[u64]) -> u64 {
    words.iter().fold(GOLDEN, |h, w| mix(h ^ w).wrapping_add(GOLDEN))
}

// tunables: const (maths: splitmix64's increment)
const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

/// splitmix64's finalizer.
fn mix(mut z: u64) -> u64 {
    // tunables: const (maths: splitmix64 constants)
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    // tunables: const (maths: splitmix64 constants)
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A splitmix64 stream.
pub(crate) struct Stream(pub(crate) u64);

impl Stream {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(GOLDEN);
        mix(self.0)
    }

    /// 0 to `n` - 1; `n` over 0.
    fn below(&mut self, n: u64) -> u64 {
        // The high half of the product: even to within n / 2^64.
        ((u128::from(self.next()) * u128::from(n)) >> 64) as u64
    }

    fn times(&mut self, Times(low, high): Times) -> u32 {
        let more = self.below(u64::from(high.saturating_sub(low)) + 1);
        low.saturating_add(u32::try_from(more).unwrap_or_default())
    }

    /// 0 to under 100.
    pub(crate) fn percent(&mut self) -> f32 {
        // tunables: const (maths: thousandths of a percent, exact in an f32)
        let steps = u32::try_from(self.below(100_000)).unwrap_or_default();
        #[expect(clippy::cast_precision_loss, reason = "below 2^24")]
        let v = steps as f32 / 1000.0;
        v
    }

    fn weighted<'e>(&mut self, among: &[&'e Entry]) -> Option<&'e Entry> {
        let all: u64 = among.iter().map(|e| u64::from(e.weight)).sum();
        if all == 0 {
            return None;
        }
        let mut at = self.below(all);
        among.iter().copied().find(|e| {
            let weight = u64::from(e.weight);
            let here = at < weight;
            at = at.saturating_sub(weight);
            here
        })
    }
}
