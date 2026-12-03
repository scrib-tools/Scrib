//! `IN48c` headless tests of the hooks over the interaction data: a def-less static with a layer is
//! indexed with its verb (also with sitting off, and when the layer arrives after activation), a door
//! layer drops `close`, a changed layer re-indexes its resident once and leaves the others alone, and
//! the slot-key prefix rule (a removed `sit_0` ends the hold on `sit_1`, a field change keeps it).

use std::sync::Arc;

use bevy_app::App;
use glam::{DVec3, Quat, Vec3};
use sf_interaction::data::{VerbData, Vocabulary, register_kinds};
use sf_interaction::{
    ClipFamily, Frame, IkTargets, InteractableDef, InvalidReason, Occupancy, Op, Request, SlotDef, SlotKind, SlotRef,
    SlotTerms, TagFilter, TagId, VERB_CLOSE, VERB_OPEN, VerbDef,
};
use sf_interaction_bevy::{ClaimRequest, IndexChange, InteractionClaims, InteractionDefs};
use sf_records::{RecordDb, RecordFormat, RecordId, SourceId, apply_record_file};
use sf_world::PlacementId;
use smallvec::SmallVec;

use crate::door::DoorHook;
use crate::input::PLAYER_USER;
use crate::tests::{Nothing, Seen, app, placement, residency, set_sit, tick};
use crate::{FurnitureDefs, PackVocabulary};

const SIGN: PlacementId = PlacementId(70);
const BENCH: PlacementId = PlacementId(71);
const STOOL: PlacementId = PlacementId(72);

fn vocab() -> Vocabulary {
    let mut v = Vocabulary::default();
    for (name, label) in [("sit", "Sit"), ("read", "Read"), ("open", "Open"), ("close", "Close"), ("pass", "Pass")] {
        v.add_verb(name, VerbData { label: label.into(), priority: 1, runs: None });
    }
    v.families.insert("seat".into());
    v
}

fn db_of(text: &str) -> RecordDb {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let source: SourceId = db.add_source("my_mod", &[]);
    let outcome = apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    db
}

/// The test app with the pack's vocabulary.
fn data_app() -> App {
    let mut app = app();
    app.insert_resource(PackVocabulary(vocab()));
    app
}

/// Rebuilds from `text`; the next update re-indexes the residents.
fn rebuild(app: &mut App, text: &str) -> bool {
    let changed = crate::data::rebuild(app.world_mut(), &db_of(text));
    app.update();
    tick(app, 1);
    changed
}

fn seen_for(app: &App, id: PlacementId) -> Vec<IndexChange> {
    app.world().resource::<Seen>().index.iter().filter(|c| c.placement() == id).cloned().collect()
}

fn verbs(def: &InteractableDef) -> Vec<TagId> {
    def.verbs.iter().map(|v| v.verb).collect()
}

fn seat(z: f32) -> SlotDef {
    SlotDef {
        kind: SlotKind::Pose { family: TagId::of("seat") },
        local: Frame { translation: Vec3::new(0.0, 0.0, z), rotation: Quat::IDENTITY },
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
    }
}

/// A baked two-seat bench (keys `sit_0`, `sit_1`) and a one-seat stool.
fn add_benches(app: &mut App) {
    let def = |id: &str, slots: Vec<SlotDef>| {
        Arc::new(InteractableDef {
            id: RecordId::new(id),
            slots,
            verbs: SmallVec::new(),
            material: None,
            destructible: None,
            carry: None,
            adverts: Vec::new(),
        })
    };
    let mut defs = app.world_mut().resource_mut::<FurnitureDefs>();
    defs.0.insert(RecordId::new("furn_bench_01"), def("furn_bench_01", vec![seat(-0.4), seat(0.4)]));
    defs.0.insert(RecordId::new("furn_stool_01"), def("furn_stool_01", vec![seat(0.0)]));
}

const SIGN_READS: &str = r#"[define(kind: "sf.interact.def", id: "furn_de_signpost_01", value: (verbs: { "read": () }))]"#;

#[test]
fn a_def_less_static_with_a_layer_is_indexed_with_its_verb_also_with_sitting_off() {
    let mut app = data_app();
    assert!(rebuild(&mut app, SIGN_READS));
    let sign = placement(SIGN, "furn_de_signpost_01", DVec3::ZERO, Quat::IDENTITY);
    residency(&mut app, &sign, true);
    tick(&mut app, 1);
    let seen = seen_for(&app, SIGN);
    let [IndexChange::Insert { def, disabled, .. }] = seen.as_slice() else { panic!("one Insert: {seen:?}") };
    assert_eq!(verbs(def), [TagId::of("read")]);
    assert!(disabled.is_empty());
    assert!(app.world().resource::<InteractionDefs>().get(SIGN).is_some(), "the shell holds it");

    // Classic (sit off): the sign has no pose slot, so it stays indexed as it is.
    set_sit(&mut app, false);
    app.update();
    tick(&mut app, 1);
    residency(&mut app, &sign, false);
    residency(&mut app, &sign, true);
    tick(&mut app, 1);
    let seen = seen_for(&app, SIGN);
    assert!(matches!(seen.last(), Some(IndexChange::Insert { def, .. }) if verbs(def) == [TagId::of("read")]), "{seen:?}");
}

