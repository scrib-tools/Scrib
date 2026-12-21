//! `IN48a` interactions as data: overlay of a layer onto a code default (add, replace, remove,
//! `replace`, empty), slot keys, binding precedence and ties, validation issues, the named file form.

use glam::Vec3;
use sf_records::{RecordDb, RecordFormat, RecordId, SourceId, apply_record_file};
use smallvec::{SmallVec, smallvec};

use crate::data::*;
use crate::*;

fn vocab() -> Vocabulary {
    let mut v = Vocabulary::default();
    for (name, label) in [("sit", "Sit"), ("read", "Read"), ("take", "Take"), ("pass", "Pass")] {
        v.add_verb(name, VerbData { label: label.into(), priority: 1, runs: None });
    }
    v.tags.extend(["burning", "child", "npc"].map(String::from));
    v.materials.extend(["wood", "stone"].map(String::from));
    v.families.insert("seat".into());
    v.clip_families.extend(["seat.chair", "seat.stool"].map(String::from));
    v
}

fn slot(verb: &str, x: f32) -> SlotDef {
    SlotDef {
        kind: SlotKind::Pose { family: TagId::of("seat") },
        local: Frame { translation: Vec3::new(x, 0.0, 0.0), ..Frame::default() },
        band: 0.45,
        verb: VerbDef { verb: TagId::of(verb), priority: 0, requires: TagFilter::default() },
        entrances: SmallVec::new(),
        clips: ClipFamily("seat.chair".into()),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: TagFilter::default(),
        group: None,
        queue: None,
    }
}

fn verb(name: &str, priority: i16) -> VerbDef {
    VerbDef { verb: TagId::of(name), priority, requires: TagFilter::default() }
}

fn def(id: &str, slots: Vec<SlotDef>, verbs: SmallVec<[VerbDef; 2]>) -> InteractableDef {
    InteractableDef {
        id: RecordId::new(id),
        slots,
        verbs,
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    }
}

fn chair() -> InteractableDef {
    def("chair_01", vec![slot("sit", 0.0), slot("sit", 1.0)], smallvec![verb("take", 2)])
}

fn slot_data(family: &str, clips: &str) -> SlotData {
    SlotData {
        kind: SlotKindData::Pose { family: family.into() },
        verb: "sit".into(),
        local: Frame::default(),
        band: 0.45,
        priority: 0,
        requires: FilterData::default(),
        entrances: Vec::new(),
        clips: clips.into(),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: FilterData { none: vec!["child".into()], ..FilterData::default() },
        group: None,
        queue: None,
    }
}

fn read_entry() -> VerbEntry {
    VerbEntry { priority: Some(1), requires: Some(FilterData { none: vec!["burning".into()], ..FilterData::default() }) }
}

fn compiled(data: &DefData) -> Layer {
    let (layer, issues) = compile(&RecordId::new("layer"), data, &vocab());
    assert!(issues.is_empty(), "{issues:?}");
    layer
}

#[test]
fn a_layer_adds_a_verb_and_removes_a_slot_keeping_the_rest() {
    let code = chair();
    let data = DefData {
        verbs: [("read".to_owned(), Some(read_entry()))].into(),
        slots: [("sit_0".to_owned(), None)].into(),
        ..DefData::default()
    };
    let out = overlay(Some(&code), &compiled(&data), &code.id, &vocab()).expect("uses left");
    let verbs: Vec<TagId> = out.def.verbs.iter().map(|v| v.verb).collect();
    assert_eq!(verbs, [TagId::of("take"), TagId::of("read")]);
    assert_eq!(out.def.verbs[0], code.verbs[0], "the code verb is untouched");
    assert_eq!(out.def.verbs[1].requires.none.as_slice(), [TagId::of("burning")]);
    assert_eq!(out.def.slots, [code.slots[1].clone()], "sit_0 gone, sit_1 unchanged");
    assert_eq!(out.slot_keys, ["sit_1"]);
    assert_eq!(out.def.id, code.id);
}

#[test]
fn a_verb_entry_without_fields_keeps_the_code_verb_and_none_removes_it() {
    let code = chair();
    let keep = DefData { verbs: [("take".to_owned(), Some(VerbEntry::default()))].into(), ..DefData::default() };
    let out = overlay(Some(&code), &compiled(&keep), &code.id, &vocab()).expect("uses left");
    assert_eq!(out.def.verbs.as_slice(), code.verbs.as_slice());
    let drop_take = DefData { verbs: [("take".to_owned(), None)].into(), ..DefData::default() };
    let out = overlay(Some(&code), &compiled(&drop_take), &code.id, &vocab()).expect("seats left");
    assert!(out.def.verbs.is_empty());
    assert_eq!(out.def.slots.len(), 2);
}

