//! Who comes in the night (rest.md "Visitors"): a rest or a wait can be broken off by somebody who comes by. Who, how likely, where
//! and when is a text file, the record [`VisitorData`] (`sf.rpg.visitor`); [`VisitorTables`] is what a load makes of them, checked.
//!
//! A draw is a pure function of the records, the facts, the plan and a seed, as a loot list's: the same after a load. Every
//! record rolls once in each hour from a stream of its own, so one more visitor does not move when the others come.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::loot::{Stream, seed};
use crate::rest::RestPlan;
use crate::rules::{Condition, FactKey, FactResolver, FactTable, FactValue, fnv1a64};

/// The record kind of [`VisitorData`].
pub const VISITOR_RECORD: &str = "sf.rpg.visitor";

/// A visitor in file form.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VisitorData {
    /// The loot list (`sf.rpg.loot`) that says who and how many; none: the place's own list, which the game knows.
    #[serde(default)]
    pub who: Option<String>,
    /// Of a hundred hours, in how many they come.
    pub chance: f32,
    /// They also come while the player only waits.
    #[serde(default)]
    pub awake: bool,
    /// All must hold in the hour they come.
    #[serde(default)]
    pub when: Vec<String>,
    /// How far away they stand when the player wakes, metres: from, to.
    pub away: (f32, f32),
    /// They come to fight, whatever they are like otherwise.
    #[serde(default)]
    pub hostile: bool,
}

/// Registers [`VISITOR_RECORD`].
///
/// # Errors
/// A kind of that name that is there already.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<VisitorData>(VISITOR_RECORD)
}

/// One visitor of a load.
#[derive(Clone, Debug, PartialEq)]
pub struct Visitor {
    pub id: RecordId,
    /// `None`: the place's own list.
    pub who: Option<RecordId>,
    pub chance: f32,
    pub awake: bool,
    pub away: (f32, f32),
    pub hostile: bool,
    when: Condition,
}

/// Every visitor of a load, by id.
#[derive(Clone, Debug, Default)]
pub struct VisitorTables {
    visitors: Vec<Visitor>,
    facts: FactTable,
}

/// A visit that breaks off a rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visit<'a> {
    pub visitor: &'a Visitor,
    /// After this many hours of the plan, 1 to all of them ([`RestPlan::interrupt_at`]).
    pub after: u32,
}

impl VisitorTables {
    /// Reads the visitors of `db`; `list` says which loot lists there are. What is wrong is left out and told.
    #[must_use]
    pub fn build(db: &RecordDb, list: impl Fn(&RecordId) -> bool, resolver: &dyn FactResolver) -> (Self, Vec<String>) {
        let (mut out, mut issues) = (Self::default(), Vec::new());
        for (id, data) in db.iter::<VisitorData>() {
            match out.read(id, data, &list, resolver) {
                Ok(visitor) => out.visitors.push(visitor),
                Err(e) => issues.push(format!("{VISITOR_RECORD} `{id}`: {e}")),
            }
        }
        out.visitors.sort_by(|a, b| a.id.cmp(&b.id));
        (out, issues)
    }

    fn read(&mut self, id: &RecordId, data: &VisitorData, list: &dyn Fn(&RecordId) -> bool, resolver: &dyn FactResolver) -> Result<Visitor, String> {
        if !(0.0..=100.0).contains(&data.chance) {
            return Err(format!("chance: must be from 0 to 100, not {}", data.chance));
        }
        let (near, far) = data.away;
        if !(near > 0.0 && near <= far && far.is_finite()) {
            return Err(format!("away: goes from {near} to {far}; the nearer one comes first, and is over 0"));
        }
        let who = data.who.as_deref().map(RecordId::new);
        if let Some(who) = who.as_ref().filter(|who| !list(who)) {
            return Err(format!("who: there is no list `{who}`"));
        }
        let when = Condition::parse_all(&data.when, &mut self.facts, resolver).map_err(|(i, e)| format!("when[{i}] `{}`: {e}", data.when[i]))?;
        Ok(Visitor { id: id.clone(), who, chance: data.chance, awake: data.awake, away: data.away, hostile: data.hostile, when })
    }

    /// The facts the conditions name.
    #[must_use]
    pub fn facts(&self) -> &FactTable {
        &self.facts
    }

    /// Who breaks off `plan` first, if anybody. `facts` gives a fact's value so many hours after the start; `often` times the
    /// chance of each (1 as the files say); `seed_of` as [`seed`].
    #[must_use]
    pub fn draw(&self, plan: &RestPlan, often: f32, seed_of: u64, facts: &mut dyn FnMut(FactKey, u32) -> FactValue) -> Option<Visit<'_>> {
        let asleep = plan.sleep();
        (1..=plan.hours).find_map(|after| {
            let mut read = |key| facts(key, after);
            let visitor = self.visitors.iter().find(|v| {
                let roll = Stream(seed(&[seed_of, fnv1a64(v.id.as_str().as_bytes()), after.into()])).percent();
                (asleep || v.awake) && roll < v.chance * often && v.when.holds(&mut read)
            })?;
            Some(Visit { visitor, after })
        })
    }
}
