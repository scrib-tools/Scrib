//! `A3b` tests (crime-adapter.md "Jurisdictions (A3b)"; synthetic cells, then the install's settlement table).

use std::collections::BTreeMap;

use sf_crime::{BountyCause, CrimeId, CrimeLedger, JurisdictionId, JurisdictionRules, LawActorView, PlaceView, Recognition};
use sf_ids::ActorKey;
use sf_records::RecordId;
use sf_world::PlacementId;

use crate::{
    MwCellKey, MwCellRow, MwCrimeScriptScope, MwDoor, MwJurisdictionMap, MwJurisdictionRows, MwPrisonMarker, MwResolvedBy,
    MwScriptScope, current_jurisdiction, jurisdiction_id, settlement_of, to_classic, to_modern,
};

fn j(s: &str) -> JurisdictionId {
    jurisdiction_id(s)
}

fn ext(grid: (i32, i32), name: &str, region: &str) -> MwCellRow {
    MwCellRow { grid, name: name.into(), region: Some(region.into()), ..MwCellRow::default() }
}

fn int(name: &str) -> MwCellRow {
    MwCellRow { interior: Some(name.into()), ..MwCellRow::default() }
}

fn guards(mut c: MwCellRow, g: &[(&str, &str)]) -> MwCellRow {
    c.guards = g.iter().map(|(n, f)| ((*n).into(), (*f).into())).collect();
    c
}

fn doors(mut c: MwCellRow, d: Vec<MwDoor>) -> MwCellRow {
    c.doors = d;
    c
}

/// A Morrowind position (units) in the exterior.
fn outside(x: f32, y: f32) -> PlaceView {
    PlaceView { worldspace: Some(mw_world::ids::exterior()), pos: mw_world::convert::world_pos([x, y, 0.0]) }
}

fn marker(place: PlaceView) -> MwPrisonMarker {
    MwPrisonMarker { place, prison: Some("prison".into()) }
}

fn inside(name: &str) -> PlaceView {
    PlaceView { worldspace: Some(mw_world::ids::interior(name)), pos: mw_world::convert::world_pos([0.0; 3]) }
}

const WOLVERINE_GUARD: PlacementId = PlacementId(77);

fn rows() -> MwJurisdictionRows {
    let mut r = MwJurisdictionRows::vanilla();
    r.cells.insert(MwCellKey::Interior("sadrith mora, wolverine hall".into()), j("imperial"));
    r.npcs.insert("wolverine guard".into(), j("imperial"));
    r
}

fn cells() -> Vec<MwCellRow> {
    let mut prison = int("Balmora, Hlaalu Prison Cells");
    prison.prison_markers.push(marker(inside("Balmora, Hlaalu Prison Cells")));
    let mut ebon = ext((1, -13), "Ebonheart", "Ascadian Isles Region");
    ebon.prison_markers.push(marker(outside(8192.0 + 100.0, -13.0 * 8192.0 + 100.0)));
    let mut hla = ext((-6, -5), "Hla Oad", "Bitter Coast Region");
    hla.prison_markers.push(marker(outside(-6.0 * 8192.0 + 50.0, -5.0 * 8192.0 + 50.0)));
    vec![
        guards(ext((-3, -2), "Balmora", "West Gash Region"), &[("hlaalu guard", "Hlaalu"), ("hlaalu guard", "hlaalu"), ("ord", "Temple")]),
        int("Balmora, Council Club"),
        prison,
        guards(ext((3, -10), "Vivec, Foreign Quarter", "Ascadian Isles Region"), &[("ordinator", "Temple")]),
        guards(ext((17, 4), "Sadrith Mora", "Azura's Coast Region"), &[("telvanni guard", "Telvanni"), ("telvanni guard", "Telvanni")]),
        guards(int("Sadrith Mora, Wolverine Hall"), &[("legion guard", "Imperial Legion")]),
        guards(ext((0, 9), "Tietown", "Ashlands Region"), &[("redoran guard", "Redoran"), ("hlaalu guard", "Hlaalu")]),
        ebon,
        hla,
        ext((5, 5), "", "Ascadian Isles Region"),
        ext((-20, 25), "", "Felsaad Coast Region"),
        doors(int("Addamasartus"), vec![MwDoor::Interior("cave two".into())]),
        doors(int("Cave Two"), vec![MwDoor::Interior("addamasartus".into()), MwDoor::Exterior(-3, -2)]),
        doors(int("Sealed Tomb"), vec![]),
        doors(int("Lost Grotto"), vec![MwDoor::Exterior(40, 40)]),
    ]
}

