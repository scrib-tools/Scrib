//! What comes of a mix (crafting.md "How a mix is worked out").

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use sf_effects::Tag;
use sf_records::{RecordDb, RecordId};

use crate::data::{Combine, CraftIssue, Need, OUTCOME_RECORD, Outcome, PAGE_RECORD, POWER_RECORD, Page, Power, TRAITS_RECORD, Traits, WAY_RECORD, Way, What};

/// Who makes it, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Maker {
    /// 0 to 1.
    pub skill: f32,
    /// The table's factor; 1 without one.
    pub table: f32,
}

impl Default for Maker {
    fn default() -> Self {
        Self { skill: 0.0, table: 1.0 }
    }
}

/// What comes out.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub outcome: RecordId,
    pub item: RecordId,
    /// Pieces.
    pub amount: u32,
    /// What it can do and how strongly, by the power's id.
    pub powers: Vec<(RecordId, f32)>,
}

/// The making records of a load, checked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Making {
    traits: BTreeMap<RecordId, Traits>,
    ways: BTreeMap<RecordId, Way>,
    /// The first that fits comes out.
    outcomes: Vec<(RecordId, Outcome)>,
    /// What a way falls back on ([`Way::otherwise`]): it asks for nothing, so it never comes out by itself, there or elsewhere.
    last: BTreeSet<RecordId>,
    powers: BTreeMap<RecordId, Power>,
    pages: BTreeMap<RecordId, Page>,
}

impl Making {
    /// Reads the records of `db`; a wrong one is left out and named.
    #[must_use]
    pub fn build(db: &RecordDb) -> (Self, Vec<CraftIssue>) {
        let mut issues = Vec::new();
        let mut note = |kind, id: &RecordId, checked: Result<(), String>| match checked {
            Ok(()) => true,
            Err(message) => {
                issues.push(CraftIssue { kind, id: id.clone(), message });
                false
            }
        };
        let mut making = Self::default();
        for (id, traits) in db.iter::<Traits>() {
            if note(TRAITS_RECORD, id, check_traits(traits)) {
                making.traits.insert(id.clone(), traits.clone());
            }
        }
        for (id, power) in db.iter::<Power>() {
            if note(POWER_RECORD, id, check_power(power)) {
                making.powers.insert(id.clone(), power.clone());
            }
        }
        for (id, outcome) in db.iter::<Outcome>() {
            if note(OUTCOME_RECORD, id, check_outcome(outcome)) {
                making.outcomes.push((id.clone(), outcome.clone()));
            }
        }
        making.outcomes.sort_by_cached_key(|(id, o)| {
            let named: u32 = o.needs.iter().filter(|n| n.any.iter().all(|w| matches!(w, What::Item(_)))).map(|n| u32::from(n.count)).sum();
            let asked: u32 = o.needs.iter().map(|n| u32::from(n.count)).sum();
            (Reverse(o.order), Reverse(named), Reverse(asked), id.clone())
        });
        for (id, way) in db.iter::<Way>() {
            if note(WAY_RECORD, id, making.check_way(way)) {
                making.last.extend(way.otherwise.as_deref().map(RecordId::new));
                making.ways.insert(id.clone(), way.clone());
            }
        }
        for (id, page) in db.iter::<Page>() {
            if note(PAGE_RECORD, id, making.check_page(page)) {
                making.pages.insert(id.clone(), page.clone());
            }
        }
        (making, issues)
    }

    fn check_way(&self, way: &Way) -> Result<(), String> {
        if way.least == 0 || way.least > way.places {
            return Err(format!("`least` is {} and `places` {}; at least 1 and at most `places` things go in", way.least, way.places));
        }
        if !numbers([way.quality.0, way.quality.1]) {
            return Err("`quality` is two factors, 0 or more".to_owned());
        }
        let Some(name) = &way.otherwise else { return Ok(()) };
        let id = RecordId::new(name);
        let outcome = self.outcome(&id).ok_or_else(|| format!("`otherwise` names no usable outcome: `{name}`"))?;
        if outcome.needs.is_empty() && outcome.total.is_empty() && outcome.without.is_empty() {
            Ok(())
        } else {
            Err(format!("`otherwise` names `{name}`, which asks for something; it must fit every mix"))
        }
    }

    fn check_page(&self, page: &Page) -> Result<(), String> {
        let way = self.way(&RecordId::new(&page.way)).ok_or_else(|| format!("no way `{}`", page.way))?;
        if way.otherwise.is_none() {
            return Err(format!("`{}` is worked out by the game's own rules; a page cannot tell what comes of it", page.way));
        }
        if !(usize::from(way.least)..=usize::from(way.places)).contains(&page.items.len()) {
            return Err(format!("has {} items; `{}` takes {} to {}", page.items.len(), page.way, way.least, way.places));
        }
        Ok(())
    }

