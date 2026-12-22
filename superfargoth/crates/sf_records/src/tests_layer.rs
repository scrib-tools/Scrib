//! [`RecordDb::over`]: a layer of records made while the program runs, over the shared content.

use serde::{Deserialize, Serialize};

use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Gizmo {
    name: String,
    size: u32,
}

/// A kind without serde: it can be defined, not copied.
#[derive(Debug, PartialEq)]
struct Opaque(u32);

fn gizmo(name: &str, size: u32) -> Gizmo {
    Gizmo { name: name.into(), size }
}

fn id(id: &str) -> RecordId {
    RecordId::new(id)
}

/// `a`, `b`, `c` of sizes 1, 2, 3 and one opaque record.
fn base() -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    db.register_serde::<Gizmo>("gizmo").unwrap();
    db.register::<Opaque>("opaque").unwrap();
    let src = db.add_source("content", &[]);
    for (n, size) in [("a", 1), ("b", 2), ("c", 3)] {
        db.define(src, id(n), gizmo(n, size)).unwrap();
    }
    db.define(src, id("o"), Opaque(7)).unwrap();
    Arc::new(db)
}

fn layer(base: &Arc<RecordDb>) -> (RecordDb, SourceId) {
    let mut db = RecordDb::over(base.clone());
    let src = db.add_source("play", &[]);
    (db, src)
}

fn listed(db: &RecordDb) -> Vec<(String, u32)> {
    db.iter::<Gizmo>().map(|(i, g)| (i.as_str().to_owned(), g.size)).collect()
}

fn pairs(of: &[(&str, u32)]) -> Vec<(String, u32)> {
    of.iter().map(|&(n, s)| (n.to_owned(), s)).collect()
}

#[test]
fn a_layer_reads_through_to_its_base() {
    let base = base();
    let (db, src) = layer(&base);
    assert_eq!(db.get::<Gizmo>(&id("a")), Some(&gizmo("a", 1)));
    assert!(std::ptr::eq(db.get::<Gizmo>(&id("a")).unwrap(), base.get::<Gizmo>(&id("a")).unwrap()), "the base's own record, no copy");
    assert_eq!(db.get::<Gizmo>(&id("nope")), None);
    assert_eq!((db.len::<Gizmo>(), db.is_empty::<Gizmo>(), db.kind_names()), (3, false, vec!["gizmo", "opaque"]));
    assert!(db.is_serde_kind("gizmo") && !db.is_serde_kind("opaque"));
    assert_eq!(db.value_of("gizmo", &id("b")).unwrap(), base.value_of("gizmo", &id("b")).unwrap());
    assert_eq!(db.fingerprint("gizmo", &id("b")).unwrap(), base.fingerprint("gizmo", &id("b")).unwrap());
    assert_eq!(db.history_of("gizmo", &id("b")).unwrap().unwrap().len(), 1);
    assert_eq!(listed(&db), listed(&base));
    assert_eq!((db.source(SourceId(0)).name.as_str(), db.source(src).name.as_str()), ("content", "play"), "its source comes after the base's");
    assert!(matches!(db.value_of("nope", &id("b")), Err(RecordError::UnknownKind(_))));
}

#[test]
fn a_layers_record_wins() {
    let base = base();
    let (mut db, src) = layer(&base);
    let value = base.value_of("gizmo", &id("c")).unwrap().unwrap();
    db.define_value(src, "gizmo", id("new"), &value).unwrap();
    db.define(src, id("b"), gizmo("b", 20)).unwrap();
    assert_eq!(db.get::<Gizmo>(&id("new")), Some(&gizmo("c", 3)));
    assert_eq!(db.get::<Gizmo>(&id("b")), Some(&gizmo("b", 20)));
    assert_eq!(db.len::<Gizmo>(), 4);
    let entry = db.entry::<Gizmo>(&id("b")).unwrap();
    assert_eq!((entry.defined_by(), entry.history.len()), (Some(src), 2), "the content's touch stays in the history");
    // Bad values write nothing.
    assert!(db.define_value(src, "gizmo", id("bad"), &Value::Bool(true)).is_err());
    assert!(matches!(db.define_value(src, "opaque", id("bad"), &Value::Unit), Err(RecordError::NotSerde(_))));
    assert_eq!((db.len::<Gizmo>(), db.len::<Opaque>()), (4, 1));
}