fn map(classic: bool) -> MwJurisdictionMap {
    MwJurisdictionMap::build(rows(), &cells(), classic, |npc| (npc == "wolverine guard").then_some(WOLVERINE_GUARD))
}

fn resolved(m: &MwJurisdictionMap, key: MwCellKey) -> (JurisdictionId, MwResolvedBy) {
    m.cell(&key).cloned().unwrap()
}

fn interior(n: &str) -> MwCellKey {
    MwCellKey::Interior(n.into())
}

#[test]
fn settlement_is_the_name_before_the_comma() {
    assert_eq!(settlement_of("Balmora, Council Club"), "balmora");
    assert_eq!(settlement_of("  Seyda Neen\0"), "seyda neen");
    assert_eq!(settlement_of(""), "");
}

#[test]
fn every_cell_resolves_once_first_hit_wins() {
    use MwResolvedBy::{CellRow, Default, Doors, Guards, RegionRow, SettlementRow};
    let m = map(false);
    let cases = [
        (MwCellKey::Exterior(-3, -2), j("hlaalu"), Guards),
        (interior("balmora, council club"), j("hlaalu"), Guards),
        (MwCellKey::Exterior(3, -10), j("temple"), SettlementRow),
        (MwCellKey::Exterior(17, 4), j("telvanni"), Guards),
        (interior("sadrith mora, wolverine hall"), j("imperial"), CellRow),
        (MwCellKey::Exterior(0, 9), j("hlaalu"), Guards),
        (MwCellKey::Exterior(1, -13), j("imperial"), SettlementRow),
        (MwCellKey::Exterior(-6, -5), j("imperial"), Default),
        (MwCellKey::Exterior(5, 5), j("imperial"), Default),
        (MwCellKey::Exterior(-20, 25), j("solstheim"), RegionRow),
        (interior("addamasartus"), j("hlaalu"), Doors),
        (interior("sealed tomb"), j("imperial"), Default),
        (interior("lost grotto"), j("imperial"), Doors),
    ];
    for (key, want, by) in cases {
        assert_eq!(resolved(&m, key.clone()), (want, by), "{key:?}");
    }
    assert_eq!(m.settlements["sadrith mora"], (j("telvanni"), Guards), "2 Telvanni guards outvote 1 Legion guard");
    assert_eq!(m.settlements["tietown"].0, j("hlaalu"), "a tie goes to the earlier record");
}

#[test]
fn at_is_a_lookup_by_grid_or_interior() {
    let m = map(false);
    assert_eq!(m.at(&outside(-3.0 * 8192.0 + 4000.0, -2.0 * 8192.0 + 10.0)), j("hlaalu"));
    assert_eq!(m.at(&outside(-3.0 * 8192.0 - 1.0, -2.0 * 8192.0 + 10.0)), j("imperial"), "the grid next door has no cell");
    assert_eq!(m.at(&inside("BALMORA, Council Club")), j("hlaalu"), "interior names are case-insensitive");
    assert_eq!(m.at(&inside("Nowhere")), j("imperial"));
    assert_eq!(m.at(&PlaceView { worldspace: None, pos: sf_coords::WorldPos::ORIGIN }), j("imperial"));
    let classic = map(true);
    assert_eq!(classic.at(&inside("Balmora, Council Club")), j("imperial"), "Classic: one bounty");
}

fn guard(actor: u128, groups: &[&str], post: PlaceView) -> LawActorView {
    LawActorView { actor: ActorKey(actor), class: Some(RecordId::new("Guard")), groups: groups.iter().map(|g| RecordId::new(g)).collect(), post }
}

