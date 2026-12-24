//! OU3: the base mod's object-use file (`bevyrrowind/base/records/object_use.ron`): it validates with no issue, every
//! binding's layer names a class with uses, every grip's pose exists for the humanoid skeleton; over a real install
//! (skips without one) every binding matches records and every matched record resolves its class. Counts printed.

use std::collections::BTreeMap;

use sf_interaction::TagId;
use sf_interaction::data::{BindData, ObjectFacts, register_kinds};
use sf_interaction_bevy::{InteractionData, ObjectUseData};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::data::PackVocabulary;

static OBJECT_USE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/object_use.ron"));
const SKELETON: &str = "humanoid";

pub(crate) fn apply(db: &mut RecordDb) {
    register_kinds(db).expect("interaction kinds");
    let src = db.add_source("mw", &[]);
    let outcome = apply_record_file(db, src, &OBJECT_USE, RecordFormat::Ron).expect("object_use.ron parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
}

pub(crate) fn rebuilt(db: &RecordDb) -> bevy_app::App {
    let mut app = crate::tests::app();
    app.insert_resource(PackVocabulary(mw_interaction::data::vocabulary()));
    crate::data::rebuild(app.world_mut(), db);
    app
}

#[test]
fn the_base_mod_object_uses_validate_and_every_binding_names_a_class_with_uses() {
    let mut db = RecordDb::new();
    apply(&mut db);
    let app = rebuilt(&db);
    let uses = app.world().resource::<ObjectUseData>();
    assert!(uses.issues().is_empty(), "{:?}", uses.issues());
    let defs = app.world().resource::<InteractionData>();
    assert!(defs.issues().is_empty(), "{:?}", defs.issues());
    let t = uses.table();
    println!("object use: {} classes, {} uses, {} hand poses, {} hand frames", t.classes.len(), t.uses.len(), t.poses.len(), t.frames.len());
    assert!(!t.classes.is_empty(), "the base mod defines prop classes");
    for class in t.classes.keys() {
        let names: Vec<&str> = t.uses_of(class).map(sf_interaction::object_use::ObjectUse::name).collect();
        println!("  {class}: {names:?}");
        assert!(!names.is_empty(), "{class}: no use");
    }
    // Every grip's pose exists for the humanoid skeleton; every keep target's body point exists.
    let frame = &t.frames[SKELETON];
    for u in t.uses.values() {
        for g in &u.grips {
            let pose = g.pose.as_deref().expect("every shipped grip names a pose");
            assert!(t.pose(pose, SKELETON).is_some(), "{}: pose {pose} has no {SKELETON} version", u.id);
        }
        for k in &u.keep {
            if let sf_interaction::object_use::Toward::Body(point) = &k.toward {
                assert!(frame.points.contains_key(point), "{}: body point {point}", u.id);
            }
        }
    }
    // Every layer that names a class names a defined one, and every binding reaches such a layer.
    let classes: Vec<(String, String)> = defs.prop_classes().map(|(l, c)| (l.as_str().to_owned(), c.as_str().to_owned())).collect();
    for class in t.classes.keys() {
        assert!(classes.iter().any(|(_, c)| c == class.as_str()), "{class}: no def layer names it");
    }
    for (layer, class) in &classes {
        assert!(t.class(&RecordId::new(class)).is_some(), "{layer}: class {class}");
    }
    for (id, bind) in db.iter::<BindData>() {
        assert!(classes.iter().any(|(l, _)| l == bind.def.as_str()), "{id}: binds {} which names no class", bind.def);
    }
}

/// H2 (map-in-hand.md, journal-in-hand.md): the shipped `map.read` and `book.hold_open` hold a sheet by its two short edges,
/// each palm behind it and turned to the reader, the fingers toward the middle and the top edge.
#[test]
fn the_shipped_map_and_journal_are_held_by_their_two_short_edges_from_behind() {
    use bevy_math::Vec3;
    use sf_interaction::object_use::{Bounds, GripHand, PropMotion};
    let mut db = RecordDb::new();
    apply(&mut db);
    let app = rebuilt(&db);
    let table = app.world().resource::<ObjectUseData>().table().clone();
    for (name, half) in [("map.read", Vec3::new(0.3, 0.0, 0.21)), ("book.hold_open", Vec3::new(0.23, 0.0, 0.16)), ("map.read", Vec3::new(0.15, 0.0, 0.19))] {
        let u = table.get(&RecordId::new(name)).expect(name);
        let class = table.class(&u.class).expect("its class");
        assert!(matches!(&u.prop_motion, PropMotion::BeforeBody { point, at } if table.frames[SKELETON].points.contains_key(point) && at.translation.z > 0.0));
        let sheet = Bounds { min: -half, max: half.with_y(0.004) };
        for (hand, x) in [(GripHand::Left, half.x), (GripHand::Right, -half.x)] {
            let palm = u.grip(hand).expect("both hands").palm_in_object(class, &sheet);
            assert!((palm.translation.x - x).abs() < 0.03 && palm.translation.y < 0.0, "{name} {hand:?} {palm:?}");
            assert!((palm.rotation * Vec3::Z).dot(Vec3::Y) > 0.9, "{name} {hand:?}: the palm lies on the back");
            let fingers = palm.rotation * Vec3::Y;
            assert!(fingers.x * x < 0.0 && fingers.z > 0.0, "{name} {hand:?}: fingers {fingers}");
            // Thumbs up: +X is the right thumb's side, the left hand's other one.
            assert!((palm.rotation * Vec3::X).z * x < 0.0, "{name} {hand:?}: the thumb's side");
        }
    }
}

#[test]
fn a_held_lockpick_or_probe_is_offered_first_on_a_locked_or_trapped_chest_or_door() {
    use sf_interaction::{TagId, rank_verbs};
    let mut db = RecordDb::new();
    apply(&mut db);
    let src = db.add_source("locks", &[]);
    let outcome = apply_record_file(&mut db, src, &mw_base::GAME.text("records/interaction.ron"), RecordFormat::Ron).expect("parses");
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let mut app = rebuilt(&db);
    let mut defs = app.world_mut().resource_mut::<InteractionData>();
    assert!(defs.issues().is_empty(), "{:?}", defs.issues());
    let id = RecordId::new("chest_small_01");
    for (class, record) in [("cont", mw_interaction::RecordClass::Container), ("door", mw_interaction::RecordClass::Door)] {
        let code = mw_interaction::bash_def(&id, record);
        let facts = ObjectFacts { record: id.clone(), model: None, class: TagId::of(class) };
        let sf_interaction_bevy::Resolved::Data(r) = defs.resolve_fresh(&facts, Some(&code)) else { panic!("{class}: no layer") };
        let offers = |tags: &[&str]| {
            let tags: Vec<TagId> = tags.iter().map(|t| TagId::of(t)).collect();
            rank_verbs(&r.def, sf_world::PlacementId(1), &tags, |_| true).iter().map(|c| c.verb).collect::<Vec<_>>()
        };
        let [open, bash, pick, probe] = ["open", "bash", "pick", "probe"].map(TagId::of);
        assert_eq!(offers(&[]), [open], "{class}");
        assert_eq!(offers(&["holding.lockpick"]), [open], "{class}: not locked");
        assert_eq!(offers(&["locked"]), [open, bash], "{class}: empty hands");
        assert_eq!(offers(&["locked", "holding.lockpick"]), [pick, open, bash], "{class}");
        assert_eq!(offers(&["locked", "holding.lockpick", "has.key"]), [open, bash], "{class}: the key wins");
        assert_eq!(offers(&["trapped", "holding.probe"]), [probe, open], "{class}");
    }
}

#[test]
fn over_a_real_install_every_binding_matches_records_and_each_resolves_its_class() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs;
    let mut db = mw_records::load(&vfs, &install.game_files()).expect("the records load").db;
    apply(&mut db);
    let app = rebuilt(&db);
    let defs = app.world().resource::<InteractionData>();
    let uses = app.world().resource::<ObjectUseData>();
    let mut ids: Vec<(String, &str)> = Vec::new();
    ids.extend(db.iter::<tes3::esp::MiscItem>().map(|(id, _)| (id.as_str().to_owned(), "misc")));
    ids.extend(db.iter::<tes3::esp::Static>().map(|(id, _)| (id.as_str().to_owned(), "stat")));
    ids.extend(db.iter::<tes3::esp::Book>().map(|(id, _)| (id.as_str().to_owned(), "book")));
    ids.extend(db.iter::<tes3::esp::RepairItem>().map(|(id, _)| (id.as_str().to_owned(), "repa")));
    let mut per_class: BTreeMap<String, usize> = BTreeMap::new();
    for (id, class) in &ids {
        let facts = ObjectFacts { record: RecordId::new(id), model: None, class: TagId::of(class) };
        if let Some(c) = defs.prop_class(&facts) {
            assert!(uses.table().class(c).is_some(), "{id}: class {c} not defined");
            *per_class.entry(c.as_str().to_owned()).or_default() += 1;
        }
    }
    println!("records per prop class: {per_class:?}");
    for (id, bind) in db.iter::<BindData>() {
        let hits = match (&bind.matcher.prefix, &bind.matcher.class) {
            (Some(prefix), _) => ids.iter().filter(|(i, _)| i.to_ascii_lowercase().starts_with(&prefix.to_ascii_lowercase())).count(),
            (None, Some(class)) => ids.iter().filter(|(_, c)| c == class).count(),
            _ => 0,
        };
        println!("  {id}: {hits} records");
        if hits == 0
            && let Some(stem) = bind.matcher.prefix.as_deref().and_then(|p| p.rsplit('_').next())
        {
            let near: Vec<&str> = ids.iter().map(|(i, _)| i.as_str()).filter(|i| i.to_ascii_lowercase().contains(stem)).take(12).collect();
            println!("    records with {stem:?}: {near:?}");
        }
        assert!(hits > 0, "{id}: matches no record of the install");
    }
    for class in uses.table().classes.keys() {
        assert!(per_class.contains_key(class.as_str()), "{class}: no record is one: {per_class:?}");
    }
}
