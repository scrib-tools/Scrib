//! Made-up textures and surfaces, by the words of made-up records.

use sf_records::{RecordFormat, apply_record_file};

use super::*;
use crate::statics::StaticShape;

/// The records of files read one after the other, each a mod of its own.
fn records(files: &[&str]) -> RecordDb {
    let mut db = RecordDb::new();
    register_surface_kinds(&mut db).unwrap();
    for (i, text) in files.iter().enumerate() {
        let src = db.add_source(format!("mod {i}"), &[]);
        let outcome = apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    db
}

fn words(list: &[(&str, &str)]) -> RecordDb {
    let define = |(id, surface): &(&str, &str)| format!("define(kind: \"sf.surface.texture\", id: {id:?}, value: (surface: {surface:?})),");
    records(&[&format!("[{}]", list.iter().map(define).collect::<String>())])
}

/// A sheet of one triangle per name.
fn sheet(names: &[&str]) -> SurfaceSheet {
    let triangles = (1..).take(names.len()).collect();
    SurfaceSheet { origin: "made up".into(), names: names.iter().map(|n| (*n).to_owned()).collect(), triangles }
}

/// The surface words of textures of these names.
fn surfaces_of(db: &RecordDb, textures: &[&str]) -> Vec<String> {
    let (table, mut names) = (SurfaceTable::default(), SurfaceNames::default());
    table.load(db, &mut names);
    let of = table.surfaces(&sheet(textures));
    (0..).take(textures.len()).map(|t| names.name(of.at(t)).to_owned()).collect()
}

#[test]
fn the_longest_keyword_wins_whatever_the_case() {
    let list = [("zorp", "clonk"), ("TX_Zorp_Goo", "splat"), ("goo", "wobble"), ("orp_", "wrong"), ("zor", "wrong"), ("p_go", "late")];
    let textures = ["tx_zorp", "Tx_ZORP_goo_01", "tx_goo", "tx_frob", "", "xzorp_gx"];
    assert_eq!(surfaces_of(&words(&list), &textures), ["clonk", "splat", "wobble", "default", "default", "wrong"]);
    // Equally long: the first in the alphabet, in whatever order they are written.
    for list in [[("goo", "b"), ("aoo", "a")], [("aoo", "a"), ("goo", "b")]] {
        assert_eq!(surfaces_of(&words(&list), &["goo_aoo"]), ["a"]);
    }
}

#[test]
fn an_odd_keyword_does_no_harm() {
    let long = "z".repeat(100_000);
    let list = [("", "all"), ("  ", "all"), (".*", "all"), ("tx_[a-z]", "all"), ("\0", "all"), (long.as_str(), "all"), ("ö", "umlaut"), ("goo", ""), ("zorp", " clonk ")];
    assert_eq!(surfaces_of(&words(&list), &["tx_zorp", "tx_goo", "tx_ö", "tx  frob"]), ["clonk", "default", "umlaut", "default"]);
}

#[test]
fn a_mod_patches_adds_and_deletes_words() {
    let base = r#"[
        define(kind: "sf.surface.texture", id: "tx_zorp", value: (surface: "clonk")),
        define(kind: "sf.surface.texture", id: "tx_goo", value: (surface: "splat")),
    ]"#;
    let mods = r#"[
        patch(kind: "sf.surface.texture", id: "TX_Zorp", set: { "surface": "boing" }),
        delete(kind: "sf.surface.texture", id: "tx_goo"),
        define(kind: "sf.surface.texture", id: "tx_frob", value: (surface: "ding")),
    ]"#;
    let textures = ["tx_zorp_01", "tx_goo", "tx_frob"];
    assert_eq!(surfaces_of(&records(&[base]), &textures), ["clonk", "splat", "default"]);
    assert_eq!(surfaces_of(&records(&[base, mods]), &textures), ["boing", "default", "ding"]);
}

#[test]
fn new_words_reach_the_shapes_there_are_and_keep_none_alive() {
    let (table, mut names) = (SurfaceTable::default(), SurfaceNames::default());
    let early = table.surfaces(&sheet(&["tx_zorp", "tx_goo"]));
    assert_eq!([early.at(0), early.at(1), early.at(2)], [SurfaceId::DEFAULT; 3], "before any word");
    assert_eq!(table.load(&words(&[("zorp", "clonk")]), &mut names), 1);
    let (late, copy) = (table.surfaces(&sheet(&["tx_goo", "TX_zorp"])), early.clone());
    let read = |names: &SurfaceNames| [early.at(0), early.at(1), late.at(0), late.at(1), copy.at(0)].map(|s| names.name(s).to_owned());
    assert_eq!(read(&names), ["clonk", "default", "default", "clonk", "clonk"]);
    table.load(&words(&[("zorp", "boing"), ("goo", "splat")]), &mut names);
    assert_eq!(read(&names), ["boing", "splat", "splat", "boing", "boing"]);
    table.load(&words(&[]), &mut names);
    assert_eq!(read(&names), ["default"; 5]);

    assert_eq!(table.lock().textures.len(), 2, "a name counts once");
    let weak = Arc::downgrade(late.textures.as_ref().unwrap());
    drop((early, copy, late));
    assert!(weak.upgrade().is_none());
    table.load(&words(&[]), &mut names);
    assert!(table.lock().textures.is_empty());
}

/// Shapes made on other threads while the words change all have the last ones after.
#[test]
fn a_shape_made_while_the_words_change_has_the_new_ones() {
    let (table, mut names) = (SurfaceTable::default(), SurfaceNames::default());
    let arms = [words(&[("zorp", "clonk")]), words(&[("zorp", "boing")])];
    let made: Vec<TriangleSurfaces> = std::thread::scope(|s| {
        let make = |t: usize| {
            let table = &table;
            s.spawn(move || (0..500).map(|i| table.surfaces(&sheet(&[&format!("tx_zorp_{}", (i * 7 + t) % 90)]))).collect::<Vec<_>>())
        };
        let threads = [0, 1, 2].map(make);
        for i in 0..101 {
            table.load(&arms[i % 2], &mut names);
        }
        table.load(&arms[1], &mut names);
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    assert!(made.len() == 1500 && made.iter().all(|m| names.name(m.at(0)) == "boing"));
}

#[test]
fn a_shape_takes_only_as_many_surfaces_as_it_has_triangles() {
    let surfaces = vec![SurfaceId(7); 2];
    let mesh = CollisionMesh { positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0]], triangles: vec![[0, 1, 2], [1, 3, 2]], surfaces };
    let (table, mut names) = (SurfaceTable::default(), SurfaceNames::default());
    table.load(&words(&[("zorp", "clonk")]), &mut names);
    let clonk = names.id("clonk");
    let shape = |list: &[&str]| StaticShape::new(&mesh).unwrap().with_surfaces(table.surfaces(&sheet(list)));
    let read = |s: &StaticShape| [s.surfaces().at(0), s.surfaces().at(1)];
    assert_eq!(read(&shape(&["zorp", "goo"])), [clonk, SurfaceId::DEFAULT]);
    assert_eq!(read(&shape(&["zorp"])), [SurfaceId(7); 2], "another mesh's");
    assert_eq!(read(&shape(&["zorp", "goo", "zorp"])), [SurfaceId(7); 2]);
}