#[test]
fn of_law_npc_then_faction_then_post() {
    let m = map(false);
    let vivec = outside(3.0 * 8192.0 + 5.0, -10.0 * 8192.0 + 5.0);
    let mut citizen = guard(1, &["Hlaalu"], vivec.clone());
    citizen.class = Some(RecordId::new("Commoner"));
    assert_eq!(m.of_law(&citizen), None, "not law");
    citizen.class = None;
    assert_eq!(m.of_law(&citizen), None);
    assert_eq!(m.of_law(&guard(WOLVERINE_GUARD.0, &["Telvanni"], vivec.clone())), Some(j("imperial")), "NPC row first");
    assert_eq!(m.of_law(&guard(2, &["Temple", "Hlaalu"], vivec.clone())), Some(j("hlaalu")), "a faction row");
    assert_eq!(m.of_law(&guard(3, &["Temple"], vivec.clone())), Some(j("temple")), "else its post");
    assert_eq!(map(true).of_law(&guard(2, &["Hlaalu"], vivec)), Some(j("imperial")), "Classic");
}

#[test]
fn jail_is_the_closest_marker_of_the_jurisdiction_else_of_all() {
    let m = map(false);
    let near_ebonheart = outside(8192.0, -13.0 * 8192.0);
    assert_eq!(m.jail_for(&j("hlaalu"), &near_ebonheart).map(|m| &m.place), Some(&inside("Balmora, Hlaalu Prison Cells")), "own marker, other worldspace");
    assert_eq!(m.jail_for(&j("temple"), &near_ebonheart).map(|m| &m.place), Some(&outside(8192.0 + 100.0, -13.0 * 8192.0 + 100.0)), "none: the closest of all");
    let near_hla = outside(-6.0 * 8192.0, -5.0 * 8192.0);
    assert_eq!(m.jail_for(&j("imperial"), &near_hla).map(|m| &m.place), Some(&outside(-6.0 * 8192.0 + 50.0, -5.0 * 8192.0 + 50.0)));
    let empty = MwJurisdictionMap::build(rows(), &[], false, |_| None);
    assert_eq!(empty.jail_for(&j("imperial"), &near_hla), None);
}

#[test]
fn current_jurisdiction_arrest_then_dialogue_then_player() {
    let (a, d, p) = (j("temple"), j("hlaalu"), j("imperial"));
    assert_eq!(current_jurisdiction(Some(&a), Some(&d), &p), a);
    assert_eq!(current_jurisdiction(None, Some(&d), &p), d);
    assert_eq!(current_jurisdiction(None, None, &p), p);
}

#[test]
fn script_scope_and_bounty_stats() {
    let defs = MwJurisdictionRows::vanilla().defs;
    let mut s = MwCrimeScriptScope::default();
    s.0.insert("writ_pardon".into(), MwScriptScope::All);
    s.0.insert("savant".into(), MwScriptScope::Jurisdiction(j("hlaalu")));
    let cur = j("temple");
    assert_eq!(s.targets("TGDiscountScript", &cur, &defs, false), vec![cur.clone()], "no row: the current one");
    assert_eq!(s.targets("Writ_Pardon", &cur, &defs, false).len(), defs.len());
    assert_eq!(s.targets("savant", &cur, &defs, false), vec![j("hlaalu")]);
    assert_eq!(s.targets("writ_pardon", &cur, &defs, true), vec![cur], "Classic: one bounty");
    assert_eq!(defs[0].short(), "imperial");
    assert_eq!((defs[0].bounty_stat(false).as_str(), defs[0].bounty_stat(true).as_str()), ("bounty.imperial", "bounty"));
}

fn cause(crime: u64, tick: u64) -> BountyCause {
    BountyCause {
        crime: CrimeId(crime),
        kind: RecordId::new("mw.crime.theft"),
        reporter: ActorKey(5),
        place: inside("x"),
        item: None,
        recognition: Recognition::Identified,
        tick,
    }
}