    #[must_use]
    pub fn way(&self, id: &RecordId) -> Option<&Way> {
        self.ways.get(id)
    }

    /// By id.
    pub fn ways(&self) -> impl Iterator<Item = (&RecordId, &Way)> {
        self.ways.iter()
    }

    #[must_use]
    pub fn outcome(&self, id: &RecordId) -> Option<&Outcome> {
        self.outcomes.iter().find(|(o, _)| o == id).map(|(_, o)| o)
    }

    #[must_use]
    pub fn power(&self, id: &RecordId) -> Option<&Power> {
        self.powers.get(id)
    }

    #[must_use]
    pub fn page(&self, id: &RecordId) -> Option<&Page> {
        self.pages.get(id)
    }

    /// What `item` is; `None` when no record says.
    #[must_use]
    pub fn traits(&self, item: &RecordId) -> Option<&Traits> {
        self.traits.get(item)
    }

    /// What an item without a record is: a game that knows it from its own data says so here, before the first mix.
    pub fn insert_traits(&mut self, item: RecordId, traits: Traits) {
        self.traits.entry(item).or_insert(traits);
    }

    /// Whether `item` may go into `way`.
    #[must_use]
    pub fn fits(&self, way: &Way, item: &RecordId) -> bool {
        way.accepts.is_empty() || self.traits(item).is_some_and(|t| way.accepts.iter().any(|a| t.has(a)))
    }

    /// What comes of `items` in `way`: something, as long as the way takes them ([`Way::least`], [`Way::places`]) and works
    /// by these rules. The order of the items does not count.
    #[must_use]
    pub fn mix(&self, way: &RecordId, items: &[RecordId], maker: Maker) -> Option<Made> {
        let data = self.way(way)?;
        let otherwise = RecordId::new(data.otherwise.as_ref()?);
        if !(usize::from(data.least)..=usize::from(data.places)).contains(&items.len()) {
            return None;
        }
        let nothing = Traits::default();
        let things: Vec<Thing<'_>> = items.iter().map(|id| Thing { id, traits: self.traits(id).unwrap_or(&nothing) }).collect();
        let fitting = self.outcomes.iter().find(|(id, o)| !self.last.contains(id) && comes_of(o, way, &things));
        let comes = fitting.or_else(|| self.outcomes.iter().find(|(id, _)| *id == otherwise));
        let (id, outcome) = comes?;
        let quality = (data.quality.0 + (data.quality.1 - data.quality.0) * maker.skill.clamp(0.0, 1.0)) * maker.table.max(0.0);
        Some(Made {
            outcome: id.clone(),
            item: RecordId::new(&outcome.item),
            amount: outcome.amount.saturating_add(more(outcome, &things)).max(1),
            powers: self.powers_of(outcome, &things, quality),
        })
    }

    fn powers_of(&self, outcome: &Outcome, things: &[Thing<'_>], quality: f32) -> Vec<(RecordId, f32)> {
        let can = |p: &Power| p.on.is_empty() || p.on.iter().any(|on| outcome.is.iter().any(|is| on.covers(is)));
        let raw: Vec<(&RecordId, &Power, f32)> =
            self.powers.iter().filter(|(_, p)| can(p)).map(|(id, p)| (id, p, strength(p, things))).filter(|(.., s)| *s > 0.0).collect();
        let clashed = raw.iter().map(|&(id, power, strong)| {
            let Some(clash) = &power.clash else { return (id, power, strong) };
            let others: f32 = raw.iter().filter(|(other, p, _)| *other != id && p.clash.as_ref() == Some(clash)).map(|(.., s)| s).sum();
            (id, power, strong - others)
        });
        clashed
            .filter_map(|(id, power, strong)| {
                let strong = strong * if power.fixed { 1.0 } else { quality };
                let strong = (strong.min(power.most.unwrap_or(f32::MAX)) / power.step).round() * power.step;
                (strong > 0.0 && strong.is_finite()).then(|| (id.clone(), strong))
            })
            .collect()
    }

    /// The traits of `item` that had a part in `powers`.
    #[must_use]
    pub fn part_in(&self, item: &RecordId, powers: &[(RecordId, f32)]) -> Vec<Tag> {
        let Some(traits) = self.traits(item) else { return Vec::new() };
        let used = |tag: &Tag| {
            powers.iter().filter_map(|(id, _)| self.power(id)).any(|p| p.from.iter().map(|s| &s.tag).chain(p.boost.iter().map(|b| &b.tag)).any(|t| t.covers(tag)))
        };
        traits.0.keys().filter(|t| used(t)).cloned().collect()
    }
}

/// One of the things that went in.
#[derive(Clone, Copy)]
struct Thing<'a> {
    id: &'a RecordId,
    traits: &'a Traits,
}