#[test]
fn replace_takes_the_layer_alone_and_an_empty_one_leaves_no_def() {
    let code = chair();
    let only_read =
        DefData { replace: true, verbs: [("read".to_owned(), Some(read_entry()))].into(), ..DefData::default() };
    let out = overlay(Some(&code), &compiled(&only_read), &code.id, &vocab()).expect("read");
    assert!(out.def.slots.is_empty());
    assert_eq!(out.def.verbs.as_slice(), [VerbDef {
        verb: TagId::of("read"),
        priority: 1,
        requires: TagFilter { none: smallvec![TagId::of("burning")], ..TagFilter::default() }
    }]);
    let empty = DefData { replace: true, ..DefData::default() };
    assert_eq!(overlay(Some(&code), &compiled(&empty), &code.id, &vocab()), None);
    let all_gone = DefData {
        verbs: [("take".to_owned(), None)].into(),
        slots: [("sit_0".to_owned(), None), ("sit_1".to_owned(), None)].into(),
        ..DefData::default()
    };
    assert_eq!(overlay(Some(&code), &compiled(&all_gone), &code.id, &vocab()), None, "every use removed");
}

#[test]
fn a_data_only_def_needs_no_code_default_and_new_slots_follow_in_key_order() {
    let data = DefData {
        material: Some("stone".into()),
        slots: [("z_seat".to_owned(), Some(slot_data("seat", "seat.stool"))), ("a_seat".to_owned(), Some(slot_data("seat", "")))]
            .into(),
        adverts: [("rest".to_owned(), Some(0.4))].into(),
        ..DefData::default()
    };
    let record = RecordId::new("furn_de_signpost_01");
    let out = overlay(None, &compiled(&data), &record, &vocab()).expect("two seats");
    assert_eq!(out.slot_keys, ["a_seat", "z_seat"]);
    assert_eq!(out.def.slots[1].clips, ClipFamily("seat.stool".into()));
    assert_eq!(out.def.slots[0].users.none.as_slice(), [TagId::of("child")]);
    assert_eq!(out.def.material, Some(TagId::of("stone")));
    assert_eq!(out.def.adverts, [(TagId::of("rest"), 0.4)]);
    assert_eq!(out.def.id, record);
}

#[test]
fn slot_keys_are_verb_and_ordinal() {
    let bench = def("bench", (0..5_u8).map(|i| slot("sit", f32::from(i))).collect(), SmallVec::new());
    assert_eq!(slot_keys(&bench, &vocab()), ["sit_0", "sit_1", "sit_2", "sit_3", "sit_4"]);
    let mixed = def("mixed", vec![slot("sit", 0.0), slot("pass", 0.0), slot("sit", 1.0)], SmallVec::new());
    assert_eq!(slot_keys(&mixed, &vocab()), ["sit_0", "pass_0", "sit_1"]);
    let unknown = def("odd", vec![slot("lean", 0.0)], SmallVec::new());
    assert_eq!(slot_keys(&unknown, &vocab()), [format!("#{:08x}_0", TagId::of("lean").0)]);
}

fn bind(db: &mut RecordDb, source: SourceId, id: &str, matcher: MatchData, def: &str) {
    db.define(source, RecordId::new(id), BindData { matcher, def: RecordId::new(def), adds: false }).expect("bind kind");
}

fn facts(record: &str, model: Option<&str>, class: &str) -> ObjectFacts {
    ObjectFacts { record: RecordId::new(record), model: model.map(String::from), class: TagId::of(class) }
}

