//! What an item does by itself (rpg.md "Meters"): the record `sf.effects.item`, whose id is the item's, names the item's meters
//! (`sf_rpg::meter`) and the moments that move them. The moments are those of magic's triggers ([`When`]), no second kind.
//!
//! A host says which moments it answers ([`ItemTables::build`] refuses the rest by name) and calls [`ItemTables::happened`] or
//! [`ItemTables::ticked`] for a stack somebody wears or holds. What a meter comes to is a number the host asks for by name.
//!
//! Not built yet: effects an item gives while worn, and what it casts at a moment for a price.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};
use sf_rpg::meter::{self, MeterChange, MeterData};
use sf_rpg::{Attrs, InventoryError, Loadout, StackId};

use crate::data::{MagicIssue, issue};
use crate::step::ticks_for;
use crate::trigger::When;

/// The record kind of [`ItemData`].
pub const ITEM_RECORD: &str = "sf.effects.item";

/// What one kind of item does, in file form.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemData {
    /// By their names: the attribute that holds where a piece stands.
    #[serde(default)]
    pub meters: BTreeMap<String, MeterData>,
    /// By a name of their own, so that a mod adds, changes or removes one of them.
    #[serde(default)]
    pub changes: BTreeMap<String, ItemChange>,
}

/// At a moment, a meter moves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemChange {
    pub on: When,
    pub meter: String,
    /// Below 0 it empties the meter, above it fills it.
    pub by: f32,
}

/// Registers [`ITEM_RECORD`].
///
/// # Errors
/// A kind of that name that is there already.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ItemData>(ITEM_RECORD)
}

/// One meter that moved.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub item: RecordId,
    pub meter: String,
    pub change: MeterChange,
}

/// The items that do something, as a load leaves them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemTables(BTreeMap<RecordId, ItemData>);

impl ItemTables {
    /// Reads the records of `db`. `is_item`: whether the host has an item of this id. `answers`: whether it tells of this moment.
    /// An item with a mistake does nothing at all, and is named.
    #[must_use]
    pub fn build(db: &RecordDb, is_item: impl Fn(&RecordId) -> bool, answers: impl Fn(When) -> bool) -> (Self, Vec<MagicIssue>) {
        let (mut items, mut issues) = (BTreeMap::new(), Vec::new());
        for (id, data) in db.iter::<ItemData>() {
            let known = if is_item(id) { Ok(()) } else { Err("there is no item of this name".to_owned()) };
            match known.and_then(|()| check(data, &answers)) {
                Ok(()) => _ = items.insert(id.clone(), data.clone()),
                Err(message) => issues.push(issue::<ItemData>(db, ITEM_RECORD, id, message)),
            }
        }
        (Self(items), issues)
    }

    #[must_use]
    pub fn get(&self, item: &RecordId) -> Option<&ItemData> {
        self.0.get(item)
    }

    /// The host's number `name` for a piece of `item` with `attrs`; `None`: no meter of it gives one.
    #[must_use]
    pub fn number(&self, item: &RecordId, attrs: &Attrs, name: &str) -> Option<f32> {
        meter::number(&self.get(item)?.meters, attrs, name)
    }

    /// `on` happened to who wears or holds `stack`: what moved of it.
    ///
    /// # Errors
    /// As [`meter::change`].
    pub fn happened(&self, loadout: &mut Loadout, stack: StackId, on: When) -> Result<Vec<Moved>, InventoryError> {
        self.run(loadout, stack, |when| when == on)
    }

    /// One tick of `dt` seconds passed for `stack`. `Every` keeps to the tick's number, so it is the same on every machine.
    ///
    /// # Errors
    /// As [`meter::change`].
    pub fn ticked(&self, loadout: &mut Loadout, stack: StackId, tick: u64, dt: f32) -> Result<Vec<Moved>, InventoryError> {
        self.run(loadout, stack, |when| matches!(when, When::Every(seconds) if tick.is_multiple_of(u64::from(ticks_for(seconds, dt).max(1)))))
    }

    fn run(&self, loadout: &mut Loadout, stack: StackId, now: impl Fn(When) -> bool) -> Result<Vec<Moved>, InventoryError> {
        let item = loadout.inventory().get(stack).ok_or(InventoryError::NoStack(stack))?.item.clone();
        let mut moved = Vec::new();
        let Some(data) = self.get(&item) else { return Ok(moved) };
        let mut piece = stack;
        for due in data.changes.values().filter(|c| now(c.on)) {
            let Some(change) = meter::change(loadout, piece, &due.meter, &data.meters[&due.meter], due.by)? else { continue };
            moved.push(Moved { item: item.clone(), meter: due.meter.clone(), change });
            // Used up, the piece has no other meters to move.
            let Some(there) = change.stack else { break };
            piece = there;
        }
        Ok(moved)
    }
}

fn check(data: &ItemData, answers: &impl Fn(When) -> bool) -> Result<(), String> {
    let mut ids = BTreeMap::new();
    for (name, meter) in &data.meters {
        meter.check().map_err(|e| format!("meters.{name}.{e}"))?;
        // A piece keeps where it stands under the name's id: two names of one id would share it.
        if let Some(other) = ids.insert(RecordId::new(name), name) {
            return Err(format!("meters.{name}: the same name as `{other}`, capitals do not count"));
        }
    }
    for (name, change) in &data.changes {
        if let When::Every(seconds) = change.on
            && !(seconds.is_finite() && seconds > 0.0)
        {
            return Err(format!("changes.{name}.on: `Every` needs more than 0 seconds"));
        }
        if !answers(change.on) {
            return Err(format!("changes.{name}.on: nothing in this game tells of `{:?}`", change.on));
        }
        if !data.meters.contains_key(&change.meter) {
            return Err(format!("changes.{name}.meter: the item has no meter `{}`", change.meter));
        }
        if !change.by.is_finite() {
            return Err(format!("changes.{name}.by: not a number"));
        }
    }
    Ok(())
}