#[test]
fn a_layer_patches_a_copy() {
    let base = base();
    let (mut db, src) = layer(&base);
    let set = |path: &str| [PatchOp::Set { path: path.into(), value: Value::U64(9) }];
    db.patch_value(src, "gizmo", &id("a"), &set("size")).unwrap();
    db.patch::<Gizmo>(src, &id("b"), |g| g.size += 10).unwrap();
    db.upsert(src, id("c"), || gizmo("other", 0), |g: &mut Gizmo| g.size += 10).unwrap();
    db.upsert(src, id("d"), || gizmo("d", 4), |g: &mut Gizmo| g.size += 10).unwrap();
    assert_eq!(listed(&db), pairs(&[("a", 9), ("b", 12), ("c", 13), ("d", 4)]));
    assert_eq!(db.entry::<Gizmo>(&id("a")).unwrap().history.len(), 2);
    // Failures leave the layer as it was: a missing record, a missing field, a kind that can't be copied.
    let (mut db, src) = layer(&base);
    assert!(matches!(db.patch_value(src, "gizmo", &id("nope"), &set("size")), Err(RecordError::PatchMissing { .. })));
    assert!(matches!(db.patch::<Gizmo>(src, &id("nope"), |_| ()), Err(RecordError::PatchMissing { .. })));
    assert!(matches!(db.patch_value(src, "gizmo", &id("a"), &set("colour")), Err(RecordError::Path { .. })));
    assert!(matches!(db.patch::<Opaque>(src, &id("o"), |o| o.0 = 1), Err(RecordError::NotSerde(_))));
    assert_eq!((db.entry::<Gizmo>(&id("a")).unwrap().history.len(), db.get::<Opaque>(&id("o"))), (1, Some(&Opaque(7))));
    assert_eq!(listed(&db), listed(&base));
}

#[test]
fn a_layer_delete_hides_the_base() {
    let base = base();
    let (mut db, src) = layer(&base);
    db.delete::<Gizmo>(src, id("b")).unwrap();
    db.delete_by_name(src, "opaque", id("o")).unwrap();
    assert_eq!((db.get::<Gizmo>(&id("b")), db.len::<Gizmo>(), db.len::<Opaque>()), (None, 2, 0));
    assert_eq!((db.value_of("gizmo", &id("b")).unwrap(), db.fingerprint("gizmo", &id("b")).unwrap()), (None, None));
    assert_eq!(listed(&db), pairs(&[("a", 1), ("c", 3)]));
    assert!(matches!(db.patch::<Gizmo>(src, &id("b"), |_| ()), Err(RecordError::PatchMissing { .. })));
    db.define(src, id("b"), gizmo("again", 5)).unwrap();
    assert_eq!((db.len::<Gizmo>(), listed(&db)), (3, pairs(&[("a", 1), ("b", 5), ("c", 3)])));
}

#[test]
fn iter_lists_each_record_once() {
    let base = base();
    let (mut db, src) = layer(&base);
    db.define(src, id("z"), gizmo("z", 9)).unwrap();
    db.define(src, id("b"), gizmo("b", 20)).unwrap();
    assert_eq!(listed(&db), pairs(&[("a", 1), ("b", 20), ("c", 3), ("z", 9)]), "the base's order, then the new ones");
    // A layer over a layer.
    let (mut top, src) = layer(&Arc::new(db));
    top.define(src, id("z"), gizmo("z", 90)).unwrap();
    top.delete::<Gizmo>(src, id("a")).unwrap();
    top.define(src, id("y"), gizmo("y", 8)).unwrap();
    assert_eq!(listed(&top), pairs(&[("b", 20), ("c", 3), ("z", 90), ("y", 8)]));
    assert_eq!(top.len::<Gizmo>(), 4);
}

#[test]
fn writing_a_layer_leaves_the_base_alone() {
    let base = base();
    let state = |db: &RecordDb| (listed(db), db.sources().len(), db.conflict_report().total_live());
    let before = state(&base);
    let (mut db, src) = layer(&base);
    db.define(src, id("a"), gizmo("a", 100)).unwrap();
    db.define(src, id("n"), gizmo("n", 100)).unwrap();
    db.patch::<Gizmo>(src, &id("b"), |g| g.size = 100).unwrap();
    db.delete::<Gizmo>(src, id("c")).unwrap();
    assert_eq!(state(&base), before);
    assert_eq!(db.conflict_report().total_live(), before.2, "the report is about the content");
    assert_eq!(Arc::strong_count(&base), 2, "shared, not copied");
}

#[test]
fn a_layer_keeps_its_bases_kinds() {
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Fresh(u8);
    let (mut db, src) = layer(&base());
    db.register_serde::<Gizmo>("gizmo").unwrap();
    assert!(matches!(db.register_serde::<Fresh>("gizmo"), Err(RecordError::DuplicateKindName(_))));
    assert!(matches!(db.add_serde_codec::<Opaque2>("opaque"), Err(RecordError::DuplicateKindName(_))));
    assert_eq!(db.get::<Gizmo>(&id("a")), Some(&gizmo("a", 1)), "registering again hides nothing");
    db.register_serde::<Fresh>("fresh").unwrap();
    db.define(src, id("f"), Fresh(1)).unwrap();
    assert_eq!((db.get(&id("f")), db.kind_names()), (Some(&Fresh(1)), vec!["fresh", "gizmo", "opaque"]));
}

#[derive(Serialize, Deserialize)]
struct Opaque2;