#[test]
fn bindings_rank_record_model_longest_prefix_class_and_break_ties_by_load_order() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let base = db.add_source("base", &[]);
    let later = db.add_source("mod", &[base]);
    for d in ["d_record", "d_model", "d_prefix", "d_long", "d_class", "d_tie_base", "d_tie_mod", "d_id_a", "d_id_b"] {
        db.define(base, RecordId::new(d), DefData::default()).expect("def kind");
    }
    let m = MatchData::default;
    bind(&mut db, base, "b_record", MatchData { record: Some("chair_01".into()), ..m() }, "d_record");
    bind(&mut db, base, "b_model", MatchData { model: Some("Meshes/F/Chair.nif".into()), ..m() }, "d_model");
    bind(&mut db, base, "b_prefix", MatchData { prefix: Some("chair_".into()), ..m() }, "d_prefix");
    bind(&mut db, base, "b_long", MatchData { prefix: Some("chair_0".into()), ..m() }, "d_long");
    bind(&mut db, base, "b_class", MatchData { class: Some("stat".into()), ..m() }, "d_class");
    // Same key: the later source wins over a greater id; in one source the greater id wins.
    bind(&mut db, base, "z_tie", MatchData { class: Some("acti".into()), ..m() }, "d_tie_base");
    bind(&mut db, later, "a_tie", MatchData { class: Some("acti".into()), ..m() }, "d_tie_mod");
    bind(&mut db, base, "a_id", MatchData { class: Some("cont".into()), ..m() }, "d_id_a");
    bind(&mut db, base, "b_id", MatchData { class: Some("cont".into()), ..m() }, "d_id_b");
    let (bindings, issues) = Bindings::from_db(&db);
    assert!(issues.is_empty(), "{issues:?}");
    let pick = |f: ObjectFacts| bindings.resolve(&f).map(|d| d.as_str().to_owned());
    let model = Some("meshes/f/chair.nif");
    assert_eq!(pick(facts("chair_01", model, "stat")).as_deref(), Some("d_record"));
    assert_eq!(pick(facts("chair_02", model, "stat")).as_deref(), Some("d_model"));
    assert_eq!(pick(facts("chair_02", None, "stat")).as_deref(), Some("d_long"));
    assert_eq!(pick(facts("chair_x", None, "stat")).as_deref(), Some("d_prefix"));
    assert_eq!(pick(facts("table", None, "stat")).as_deref(), Some("d_class"));
    assert_eq!(pick(facts("lever", None, "acti")).as_deref(), Some("d_tie_mod"));
    assert_eq!(pick(facts("crate", None, "cont")).as_deref(), Some("d_id_b"));
    assert_eq!(pick(facts("rock", None, "misc")), None);
}

#[test]
fn an_adding_binding_applies_beside_the_best_one_and_keeps_the_slot_keys() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let base = db.add_source("base", &[]);
    for d in ["own", "extra"] {
        db.define(base, RecordId::new(d), DefData::default()).expect("def kind");
    }
    let class = || MatchData { class: Some("cont".into()), ..MatchData::default() };
    bind(&mut db, base, "a", class(), "own");
    db.define(base, RecordId::new("b"), BindData { matcher: class(), def: RecordId::new("extra"), adds: true }).expect("bind");
    let (bindings, issues) = Bindings::from_db(&db);
    assert!(issues.is_empty(), "{issues:?}");
    let (chest, rock) = (facts("chest", None, "cont"), facts("rock", None, "stat"));
    assert_eq!(bindings.resolve(&chest).map(RecordId::as_str), Some("own"), "adding does not compete");
    assert_eq!(bindings.added(&chest).map(RecordId::as_str).collect::<Vec<_>>(), ["extra"]);
    assert_eq!(bindings.added(&rock).count(), 0);
    // Over a def an earlier layer gave: its slot keys stay, the verb joins.
    let named = DefData { slots: [("throne".to_owned(), Some(slot_data("seat", "seat.stool")))].into(), ..DefData::default() };
    let first = overlay(None, &compiled(&named), &chest.record, &vocab()).expect("one seat");
    let read = DefData { verbs: [("read".to_owned(), Some(read_entry()))].into(), ..DefData::default() };
    let both = overlay_keyed(Some((&first.def, first.slot_keys.clone())), &compiled(&read), &chest.record).expect("both");
    assert_eq!((both.slot_keys.as_slice(), both.def.verbs.len()), (&["throne".to_owned()][..], 1));
}

#[test]
fn bad_bindings_are_skipped_with_one_issue_each() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("my_mod", &[]);
    db.define(src, RecordId::new("d"), DefData::default()).expect("def kind");
    bind(&mut db, src, "missing", MatchData { class: Some("stat".into()), ..MatchData::default() }, "nope");
    bind(&mut db, src, "empty", MatchData::default(), "d");
    let two = MatchData { record: Some("a".into()), class: Some("stat".into()), ..MatchData::default() };
    bind(&mut db, src, "two", two, "d");
    let (bindings, issues) = Bindings::from_db(&db);
    let kinds: Vec<(&str, Problem)> = issues.iter().map(|i| (i.record.as_str(), i.kind.clone())).collect();
    assert_eq!(kinds, [("missing", Problem::MissingDef), ("empty", Problem::MatchKeys), ("two", Problem::MatchKeys)]);
    assert!(issues.iter().all(|i| i.source.as_deref() == Some("my_mod") && i.record_kind == BIND_KIND));
    assert_eq!(bindings.resolve(&facts("x", None, "stat")), None);
}

