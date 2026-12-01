//! `IN48b` interaction data in the shell: record files from two mods resolve the merged layer, a bad
//! entry is one issue with its mod, a changed rebuild sends one `InteractionDataChanged` and an
//! unchanged one none; the rebuild time over 1,000 layers (measurement).

use std::fmt::Write as _;
use std::time::Instant;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_interaction::data::{ObjectFacts, Problem, VerbData, Vocabulary, register_kinds};
use sf_interaction::{
    ClipFamily, Frame, IkTargets, InteractableDef, Occupancy, SlotDef, SlotKind, TagFilter, TagId, VerbDef,
};
use sf_records::{RecordDb, RecordFormat, RecordId, SourceId, apply_record_file};
use smallvec::{SmallVec, smallvec};

use crate::{InteractionData, InteractionDataChanged, Resolved, rebuild_interaction_data};

fn vocab() -> Vocabulary {
    let mut v = Vocabulary::default();
    for name in ["sit", "read", "take"] {
        v.add_verb(name, VerbData { label: name.to_uppercase(), priority: 1, runs: None });
    }
    v.tags.insert("burning".into());
    v.families.insert("seat".into());
    v
}

fn chair() -> InteractableDef {
    let seat = SlotDef {
        kind: SlotKind::Pose { family: TagId::of("seat") },
        local: Frame { translation: Vec3::Y * 0.45, ..Frame::default() },
        band: 0.45,
        verb: VerbDef { verb: TagId::of("sit"), priority: 0, requires: TagFilter::default() },
        entrances: SmallVec::new(),
        clips: ClipFamily::default(),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: TagFilter::default(),
        group: None,
        queue: None,
    };
    InteractableDef {
        id: RecordId::new("chair_01"),
        slots: vec![seat],
        verbs: smallvec![VerbDef { verb: TagId::of("take"), priority: 2, requires: TagFilter::default() }],
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    }
}

fn facts(record: &str) -> ObjectFacts {
    ObjectFacts { record: RecordId::new(record), model: None, class: TagId::of("stat") }
}

const BASE: &str = r#"[
    define(kind: "sf.interact.def", id: "chair_01", value: (verbs: { "take": None })),
]"#;
const MOD: &str = r#"[
    patch(kind: "sf.interact.def", id: "chair_01", set: { "verbs.read": (priority: 4) }),
]"#;
const TYPO: &str = r#"[
    define(kind: "sf.interact.def", id: "lamp_01", value: (verbs: { "raed": (), "read": () })),
]"#;

