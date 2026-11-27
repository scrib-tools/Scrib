//! Who owns each placed object, for the world changes it causes (`interaction-adapter.md` "Host
//! fills" 2, slice `IN14c2`): the merged CELL refs' owner (`ANAM`, an NPC id) and faction (`CNAM`)
//! through `mw_interaction::owner::OwnerTable` into the shell's [`ChangeOwners`], **every** owned ref
//! once at load, never per activation.
//!
//! Bethesda keeps the owner on the reference for its whole life; a resident-only fill would drop it
//! for a break the destruction queue releases after its cell left R0, or for a door, light or crate
//! indexed by another module (`door`, `light`, `index` each write their own `IndexChange`). The
//! table is not saved: it is rebuilt from the records at load. Home stays `None` (vanilla interiors
//! have no building placement). Host only (world changes are the host's, net-ready rule).
//!
//! Log line: `interact: owners: N refs (A actor, F faction, U unplaced owner, D duplicate NPC bases)`.

use bevy_app::App;
use bevy_log::info;
use mw_interaction::owner::{OwnerCounts, OwnerRef, OwnerTable};
use sf_interaction_bevy::{ChangeOwners, ChangeOwnership};
use sf_records::{RecordDb, RecordId, SourceId};
use tes3::esp::{Cell, Npc};

/// The owner table of every merged CELL ref of `db` (the last plugin's version of each ref), walked in
/// `(source, refr_index)` order so an NPC base's placement is its first in load order.
#[must_use]
pub fn table(db: &RecordDb) -> OwnerTable {
    let mut rows: Vec<((u32, u32), OwnerRef<'_>)> = Vec::new();
    for (_, cell) in db.iter::<Cell>() {
        for (&(source, refr_index), r) in &cell.references {
            let file = &db.source(SourceId(source)).name;
            rows.push((
                (source, refr_index),
                OwnerRef {
                    placement: mw_world::ids::placement_id(file, refr_index),
                    base: &r.id,
                    is_npc: db.get::<Npc>(&RecordId::new(&r.id)).is_some(),
                    owner: r.owner.as_deref().unwrap_or(""),
                    faction: r.owner_faction.as_deref().unwrap_or(""),
                },
            ));
        }
    }
    // Stable: a ref listed in two cells (a moved ref) keeps the cells' order.
    rows.sort_by_key(|r| r.0);
    OwnerTable::build(rows.into_iter().map(|r| r.1))
}

/// Builds the owner table of `db` and inserts every owned ref into [`ChangeOwners`] (module docs);
/// returns its counts. The host calls it once, with the other record fills.
pub fn insert_records(app: &mut App, db: &RecordDb) -> OwnerCounts {
    let OwnerTable { owners, counts } = table(db);
    info!(
        "interact: owners: {} refs ({} actor, {} faction, {} unplaced owner, {} duplicate NPC bases)",
        owners.len(),
        counts.actor,
        counts.faction,
        counts.unplaced,
        counts.duplicate_npc_bases,
    );
    let mut table = app.world_mut().get_resource_or_init::<ChangeOwners>();
    for (placement, owner) in owners {
        table.insert(placement, ChangeOwnership { owner: Some(owner), home: None });
    }
    counts
}