#[test]
fn bad_entries_are_skipped_with_one_issue_each_and_the_rest_applies() {
    let data = DefData {
        verbs: [("read".to_owned(), Some(read_entry())), ("raed".to_owned(), Some(read_entry()))].into(),
        slots: [
            ("sofa_0".to_owned(), Some(slot_data("sofa", ""))),
            ("sit.x".to_owned(), Some(slot_data("seat", ""))),
            ("stool_0".to_owned(), Some(slot_data("seat", "seat.stool"))),
        ]
        .into(),
        ..DefData::default()
    };
    let (layer, issues) = compile(&RecordId::new("my_mod/thing"), &data, &vocab());
    let found: Vec<(Problem, &str)> = issues.iter().map(|i| (i.kind.clone(), i.field.as_str())).collect();
    assert_eq!(found, [
        (Problem::UnknownVerb, "verbs.raed"),
        (Problem::DottedKey, "slots.sit.x"),
        (Problem::UnknownFamily, "slots.sofa_0"),
    ]);
    assert!(issues.iter().all(|i| i.record.as_str() == "my_mod/thing" && i.record_kind == DEF_KIND));
    let out = overlay(None, &layer, &RecordId::new("thing"), &vocab()).expect("the rest applies");
    assert_eq!(out.slot_keys, ["stool_0"]);
    assert_eq!(out.def.verbs.iter().map(|v| v.verb).collect::<Vec<_>>(), [TagId::of("read")]);
}

#[test]
fn def_data_round_trips_through_ron_with_names() {
    let data = DefData {
        material: Some("stone".into()),
        verbs: [("read".to_owned(), Some(read_entry())), ("take".to_owned(), None)].into(),
        slots: [("sit_0".to_owned(), Some(slot_data("seat", "seat.stool"))), ("sit_1".to_owned(), None)].into(),
        adverts: [("rest".to_owned(), Some(0.4))].into(),
        ..DefData::default()
    };
    let text = ron::to_string(&data).expect("serialise");
    assert!(text.contains("\"read\"") && text.contains("\"seat.stool\"") && text.contains("\"burning\""), "{text}");
    assert_eq!(ron::from_str::<DefData>(&text).expect("parse"), data);
}

#[test]
fn a_record_file_patches_the_verbs_of_a_layer_defined_without_them() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("my_mod", &[]);
    let file = r#"[
        define(kind: "sf.interact.verb", id: "read_sign", value: (label: "Read", priority: 1)),
        define(kind: "sf.interact.def", id: "chair_01", value: (material: "wood")),
        patch(kind: "sf.interact.def", id: "chair_01", set: { "verbs.read_sign": (priority: 3) }),
        patch(kind: "sf.interact.def", id: "chair_01", set: { "verbs.take": None, "slots.sit_0": None }),
        define(kind: "sf.interact.bind", id: "signposts", value: (match: (prefix: "furn_de_signpost"), def: "chair_01")),
    ]"#;
    let outcome = apply_record_file(&mut db, src, file, RecordFormat::Ron).expect("parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let layer = db.get::<DefData>(&RecordId::new("chair_01")).expect("defined");
    assert_eq!(layer.material.as_deref(), Some("wood"));
    let expect: std::collections::BTreeMap<String, Option<VerbEntry>> = [
        ("read_sign".to_owned(), Some(VerbEntry { priority: Some(3), requires: None })),
        ("take".to_owned(), None),
    ]
    .into();
    assert_eq!(layer.verbs, expect);
    assert_eq!(layer.slots.get("sit_0"), Some(&None));
    let mut v = vocab();
    v.add_records(&db);
    assert_eq!(v.label(TagId::of("read_sign")), Some("Read"));
    let (bindings, issues) = Bindings::from_db(&db);
    assert!(issues.is_empty(), "{issues:?}");
    let f = facts("furn_de_signpost_02", None, "stat");
    assert_eq!(bindings.resolve(&f).map(RecordId::as_str), Some("chair_01"));
}

#[test]
fn a_slot_may_name_a_new_clip_family_of_a_known_kind_and_none_plays_its_pose_family() {
    let data = DefData {
        slots: [
            ("throne".to_owned(), Some(slot_data("seat", "seat.throne"))),
            ("plain".to_owned(), Some(slot_data("seat", ""))),
            ("odd".to_owned(), Some(slot_data("seat", "sofa.big"))),
        ]
        .into(),
        ..DefData::default()
    };
    let (layer, issues) = compile(&RecordId::new("my_mod/throne"), &data, &vocab());
    let found: Vec<(Problem, &str)> = issues.iter().map(|i| (i.kind.clone(), i.field.as_str())).collect();
    assert_eq!(found, [(Problem::UnknownClipFamily, "slots.odd")], "a family of no known kind is refused");
    let out = overlay(None, &layer, &RecordId::new("throne"), &vocab()).expect("two seats");
    assert_eq!(out.slot_keys, ["plain", "throne"]);
    assert_eq!(out.def.slots[0].clips, ClipFamily("seat".into()), "no family: the pose family's, so the kind's fallback plays");
    assert_eq!(out.def.slots[1].clips, ClipFamily("seat.throne".into()));
}