fn apply(db: &mut RecordDb, source: SourceId, text: &str) {
    let outcome = apply_record_file(db, source, text, RecordFormat::Ron).expect("parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
}

fn db_of(files: &[(&str, &str)]) -> RecordDb {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let mut sources: Vec<SourceId> = Vec::new();
    for (name, text) in files {
        let source = db.add_source(*name, &sources);
        sources.push(source);
        apply(&mut db, source, text);
    }
    db
}

#[test]
fn two_mods_resolve_the_merged_layer_and_a_typo_is_one_issue_with_its_mod() {
    let db = db_of(&[("base", BASE), ("my_mod", MOD), ("typos", TYPO)]);
    let mut data = InteractionData::default();
    assert!(data.rebuild(&db, &vocab()));
    let code = chair();
    let Resolved::Data(chair) = data.resolve(&facts("chair_01"), Some(&code)) else { panic!("chair has a layer") };
    let verbs: Vec<(TagId, i16)> = chair.def.verbs.iter().map(|v| (v.verb, v.priority)).collect();
    assert_eq!(verbs, [(TagId::of("read"), 4)], "base removed take, the mod added read");
    assert_eq!(chair.def.slots, code.slots, "the seat stays");
    assert_eq!(chair.slot_keys, ["sit_0"]);

    let issues = data.issues();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!((issues[0].kind.clone(), issues[0].record.as_str()), (Problem::UnknownVerb, "lamp_01"));
    assert_eq!((issues[0].field.as_str(), issues[0].source.as_deref()), ("verbs.raed", Some("typos")));
    let Resolved::Data(lamp) = data.resolve(&facts("lamp_01"), None) else { panic!("the rest of the lamp applies") };
    assert_eq!(lamp.def.verbs.iter().map(|v| v.verb).collect::<Vec<_>>(), [TagId::of("read")]);

    assert_eq!(data.resolve(&facts("table_01"), None), Resolved::Code, "no layer: the code default");
    let again = data.resolve(&facts("chair_01"), Some(&code));
    assert!(matches!(&again, Resolved::Data(c) if std::sync::Arc::ptr_eq(c, &chair)), "cached");
    let fresh = data.resolve_fresh(&facts("chair_01"), Some(&code));
    assert!(matches!(&fresh, Resolved::Data(c) if **c == *chair && !std::sync::Arc::ptr_eq(c, &chair)), "uncached, same def");
    assert_eq!(data.resolve_fresh(&facts("table_01"), None), Resolved::Code);
}

#[test]
fn a_layer_that_removes_every_use_resolves_to_none() {
    let all_gone = r#"[define(kind: "sf.interact.def", id: "chair_01", value: (verbs: { "take": None }, slots: { "sit_0": None }))]"#;
    let db = db_of(&[("base", all_gone)]);
    let mut data = InteractionData::default();
    data.rebuild(&db, &vocab());
    assert_eq!(data.resolve(&facts("chair_01"), Some(&chair())), Resolved::None);
}

#[derive(Resource, Default)]
struct Seen(Vec<u64>);

fn gather(mut seen: ResMut<Seen>, mut changed: MessageReader<InteractionDataChanged>) {
    seen.0.extend(changed.read().map(|c| c.generation));
}

#[test]
fn a_changed_rebuild_sends_one_message_and_an_unchanged_one_none() {
    let mut app = App::new();
    app.add_message::<InteractionDataChanged>().init_resource::<Seen>().add_systems(Update, gather);
    let base = vocab();
    let db = db_of(&[("base", BASE), ("my_mod", MOD)]);
    assert!(rebuild_interaction_data(app.world_mut(), &db, &base));
    app.update();
    assert!(!rebuild_interaction_data(app.world_mut(), &db, &base), "same records");
    app.update();
    let edited = MOD.replace("priority: 4", "priority: 5");
    let db = db_of(&[("base", BASE), ("my_mod", &edited)]);
    assert!(rebuild_interaction_data(app.world_mut(), &db, &base));
    app.update();
    assert_eq!(app.world().resource::<Seen>().0, [1, 2]);
    let data = app.world().resource::<InteractionData>();
    assert_eq!(data.generation(), 2);
}

#[test]
#[ignore = "measurement: rebuild time over 1,000 layers"]
fn rebuild_time_over_a_thousand_layers() {
    let mut text = String::from("[\n");
    for i in 0..1000 {
        writeln!(
            text,
            "define(kind: \"sf.interact.def\", id: \"obj_{i}\", value: (verbs: {{ \"read\": (priority: 1) }}, \
             slots: {{ \"sit_0\": (kind: Pose(family: \"seat\"), verb: \"sit\") }})),"
        )
        .expect("write to a String");
    }
    text.push(']');
    let db = db_of(&[("big", &text)]);
    let mut data = InteractionData::default();
    let start = Instant::now();
    data.rebuild(&db, &vocab());
    let first = start.elapsed();
    let start = Instant::now();
    data.rebuild(&db, &vocab());
    println!(
        "interaction data rebuild: {} layers, first {:.3} ms, unchanged {:.3} ms",
        data.layer_count(),
        first.as_secs_f64() * 1e3,
        start.elapsed().as_secs_f64() * 1e3
    );
    assert_eq!(data.layer_count(), 1000);
}
