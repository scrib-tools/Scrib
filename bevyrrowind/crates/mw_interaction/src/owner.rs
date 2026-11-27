//! Who owns a placed object, for the world changes it causes (`interaction-adapter.md` "Host fills" 2,
//! `IN14c`): a CELL ref's owner (`ANAM`, an NPC id) and faction (`CNAM`) to the one
//! [`ChangeOwner`] of a change, and the load-time [`OwnerTable`] the shell inserts whole into
//! `ChangeOwners`.
//!
//! - **NPC owner**: an NPC id whose base has a placement is that placement's [`ActorKey`] (the game's NPC
//!   key is its placement id, `mw_rpg_bevy` `dialogue::key`). An NPC never placed has no victim to find
//!   (`OpenMW` `isOwned` reaches no actor either): the faction stands in, else no owner. Crime's own
//!   ownership still sees the record owner.
//! - **Faction**: [`ChangeOwner::Group`] of the faction id's lowercase tag.
//! - **Both set**: the NPC wins (a change has one owner; crime keeps both). `player` as owner is no
//!   owner (the player's own things), so the faction decides.
//!
//! Rank (`INDX`) and the lifting global (`BNAM`) are not mapped: [`ChangeOwner`] has neither by design,
//! crime reads them when it judges the change. A home is `None` in Morrowind (no building placement).
//! The core reads no records: the shell walks the merged CELL refs into [`OwnerRef`] rows.

use std::collections::{BTreeMap, HashMap};

use sf_ids::ActorKey;
use sf_interaction::{ChangeOwner, TagId};
use sf_world::PlacementId;

/// The owner id that means "the player's own" (Morrowind's `player` ref id): no owner for a change.
const PLAYER_ID: &str = "player";

/// A record id as CELL subrecords hold it: trimmed, `\0` padding stripped, lowercase.
fn clean(id: &str) -> String {
    id.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_ascii_lowercase()
}

/// The one owner of a change to a ref owned by `owner` (an NPC id, or empty) and `faction` (a faction
/// id, or empty). `npc_placement` maps a lowercase NPC id to its placement (the first one, see
/// [`OwnerTable::build`]); `None` when the NPC is never placed.
pub fn change_owner(
    owner: &str,
    faction: &str,
    npc_placement: impl Fn(&str) -> Option<PlacementId>,
) -> Option<ChangeOwner> {
    let owner = clean(owner);
    if !owner.is_empty()
        && owner != PLAYER_ID
        && let Some(p) = npc_placement(&owner)
    {
        return Some(ChangeOwner::Actor(ActorKey(p.0)));
    }
    let faction = clean(faction);
    (!faction.is_empty()).then(|| ChangeOwner::Group(TagId::of(&faction)))
}

/// One merged CELL ref, as the shell reads it: its placement, base id, whether the base is an NPC
/// record, and its owner and faction fields (empty when absent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerRef<'a> {
    pub placement: PlacementId,
    pub base: &'a str,
    pub is_npc: bool,
    pub owner: &'a str,
    pub faction: &'a str,
}

/// What [`OwnerTable::build`] found, for the shell's log line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnerCounts {
    /// Owned refs whose change owner is an NPC.
    pub actor: usize,
    /// Owned refs whose change owner is a faction (an NPC owner never placed included).
    pub faction: usize,
    /// Refs whose owner NPC is never placed (falls back to the faction, else unowned).
    pub unplaced: usize,
    /// NPC bases placed more than once (owner lookups take the first placement).
    pub duplicate_npc_bases: usize,
}

/// Every owned ref's [`ChangeOwner`], built once at load from the merged refs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnerTable {
    pub owners: BTreeMap<PlacementId, ChangeOwner>,
    pub counts: OwnerCounts,
}

impl OwnerTable {
    /// Builds the table from `refs` in load order (plugin order, then each file's ref order). A
    /// placement listed again (a later plugin's edit of the ref) replaces the earlier row: last plugin
    /// wins. An NPC base's placement is its first in that order.
    #[must_use]
    pub fn build<'a>(refs: impl IntoIterator<Item = OwnerRef<'a>>) -> Self {
        // Merge: one row per placement, at its first position, holding its last version.
        let mut rows: Vec<OwnerRef<'a>> = Vec::new();
        let mut at: HashMap<PlacementId, usize> = HashMap::new();
        for r in refs {
            if let Some(&i) = at.get(&r.placement) {
                rows[i] = r;
            } else {
                at.insert(r.placement, rows.len());
                rows.push(r);
            }
        }
        // NPC base -> first placement, and how many placements each base has.
        let mut npcs: HashMap<String, (PlacementId, usize)> = HashMap::new();
        for r in rows.iter().filter(|r| r.is_npc) {
            npcs.entry(clean(r.base)).and_modify(|e| e.1 += 1).or_insert((r.placement, 1));
        }
        let mut counts =
            OwnerCounts { duplicate_npc_bases: npcs.values().filter(|e| e.1 > 1).count(), ..OwnerCounts::default() };
        let mut owners = BTreeMap::new();
        for r in &rows {
            let owner = clean(r.owner);
            if !owner.is_empty() && owner != PLAYER_ID && !npcs.contains_key(&owner) {
                counts.unplaced += 1;
            }
            let Some(o) = change_owner(r.owner, r.faction, |id| npcs.get(id).map(|e| e.0)) else { continue };
            match o {
                ChangeOwner::Actor(_) => counts.actor += 1,
                ChangeOwner::Group(_) => counts.faction += 1,
            }
            owners.insert(r.placement, o);
        }
        Self { owners, counts }
    }
}
