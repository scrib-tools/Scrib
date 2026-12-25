//! Start places over a made-up office with two doors out, and an attic with none.

use sf_records::RecordFormat;
use sf_vfs::{MemSource, Vfs};
use tes3::esp::{Cell, CellFlags, Door, FileType, Header, Plugin, Reference, TES3Object, TravelDestination};

use super::*;
use crate::convert::{world_pos, world_transform};

const FRONT: [f32; 3] = [1000.0, 900.0, 64.0];
const CELLAR: [f32; 3] = [-500.0, 200.0, 0.0];
const SOUTH: [f32; 3] = [0.0, 0.0, std::f32::consts::PI];

fn cell(name: &str, doors: &[(u32, &str, &str, [f32; 3])]) -> TES3Object {
    let mut cell = Cell { name: name.into(), ..Cell::default() };
    cell.data.flags = CellFlags::IS_INTERIOR;
    for &(refr_index, id, to, translation) in doors {
        let destination = Some(TravelDestination { translation, rotation: SOUTH, cell: to.into() });
        cell.references.insert((0, refr_index), Reference { refr_index, id: id.into(), destination, ..Reference::default() });
    }
    cell.into()
}

/// The content with `layers` of start records over it, each a mod of its own.
fn db(layers: &[&str]) -> RecordDb {
    let door = |id: &str| Door { id: id.into(), mesh: "d.nif".into(), ..Door::default() }.into();
    let objects = vec![
        Header { file_type: FileType::Esm, ..Header::default() }.into(),
        door("front"),
        door("cellar"),
        cell("Office", &[(1, "cellar", "", CELLAR), (2, "Front", "", FRONT), (3, "front", "Attic", [0.0; 3])]),
        cell("Attic", &[(4, "front", "Office", [0.0; 3])]),
    ];
    let vfs = Vfs::builder().mount(MemSource::new("data").with("Test.esm", Plugin { objects }.save_bytes().unwrap())).build();
    let mut db = mw_records::load(&vfs, &["Test.esm".to_owned()]).unwrap().db;
    register_kinds(&mut db).unwrap();
    for (i, text) in layers.iter().enumerate() {
        let source = db.add_source(format!("mod {i}"), &[]);
        let outcome = sf_records::apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    db
}

fn door_out(cell: &str, door: &str) -> String {
    format!(r#"[define(kind: "mw.start_place", id: "here", value: (at: DoorOut(cell: "{cell}", door: "{door}"), new_game: true))]"#)
}

#[test]
fn a_door_out_starts_at_its_marker_and_a_renamed_one_at_any() {
    let starts = places(&db(&[&door_out("office", "FRONT")]));
    let start = starts.new_game().unwrap();
    assert_eq!((&start.worldspace, start.pose), (&ids::exterior(), world_transform(FRONT, SOUTH, 1.0)));
    // No door of that name: one of the two that lead out, never the one to the attic.
    let any = places(&db(&[&door_out("Office", "gone")])).new_game().unwrap().pose.pos;
    assert!([FRONT, CELLAR].map(world_pos).contains(&any), "{any:?}");
}

#[test]
fn an_exact_place_indoors_or_out() {
    let text = r#"[
        define(kind: "mw.start_place", id: "room", value: (at: Cell(name: "attic", pos: (2.0, 3.0, 1.0), yaw: 180.0))),
        define(kind: "mw.start_place", id: "field", value: (at: Cell(pos: (20.0, -30.0, 5.0)), new_game: true)),
    ]"#;
    let starts = places(&db(&[text]));
    assert_eq!(starts.refused, []);
    let [room, field] = &starts.list[..] else { panic!("{:?}", starts.list) };
    assert_eq!((&room.worldspace, room.pose.pos), (&ids::interior("Attic"), WorldPos::from_f64(DVec3::new(2.0, 1.0, -3.0))));
    // Turned as a marker with the same angle.
    let marker = world_transform([0.0; 3], SOUTH, 1.0).rotation;
    assert!(room.pose.rotation.dot(marker).abs() > 1.0 - 1e-6, "{:?} {marker:?}", room.pose.rotation);
    assert_eq!((&field.worldspace, field.pose.pos), (&ids::exterior(), WorldPos::from_f64(DVec3::new(20.0, 5.0, 30.0))));
    assert_eq!(starts.new_game().unwrap(), field);
}

#[test]
fn a_mod_moves_the_start_or_brings_its_own() {
    let base = door_out("Office", "front");
    let patch = r#"[patch(kind: "mw.start_place", id: "here", set: { "at": Cell(name: "Attic", pos: (0.0, 0.0, 0.0)) })]"#;
    assert_eq!(places(&db(&[&base, patch])).new_game().unwrap().worldspace, ids::interior("Attic"));
    let own = r#"[define(kind: "mw.start_place", id: "a_mods", value: (at: Cell(name: "Attic", pos: (0.0, 0.0, 0.0)), new_game: true))]"#;
    let starts = places(&db(&[&base, own]));
    assert_eq!((starts.list.len(), starts.new_game().unwrap().id.as_str()), (2, "a_mods"));
}

#[test]
fn a_mods_start_that_is_not_there_leaves_the_one_before_it_and_is_named() {
    let bad = r#"[define(kind: "mw.start_place", id: "a_mods", value: (at: Cell(name: "Nowhere", pos: (0.0, 0.0, 0.0)), new_game: true))]"#;
    let starts = places(&db(&[&door_out("Office", "front"), bad]));
    assert_eq!(starts.new_game().unwrap().id.as_str(), "here");
    let [(id, why)] = &starts.passed_over().collect::<Vec<_>>()[..] else { panic!("{:?}", starts.refused) };
    assert!(id.as_str() == "a_mods" && why.contains("Nowhere"), "{id} {why}");
}

#[test]
fn a_place_that_is_not_there_is_an_error_that_names_it() {
    for (layer, says) in [(door_out("Nowhere", "front"), "Nowhere"), (door_out("Attic", "front"), "Attic")] {
        let starts = places(&db(&[&layer]));
        assert!(starts.list.is_empty() && starts.refused.len() == 1);
        let why = starts.new_game().unwrap_err();
        assert!(why.contains(says) && why.contains("here"), "{why}");
    }
    assert!(places(&db(&[])).new_game().unwrap_err().contains(KIND));
}