#[test]
fn migration_moves_or_sums_with_causes() {
    let one = CrimeLedger { next_id: CrimeId(3), paid_through: CrimeId(1), causes: vec![cause(2, 30)], held: vec![] };
    let m = to_modern(250, one.clone(), j("hlaalu"));
    assert_eq!(m, BTreeMap::from([(j("hlaalu"), (250, one))]), "moves whole to the player's jurisdiction");
    let hlaalu = CrimeLedger { next_id: CrimeId(3), paid_through: CrimeId::NONE, causes: vec![cause(1, 10), cause(2, 30)], held: vec![] };
    let imperial = CrimeLedger { next_id: CrimeId(2), paid_through: CrimeId::NONE, causes: vec![cause(1, 20)], held: vec![(CrimeId(1), 7)] };
    let (bounty, l) = to_classic(BTreeMap::from([(j("hlaalu"), (100, hlaalu)), (j("imperial"), (40, imperial))]));
    assert_eq!(bounty, 140);
    assert_eq!(l.causes, vec![cause(1, 10), cause(3, 20), cause(2, 30)], "ids offset per jurisdiction, tick order");
    assert_eq!((l.next_id, l.paid_through, l.held.len()), (CrimeId(4), CrimeId(3), 0));
}

/// The install's settlement table (crime-adapter.md "Holds"): prints every settlement and how it resolved,
/// and checks the towns the spec names.
#[test]
#[ignore = "needs Morrowind.esm"]
fn install_settlement_table() {
    let Some(db) = crate::tests::install_db() else { return };
    let m = MwJurisdictionMap::from_records(&db, MwJurisdictionRows::vanilla(), false);
    let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (s, (jid, how)) in &m.settlements {
        by.entry(format!("{} {how:?}", jid.0.as_str())).or_default().push(s.clone());
    }
    for (k, v) in &by {
        eprintln!("A3b {k}: {}", v.join(" | "));
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (jid, how) in m.cells.values() {
        *counts.entry(format!("{} {how:?}", jid.0.as_str())).or_default() += 1;
    }
    eprintln!("A3b cells: {counts:?}; prison markers {}", m.prison_markers.len());
    for (jid, mk) in &m.prison_markers {
        eprintln!("A3b prison marker: {} in {} -> {:?}", jid.0.as_str(), mk.place.worldspace.as_ref().map_or("", |w| w.as_str()), mk.prison);
    }
    assert!(m.prison_markers.iter().all(|(_, mk)| mk.prison.is_some()), "every vanilla marker names its prison");
    // MwCrimeScriptScope: the scripts that write the bounty (a full pardon would need a row).
    let writers: Vec<String> = db
        .iter::<tes3::esp::Script>()
        .filter(|(_, s)| {
            let t = s.text.to_ascii_lowercase();
            ["setpccrimelevel", "modpccrimelevel", "payfine", "gotojail"].iter().any(|w| t.contains(w))
        })
        .map(|(_, s)| s.id.clone())
        .collect();
    eprintln!("A3b bounty-writing scripts ({}): {}", writers.len(), writers.join(" | "));
    let infos: Vec<String> = db
        .iter::<tes3::esp::DialogueInfo>()
        .filter(|(_, i)| i.script_text.to_ascii_lowercase().contains("setpccrimelevel"))
        .map(|(_, i)| format!("{}/{}/{}/{}", i.speaker_id, i.speaker_class, i.speaker_faction, i.speaker_cell))
        .collect();
    eprintln!("A3b infos setting the bounty ({}): {}", infos.len(), infos.join(" | "));
    for (town, want) in [("seyda neen", "imperial"), ("balmora", "hlaalu"), ("ald-ruhn", "redoran"), ("hla oad", "hlaalu"),
        ("tel branora", "telvanni"), ("wolverine hall", "imperial"), ("solstheim", "solstheim"), ("suran", "hlaalu"),
        ("sadrith mora", "telvanni"), ("vivec", "temple"), ("mournhold", "mournhold"), ("raven rock", "solstheim")]
    {
        assert_eq!(m.settlements.get(town).map(|s| s.0.clone()), Some(j(want)), "{town}");
    }
}
