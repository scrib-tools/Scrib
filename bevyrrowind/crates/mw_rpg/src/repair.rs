//! Merchant repair on `sf_rpg::service`'s list path (services-adapter.md "Merchant repair", slice A6): the player's
//! damaged weapons and armour as priced rows ([`repair_entries`]) and the purchase re-checked now ([`repair_purchase`]).
//! [`crate::MwServiceRules`] calls these for `mw.repair`; the host applies the effects (`mw_rpg_bevy`
//! `dialogue/services.rs`).
//!
//! Ported from `OpenMW` (GPL-3.0) at commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`,
//! `apps/openmw/mwgui/merchantrepair.cpp`: `setPtr` 40-103 (weapons and armour with item health below a non-zero maximum,
//! one price for a stack whatever its count, a stable sort by the row's text without case; ours is the name alone, the
//! price is not part of it), `onRepairButtonClick` 137-162 (full health, restack, the gold into the smith's pool, the
//! list again). The price is [`crate::repair_price`].
//!
//! Full health is no [`ATTR_HEALTH`] attribute: clearing it lets the stack join its undamaged pieces (`restack`), and a
//! worn one keep its id and slot (`sf_rpg::Loadout::set_attr`).

use mw_stats::MwGmst;
use sf_records::{RecordDb, RecordId};
use sf_rpg::service::{EntryDetail, EntryId, EntryRefusal, EntryState, LabelRef, ServiceEffect, ServiceEntry};
use sf_rpg::{Holder, Loadout, PlayerId, StackId};
use tes3::esp::{Armor, Weapon};

use crate::barter::{ATTR_HEALTH, MwItemClass, item_health, trade_item};
use crate::services::{BarterTerms, RepairPriceIn, repair_price};

/// The row id of `player`'s stack ("holder:stack", services.md `EntryId`). Stack ids are never used again, so a row of a
/// stack that is gone names nothing.
pub fn repair_entry(player: PlayerId, stack: StackId) -> EntryId {
    EntryId(RecordId::new(&format!("player{}:{}", player.index(), stack.0)))
}

/// The record name of a weapon or an armour piece, what the rows are sorted by.
fn name<'a>(records: &'a RecordDb, item: &RecordId) -> &'a str {
    records
        .get::<Weapon>(item)
        .map(|w| w.name.as_str())
        .or_else(|| records.get::<Armor>(item).map(|a| a.name.as_str()))
        .unwrap_or_default()
}

/// A stack of damaged pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged<'a> {
    pub stack: StackId,
    pub item: &'a RecordId,
    pub condition: i32,
    pub max: i32,
}

/// The damaged weapons and armour in `loadout`, by name: what a smith and a repair tool can work on.
pub fn damaged<'a>(records: &RecordDb, loadout: &'a Loadout) -> Vec<Damaged<'a>> {
    let mut rows: Vec<(String, Damaged<'a>)> = loadout
        .inventory()
        .stacks()
        .iter()
        .filter_map(|s| {
            let item = trade_item(records, &s.item)?;
            let max = item.max_health.filter(|_| matches!(item.class, MwItemClass::Weapon | MwItemClass::Armor))?;
            let condition = item_health(&s.attrs, max);
            (max > 0 && condition < max)
                .then(|| (name(records, &s.item).to_lowercase(), Damaged { stack: s.id, item: &s.item, condition, max }))
        })
        .collect();
    // Stable, as `std::stable_sort`.
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows.into_iter().map(|(_, d)| d).collect()
}

/// `player`'s damaged weapons and armour, by name, priced with `terms` (the base price without). Affordability is the
/// screen's.
pub fn repair_entries(
    records: &RecordDb,
    player: PlayerId,
    loadout: &Loadout,
    terms: Option<BarterTerms>,
    g: &MwGmst,
) -> Vec<ServiceEntry> {
    let terms = BarterTerms::or_base(terms);
    let value = |item: &RecordId| trade_item(records, item).map_or(0, |i| i.value);
    damaged(records, loadout)
        .into_iter()
        .map(|d| ServiceEntry {
            id: repair_entry(player, d.stack),
            label: LabelRef(d.item.clone()),
            detail: EntryDetail::Item { holder: Holder::Player(player), stack: d.stack, condition: d.condition, max: d.max },
            price: i64::from(repair_price(&RepairPriceIn::new(terms, value(d.item), d.condition, d.max, g))),
            state: EntryState::Available,
        })
        .collect()
}

/// Buying row `entry` now: `Pay`, then `SetAttr` clearing the condition. `Unknown` when the stack is gone or whole.
///
/// # Errors
/// [`EntryRefusal::Unknown`]: no such damaged stack any more.
pub fn repair_purchase(
    records: &RecordDb,
    player: PlayerId,
    loadout: &Loadout,
    terms: Option<BarterTerms>,
    g: &MwGmst,
    entry: &EntryId,
) -> Result<Vec<ServiceEffect>, EntryRefusal> {
    let row = repair_entries(records, player, loadout, terms, g).into_iter().find(|e| e.id == *entry);
    let Some(ServiceEntry { detail: EntryDetail::Item { holder, stack, .. }, price, .. }) = row else {
        return Err(EntryRefusal::Unknown);
    };
    Ok(vec![
        ServiceEffect::Pay { amount: price },
        ServiceEffect::SetAttr { holder, stack, key: RecordId::new(ATTR_HEALTH), value: None },
    ])
}