#[test]
fn a_layer_arriving_after_activation_reaches_the_loaded_placement_and_leaves_with_it() {
    let mut app = data_app();
    let sign = placement(SIGN, "furn_de_signpost_01", DVec3::ZERO, Quat::IDENTITY);
    residency(&mut app, &sign, true);
    tick(&mut app, 1);
    assert!(seen_for(&app, SIGN).is_empty(), "no def, no layer: not indexed");
    assert!(rebuild(&mut app, SIGN_READS));
    assert!(matches!(seen_for(&app, SIGN).as_slice(), [IndexChange::Insert { .. }]));
    // The file is gone: the sign leaves the index.
    assert!(rebuild(&mut app, "[]"));
    let seen = seen_for(&app, SIGN);
    assert!(
        matches!(seen.as_slice(), [_, IndexChange::Remove { reason: InvalidReason::SlotDisabled, .. }]),
        "{seen:?}"
    );
}

#[test]
fn a_data_seat_keeps_its_other_uses_with_sitting_off() {
    let mut app = data_app();
    add_benches(&mut app);
    assert!(rebuild(&mut app, r#"[define(kind: "sf.interact.def", id: "furn_stool_01", value: (verbs: { "read": () }))]"#));
    set_sit(&mut app, false);
    app.update();
    let stool = placement(STOOL, "furn_stool_01", DVec3::ZERO, Quat::IDENTITY);
    residency(&mut app, &stool, true);
    tick(&mut app, 1);
    let seen = seen_for(&app, STOOL);
    let [IndexChange::Insert { def, disabled, .. }] = seen.as_slice() else { panic!("one Insert: {seen:?}") };
    assert_eq!((verbs(def), disabled.as_slice()), (vec![TagId::of("read")], &[0_u8][..]), "read stays, the seat is off");
}

#[test]
fn a_door_layer_removing_close_leaves_open() {
    let mut app = data_app();
    app.init_resource::<sf_physics_bevy::KinematicPlacements>().init_resource::<sf_world_bevy::WorldOverlay>();
    assert!(rebuild(&mut app, r#"[define(kind: "sf.interact.def", id: "in_door_01", value: (verbs: { "close": None }))]"#));
    let hook = DoorHook(Arc::new(Nothing));
    let door = crate::tests_door::door();
    crate::tests_door::residency(&mut app, &hook, &door, true);
    tick(&mut app, 1);
    let seen = seen_for(&app, crate::tests_door::DOOR);
    let [IndexChange::Insert { def, .. }] = seen.as_slice() else { panic!("one Insert: {seen:?}") };
    assert_eq!(verbs(def), [VERB_OPEN, TagId::of("bash")], "open, and IN37c2's bash");
    assert!(!verbs(def).contains(&VERB_CLOSE));
    assert!(def.door().is_some(), "the pass slot stays");
}

#[test]
fn a_changed_layer_re_indexes_its_resident_once_and_no_other() {
    let mut app = data_app();
    add_benches(&mut app);
    let bench = placement(BENCH, "furn_bench_01", DVec3::ZERO, Quat::IDENTITY);
    let stool = placement(STOOL, "furn_stool_01", DVec3::X, Quat::IDENTITY);
    residency(&mut app, &bench, true);
    residency(&mut app, &stool, true);
    tick(&mut app, 1);
    let layer = |p: i16| format!(r#"[define(kind: "sf.interact.def", id: "furn_bench_01", value: (verbs: {{ "read": (priority: {p}) }}))]"#);
    assert!(rebuild(&mut app, &layer(1)));
    assert_eq!(seen_for(&app, BENCH).len(), 2, "activation + the layer");
    assert!(rebuild(&mut app, &layer(4)));
    let seen = seen_for(&app, BENCH);
    assert_eq!(seen.len(), 3, "one re-insert: {seen:?}");
    let IndexChange::Insert { def, .. } = &seen[2] else { panic!("an Insert: {seen:?}") };
    assert_eq!(def.verbs[0].priority, 4);
    assert!(!rebuild(&mut app, &layer(4)), "same records: no change");
    assert_eq!(seen_for(&app, BENCH).len(), 3);
    assert_eq!(seen_for(&app, STOOL).len(), 1, "the stool has no layer: only its activation");
}

fn sit_on(app: &mut App, slot: u8) {
    let terms = SlotTerms { group: None, queue: None, reach: 0.0, users: TagFilter::default(), enabled: true };
    let op = Op::Claim { slot: SlotRef { placement: BENCH, slot }, terms, tags: SmallVec::new() };
    app.world_mut().write_message(ClaimRequest(Request { user: PLAYER_USER, priority: 20, op }));
    tick(app, 1);
}

fn holder(app: &App, slot: u8) -> bool {
    app.world().resource::<InteractionClaims>().0.claim_on(SlotRef { placement: BENCH, slot }).is_some()
}

#[test]
fn a_removed_seat_ends_the_hold_on_the_next_one_and_a_field_change_keeps_it() {
    let mut app = data_app();
    add_benches(&mut app);
    let bench = placement(BENCH, "furn_bench_01", DVec3::ZERO, Quat::IDENTITY);
    residency(&mut app, &bench, true);
    tick(&mut app, 1);
    sit_on(&mut app, 1);
    assert!(holder(&app, 1), "the player sits on sit_1");

    // A field change on sit_0: same keys, a plain re-insert, the hold stays.
    let higher = r#"[define(kind: "sf.interact.def", id: "furn_bench_01", value: (slots: { "sit_0": Some((kind: Pose(family: "seat"), verb: "sit", band: 0.6)) }))]"#;
    assert!(rebuild(&mut app, higher));
    let seen = seen_for(&app, BENCH);
    assert!(matches!(seen.as_slice(), [_, IndexChange::Insert { def, .. }] if (def.slots[0].band - 0.6).abs() < 1e-6), "{seen:?}");
    assert!(holder(&app, 1), "kept");

    // sit_0 removed: sit_1 moves to index 0, so the hook removes first and every hold ends.
    assert!(rebuild(&mut app, r#"[define(kind: "sf.interact.def", id: "furn_bench_01", value: (slots: { "sit_0": None }))]"#));
    let seen = seen_for(&app, BENCH);
    assert!(
        matches!(
            &seen[2..],
            [IndexChange::Remove { reason: InvalidReason::SlotDisabled, .. }, IndexChange::Insert { def, .. }] if def.slots.len() == 1
        ),
        "{seen:?}"
    );
    assert!(!holder(&app, 0) && !holder(&app, 1), "the sitter is up");
}

// IN48d: the pack's vocabulary and data labels on the prompt.

const LABELS: &str = r#"[
    define(kind: "sf.interact.verb", id: "read_sign", value: (label: "Read the sign", priority: 1)),
    define(kind: "sf.interact.def", id: "furn_de_signpost_01", value: (verbs: { "read_sign": () })),
    define(kind: "sf.interact.verb", id: "sit", value: (label: "Take a seat")),
]"#;

/// The focused target's prompt verb after aiming at `id` (resident, its record loaded).
fn prompted(app: &mut App, id: PlacementId, record: &str) -> Option<String> {
    let placed = sf_script_bevy::Placed { record: record.into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
    app.world_mut().resource_mut::<sf_script_bevy::ScriptPlacements>().loaded.insert(sf_script_bevy::sf_script::Handle(id.0), placed);
    crate::tests::aim(app, id);
    tick(app, 1);
    app.update();
    app.world().resource::<mw_player_bevy::Focus>().target.as_ref().and_then(|t| t.verb.as_deref().map(str::to_owned))
}

#[test]
fn a_mod_verb_and_a_relabelled_row_verb_show_their_labels_on_the_prompt() {
    let mut app = app(); // the pack's own vocabulary
    assert!(rebuild(&mut app, LABELS));
    assert!(app.world().resource::<sf_interaction_bevy::InteractionData>().issues().is_empty());
    let sign = placement(SIGN, "furn_de_signpost_01", DVec3::ZERO, Quat::IDENTITY);
    residency(&mut app, &sign, true);
    tick(&mut app, 1);
    assert_eq!(prompted(&mut app, SIGN, "furn_de_signpost_01").as_deref(), Some("Read the sign"), "a mod verb's label");
    let chair = placement(crate::tests::CHAIR, "furn_chair_01", DVec3::X * 3.0, Quat::IDENTITY);
    residency(&mut app, &chair, true);
    tick(&mut app, 1);
    assert_eq!(prompted(&mut app, crate::tests::CHAIR, "furn_chair_01").as_deref(), Some("Take a seat"), "a relabelled row verb");
}

#[test]
fn row_words_stay_borrowed_and_only_data_labels_allocate() {
    use std::borrow::Cow;

    use crate::input::verb_label;
    let mut vocab = mw_interaction::data::vocabulary();
    let sit = TagId::of("sit");
    assert!(matches!(verb_label(Some(&vocab), sit), Some(Cow::Borrowed("Sit"))));
    assert!(matches!(verb_label(None, sit), Some(Cow::Borrowed("Sit"))), "no data: the row's prompt");
    vocab.add_verb("sit", VerbData { label: "Take a seat".into(), priority: 0, runs: None });
    assert!(matches!(verb_label(Some(&vocab), sit), Some(Cow::Owned(l)) if l == "Take a seat"));
    assert_eq!(verb_label(Some(&vocab), TagId::of("nothing")), None, "no label, no row");
}

/// BG-103 (IN47f): a two-seat bench offers Sit twice (one per seat); the prompt shows it once, on
/// interact, with no secondary.
#[test]
fn a_two_seat_bench_shows_sit_once() {
    let mut app = data_app();
    add_benches(&mut app);
    let bench = placement(BENCH, "furn_bench_01", DVec3::ZERO, Quat::IDENTITY);
    residency(&mut app, &bench, true);
    tick(&mut app, 1);
    assert_eq!(prompted(&mut app, BENCH, "furn_bench_01").as_deref(), Some("Sit"));
    let focus = app.world().resource::<mw_player_bevy::Focus>();
    let t = focus.target.as_ref().expect("a prompt");
    assert_eq!(t.extras.secondary, None, "the second seat's Sit is not a second key");
}

/// BG-104 (IN47g): holding interact on a bench with two seats and a lean place lists each action
/// once, by name ("Sit", "Lean"), not one row per seat.
#[test]
fn the_hold_list_names_each_action_once() {
    use mw_game_core::player::{ButtonEdges, InteractButtons};
    let mut app = data_app();
    let mut lean = seat(0.0);
    lean.verb.verb = TagId::of("lean");
    let def = Arc::new(InteractableDef {
        id: RecordId::new("furn_bench_01"),
        slots: vec![seat(-0.4), seat(0.4), lean],
        verbs: SmallVec::new(),
        material: None,
        destructible: None,
        carry: None,
        adverts: Vec::new(),
    });
    app.world_mut().resource_mut::<FurnitureDefs>().0.insert(RecordId::new("furn_bench_01"), def);
    let bench = placement(BENCH, "furn_bench_01", DVec3::ZERO, Quat::IDENTITY);
    residency(&mut app, &bench, true);
    tick(&mut app, 1);
    assert_eq!(prompted(&mut app, BENCH, "furn_bench_01").as_deref(), Some("Sit"));
    let verbs: Vec<TagId> =
        app.world().resource::<sf_interaction_bevy::PlayerFocus>().get(PLAYER_USER).expect("focus").verbs().iter().map(|c| c.verb).collect();
    assert_eq!(verbs, [TagId::of("sit"), TagId::of("lean")], "one choice per action");

    let hold = usize::try_from(app.world().resource::<InteractionClaims>().0.params().focus_hold_ticks()).expect("ticks fit");
    let use_key = |down: bool, pressed: bool| InteractButtons {
        use_btn: ButtonEdges { down, pressed, released: false },
        ..InteractButtons::default()
    };
    *app.world_mut().resource_mut::<InteractButtons>() = use_key(true, true);
    app.update();
    tick(&mut app, 1);
    *app.world_mut().resource_mut::<InteractButtons>() = use_key(true, false);
    app.update();
    tick(&mut app, hold);
    app.update();
    let focus = app.world().resource::<mw_player_bevy::Focus>();
    let rows: Vec<String> = focus.target.as_ref().expect("a prompt").extras.rows.iter().map(ToString::to_string).collect();
    assert_eq!(rows, ["Sit", "Lean"]);
}

/// OU1: the game's rebuild (load and dev reload) also rebuilds the object-use table from the same records, so a
/// record file edited during play changes a use's grip with the defs.
#[test]
fn the_rebuild_also_builds_the_object_use_table() {
    let mut app = data_app();
    let text = r#"[
        define(kind: "sf.interact.prop_class", id: "cup", value: (keypoints: { "body": "centre" })),
        define(kind: "sf.interact.use", id: "cup.carry", value: (grips: { "main": (at: "body", curl: 0.7) }, clips: "use.carry.cup")),
    ]"#;
    rebuild(&mut app, text);
    let data = app.world().resource::<sf_interaction_bevy::ObjectUseData>();
    let carry = data.get(&RecordId::new("cup.carry")).expect("built");
    assert!((carry.grip(sf_interaction::object_use::GripHand::Main).unwrap().curl - 0.7).abs() < f32::EPSILON);
    let generation = data.generation();
    rebuild(&mut app, &text.replace("curl: 0.7", "curl: 0.4"));
    let data = app.world().resource::<sf_interaction_bevy::ObjectUseData>();
    assert_eq!(data.generation(), generation + 1);
    let carry = data.get(&RecordId::new("cup.carry")).expect("built");
    assert!((carry.grip(sf_interaction::object_use::GripHand::Main).unwrap().curl - 0.4).abs() < f32::EPSILON);
}
