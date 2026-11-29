//! `IN14c1` exact tests: [`change_owner`]'s rows and [`OwnerTable::build`] (first placement wins,
//! last plugin wins, counts).

use sf_ids::ActorKey;
use sf_interaction::{ChangeOwner, TagId};
use sf_world::PlacementId;

use crate::owner::{OwnerCounts, OwnerRef, OwnerTable, change_owner};

const FARGOTH: PlacementId = PlacementId(0xfa);

fn placed(id: &str) -> Option<PlacementId> {
    (id == "fargoth").then_some(FARGOTH)
}

fn actor(p: PlacementId) -> ChangeOwner {
    ChangeOwner::Actor(ActorKey(p.0))
}

fn group(f: &str) -> ChangeOwner {
    ChangeOwner::Group(TagId::of(f))
}

#[test]
fn change_owner_rows() {
    // A placed NPC owner is its placement's actor key, whatever its case.
    assert_eq!(change_owner("Fargoth", "", placed), Some(actor(FARGOTH)));
    // `player` is no owner: the faction decides.
    assert_eq!(change_owner("player", "", placed), None);
    assert_eq!(change_owner("PLAYER", "Hlaalu", placed), Some(group("hlaalu")));
    // An NPC never placed: the faction stands in, else no owner.
    assert_eq!(change_owner("ghost_npc", "Fighters Guild", placed), Some(group("fighters guild")));
    assert_eq!(change_owner("ghost_npc", "", placed), None);
    // The faction's case is folded.
    assert_eq!(change_owner("", "FIGHTERS GUILD", placed), change_owner("", "fighters guild", placed));
    assert_eq!(change_owner("", "Fighters Guild", placed), Some(group("fighters guild")));
    // Both set: the NPC wins.
    assert_eq!(change_owner("fargoth", "Hlaalu", placed), Some(actor(FARGOTH)));
    // `\0`-padded subrecord strings.
    assert_eq!(change_owner("fargoth\0\0\0", "", placed), Some(actor(FARGOTH)));
    assert_eq!(change_owner("\0", "Hlaalu\0\0", placed), Some(group("hlaalu")));
    // Nothing set.
    assert_eq!(change_owner("", "", placed), None);
    assert_eq!(change_owner("\0\0", " ", placed), None);
}

fn r<'a>(p: u128, base: &'a str, is_npc: bool, owner: &'a str, faction: &'a str) -> OwnerRef<'a> {
    OwnerRef { placement: PlacementId(p), base, is_npc, owner, faction }
}

#[test]
fn owner_table_build() {
    let refs = [
        // Fargoth placed twice: his first placement (1) is the owner key.
        r(1, "Fargoth", true, "", ""),
        r(2, "fargoth", true, "", ""),
        r(3, "chest_small_01", false, "fargoth", "Hlaalu"),
        // A faction crate, and one owned by an NPC never placed (falls back to its faction).
        r(4, "crate_01", false, "", "Hlaalu"),
        r(5, "crate_01", false, "ghost_npc", "Fighters Guild"),
        // Unplaced NPC, no faction: unowned (still counted as unplaced).
        r(6, "barrel_01", false, "ghost_npc", ""),
        // The player's own and an unowned ref.
        r(7, "barrel_01", false, "player", ""),
        r(8, "barrel_01", false, "", ""),
        // A later plugin edits ref 4 (now Fargoth's) and clears ref 5's owner.
        r(4, "crate_01", false, "Fargoth\0", ""),
        r(5, "crate_01", false, "", ""),
        // Another NPC placed once.
        r(9, "vodunius", true, "", ""),
    ];
    let t = OwnerTable::build(refs);
    let want: Vec<(PlacementId, ChangeOwner)> = vec![
        (PlacementId(3), ChangeOwner::Actor(ActorKey(1))),
        (PlacementId(4), ChangeOwner::Actor(ActorKey(1))),
    ];
    assert_eq!(t.owners.into_iter().collect::<Vec<_>>(), want);
    assert_eq!(t.counts, OwnerCounts { actor: 2, faction: 0, unplaced: 1, duplicate_npc_bases: 1 });

    // Without the later edits: the faction crate and the unplaced owner's fallback.
    let t = OwnerTable::build(refs[..8].iter().copied());
    assert_eq!(t.owners.get(&PlacementId(4)), Some(&group("hlaalu")));
    assert_eq!(t.owners.get(&PlacementId(5)), Some(&group("fighters guild")));
    assert_eq!(t.owners.len(), 3);
    assert_eq!(t.counts, OwnerCounts { actor: 1, faction: 2, unplaced: 2, duplicate_npc_bases: 1 });

    // Same input, same table.
    assert_eq!(OwnerTable::build(refs), OwnerTable::build(refs));
}
