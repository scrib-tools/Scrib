//! Buying spells on `sf_rpg::service`'s list path (services-adapter.md "Spell purchase", slice A5): the seller's spells the
//! player lacks as priced rows ([`spell_entries`]) and the purchase re-checked now ([`spell_purchase`]).
//! [`crate::MwServiceRules`] calls these for `mw.spells` with the host's [`SpellSale`]; the host applies the effects
//! (`mw_rpg_bevy` `dialogue/services.rs`: `Grant` teaches the spell).
//!
//! Ported from `OpenMW` (GPL-3.0) at commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`,
//! `apps/openmw/mwgui/spellbuyingwindow.cpp`: `setPtr` 107-135 (of the seller's spells only the type Spell, for an NPC
//! none its race lists, none the player knows, a stable sort by name without case), `onSpellButtonClick` (the gold into the
//! seller's pool, the list again). The price is [`crate::spell_price`].

use mw_stats::MwGmst;
use sf_records::{RecordDb, RecordId};
use sf_rpg::service::{EntryDetail, EntryId, EntryRefusal, EntryState, LabelRef, ServiceEffect, ServiceEntry};
use tes3::esp::{Npc, Race, Spell, SpellType};

use crate::services::{BarterTerms, SpellPriceIn, spell_price};

/// What the host knows of a spell seller and the player now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpellSale {
    /// The seller's sources that have a cost, with it (`calcSpellCost`); one twice is one row.
    pub stock: Vec<(RecordId, i32)>,
    /// What the player knows, and what is paid for and on its way into the book.
    pub known: Vec<RecordId>,
    /// Of `stock`, what the host cannot make work yet, with why: shown, never sold (BG-450).
    pub idle: Vec<(RecordId, LabelRef)>,
}

/// The label of a spell row's second line: what the spell does. The host words it.
#[must_use]
pub fn spell_effects_label(spell: &RecordId) -> LabelRef {
    LabelRef(RecordId::new(&format!("{}:effects", spell.as_str())))
}

/// The spells `seller` (its record) has for the player, by name, priced with `terms` (the base price without). The row id
/// is the spell's. Affordability is the screen's.
#[must_use]
pub fn spell_entries(
    records: &RecordDb,
    seller: &RecordId,
    sale: &SpellSale,
    terms: Option<BarterTerms>,
    g: &MwGmst,
) -> Vec<ServiceEntry> {
    let terms = BarterTerms::or_base(terms);
    let race = records.get::<Npc>(seller).and_then(|n| records.get::<Race>(&RecordId::new(&n.race)));
    let racial: Vec<RecordId> = race.map_or_else(Vec::new, |r| r.spells.iter().map(|s| RecordId::new(s)).collect());
    let mut rows: Vec<(String, ServiceEntry)> = Vec::new();
    for (id, cost) in &sale.stock {
        let Some(spell) = records.get::<Spell>(id).filter(|s| s.data.spell_type == SpellType::Spell) else { continue };
        if racial.contains(id) || sale.known.contains(id) || rows.iter().any(|(_, e)| e.id.0 == *id) {
            continue;
        }
        let entry = ServiceEntry {
            id: EntryId(id.clone()),
            label: LabelRef(id.clone()),
            detail: EntryDetail::Text(spell_effects_label(id)),
            price: i64::from(spell_price(&SpellPriceIn::new(terms, *cost, g))),
            state: sale.idle.iter().find(|(s, _)| s == id).map_or(EntryState::Available, |(_, why)| EntryState::Refused(why.clone())),
        };
        rows.push((spell.name.to_lowercase(), entry));
    }
    // Stable, as `std::stable_sort`.
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows.into_iter().map(|(_, e)| e).collect()
}

/// Buying row `entry` now: `Pay`, then `Grant` of the spell.
///
/// # Errors
/// [`EntryRefusal::Unknown`]: the seller has no such spell for this player any more, or the player knows it.
/// [`EntryRefusal::Refused`]: nothing would come of casting it.
pub fn spell_purchase(
    records: &RecordDb,
    seller: &RecordId,
    sale: &SpellSale,
    terms: Option<BarterTerms>,
    g: &MwGmst,
    entry: &EntryId,
) -> Result<Vec<ServiceEffect>, EntryRefusal> {
    let rows = spell_entries(records, seller, sale, terms, g);
    let row = rows.into_iter().find(|e| e.id == *entry).ok_or(EntryRefusal::Unknown)?;
    if let EntryState::Refused(why) = row.state {
        return Err(EntryRefusal::Refused(why));
    }
    Ok(vec![ServiceEffect::Pay { amount: row.price }, ServiceEffect::Grant { what: row.id.0 }])
}