fn total(things: &[Thing<'_>], tag: &Tag) -> f32 {
    things.iter().map(|t| t.traits.of(tag)).sum()
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "whole pieces; a float cast saturates")]
fn more(outcome: &Outcome, things: &[Thing<'_>]) -> u32 {
    outcome.more.as_ref().map_or(0, |per| (total(things, &per.tag) * per.times) as u32)
}

fn comes_of(outcome: &Outcome, way: &RecordId, things: &[Thing<'_>]) -> bool {
    (outcome.ways.is_empty() || outcome.ways.iter().any(|w| RecordId::new(w) == *way))
        && outcome.total.iter().all(|(tag, least)| total(things, tag) >= *least)
        && !outcome.without.iter().any(|tag| things.iter().any(|t| t.traits.has(tag)))
        && answered(&outcome.needs, things)
}

/// Whether the things answer every need at once, each thing one need: a matching by augmenting paths, so a thing that
/// answers two needs goes where it is wanted.
fn answered(needs: &[Need], things: &[Thing<'_>]) -> bool {
    let wants: Vec<&Need> = needs.iter().flat_map(|n| std::iter::repeat_n(n, usize::from(n.count))).collect();
    let mut taken: Vec<Option<usize>> = vec![None; things.len()];
    wants.len() <= things.len() && (0..wants.len()).all(|want| place(want, &wants, things, &mut taken, &mut vec![false; things.len()]))
}

fn place(want: usize, wants: &[&Need], things: &[Thing<'_>], taken: &mut [Option<usize>], tried: &mut [bool]) -> bool {
    for (i, thing) in things.iter().enumerate() {
        let is = wants[want].any.iter().any(|w| match w {
            What::Trait(tag) => thing.traits.has(tag),
            What::Item(id) => RecordId::new(id) == *thing.id,
        });
        if !is || std::mem::replace(&mut tried[i], true) {
            continue;
        }
        if taken[i].is_none_or(|other| place(other, wants, things, taken, tried)) {
            taken[i] = Some(want);
            return true;
        }
    }
    false
}

/// How strong a power is before a clash and the maker; 0 when nothing feeds it.
#[allow(clippy::cast_precision_loss, reason = "a handful of things")]
fn strength(power: &Power, things: &[Thing<'_>]) -> f32 {
    let each = things.iter().map(|t| power.from.iter().map(|s| t.traits.of(&s.tag) * s.times).sum::<f32>());
    let fed = match power.combine {
        Combine::Sum => each.sum(),
        Combine::Mean => each.sum::<f32>() / things.len().max(1) as f32,
        Combine::Most => each.fold(0.0, f32::max),
    };
    if fed <= 0.0 {
        return 0.0;
    }
    let boost: f32 = power.boost.iter().map(|b| total(things, &b.tag) * b.times).sum();
    (fed + power.base) * (1.0 + boost).max(0.0)
}

fn numbers(values: impl IntoIterator<Item = f32>) -> bool {
    values.into_iter().all(|v| v.is_finite() && v >= 0.0)
}

fn check_traits(traits: &Traits) -> Result<(), String> {
    match traits.0.iter().find(|(_, v)| !(v.is_finite() && **v > 0.0)) {
        Some((tag, v)) => Err(format!("`{}` is {v}; a trait is more than 0, or left out", tag.as_str())),
        None => Ok(()),
    }
}

fn check_power(p: &Power) -> Result<(), String> {
    if p.from.is_empty() {
        return Err("`from` is empty; name a trait that feeds it".to_owned());
    }
    // A thing's strengths are above 0, so a source of 0 or less never feeds anything.
    if !p.from.iter().all(|s| s.times.is_finite() && s.times > 0.0) {
        return Err("`times` in `from` is more than 0".to_owned());
    }
    if !p.boost.iter().all(|b| b.times.is_finite()) || !p.base.is_finite() {
        return Err("`base` and `times` in `boost` are numbers".to_owned());
    }
    if !(p.step.is_finite() && p.step > 0.0) {
        return Err("`step` is more than 0".to_owned());
    }
    if p.most.is_some_and(|m| !(m.is_finite() && m > 0.0)) {
        return Err("`most` is more than 0, or left out".to_owned());
    }
    Ok(())
}

fn check_outcome(o: &Outcome) -> Result<(), String> {
    if o.item.is_empty() {
        return Err("`item` is empty; name what comes out".to_owned());
    }
    if o.needs.iter().any(|n| n.any.is_empty() || n.count == 0) {
        return Err("a need names at least one thing in `any`, and a `count` of 1 or more".to_owned());
    }
    if !numbers(o.total.values().copied().chain(o.more.iter().map(|m| m.times))) {
        return Err("`total` and `more` are 0 or more".to_owned());
    }
    Ok(())
}
