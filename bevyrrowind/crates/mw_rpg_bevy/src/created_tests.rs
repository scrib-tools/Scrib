//! Records made in play, over made-up content.

use std::sync::Arc;

use bevy_app::App;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_records::{RecordDb, RecordId};
use sf_rpg::Attrs;
use tes3::esp::{Alchemy, AlchemyData};

use crate::created::{CreateError, CreatedRecords, get_or_create};
use crate::dialogue::Rpg;
use crate::effects::test_records::{self, RESTORE_HEALTH_POTION};
use crate::inventory::{ItemRecords, TakeKind};
use crate::inventory_ui::item_info;

pub(crate) fn brew(name: &str, value: u32) -> Alchemy {
    Alchemy {
        id: "the caller's own".into(),
        name: name.into(),
        mesh: "m\\flask.nif".into(),
        icon: "m\\flask.tga".into(),
        data: AlchemyData { weight: 0.5, value, ..AlchemyData::default() },
        ..Alchemy::default()
    }
}

fn app() -> (App, Arc<RecordDb>) {
    let db = test_records::db(&[]);
    let mut app = App::new();
    app.insert_resource(Rpg::new(db.clone()).unwrap());
    crate::inventory::add(&mut app, Some(db.clone()));
    (app, db)
}

fn make(app: &mut App, potion: &Alchemy) -> RecordId {
    get_or_create(app.world_mut(), "ALCH", "potion", potion).unwrap()
}

#[test]
fn the_same_potion_twice_is_one_record_and_one_stack() {
    let (mut app, _) = app();
    let (a, b) = (make(&mut app, &brew("Tonic", 9)), make(&mut app, &Alchemy { id: "another".into(), ..brew("Tonic", 9) }));
    assert_eq!((a.as_str(), &a), ("save:potion.0", &b), "the value's own id does not count");
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    for id in [a, b] {
        rpg.state.pc.loadout.add(id, 1, Attrs::new()).unwrap();
    }
    assert_eq!(rpg.state.pc.loadout.inventory().stacks().iter().map(|s| s.count).collect::<Vec<_>>(), [2]);
}

#[test]
fn another_name_is_another_record() {
    let (mut app, _) = app();
    let ids = [make(&mut app, &brew("Tonic", 9)), make(&mut app, &brew("Bitter tonic", 9)), make(&mut app, &brew("Tonic", 10))];
    assert_eq!(ids.each_ref().map(RecordId::as_str), ["save:potion.0", "save:potion.1", "save:potion.2"]);
}

#[test]
fn a_content_potion_is_never_reused() {
    let (mut app, db) = app();
    let content = RecordId::new(RESTORE_HEALTH_POTION);
    let before = db.get::<Alchemy>(&content).unwrap().clone();
    let id = make(&mut app, &before);
    assert_ne!(id, content);
    assert_eq!((db.get::<Alchemy>(&content), db.get::<Alchemy>(&id)), (Some(&before), None), "the shared content is as it was");
    // Content that sits on the next id keeps it: that id is passed over.
    let mut more = RecordDb::over(db);
    let src = more.add_source("mod", &[]);
    more.define(src, RecordId::new("save:potion.0"), brew("A mod's", 1)).unwrap();
    app.insert_resource(CreatedRecords::new(Arc::new(more)));
    assert_eq!(make(&mut app, &brew("Tonic", 9)).as_str(), "save:potion.1");
}

#[test]
fn a_created_potion_shows_its_name_weight_value_and_picture() {
    let (mut app, _) = app();
    let id = make(&mut app, &brew("Tonic", 9));
    let records = app.world().resource::<ItemRecords>();
    let info = item_info(&records.0, &id);
    assert_eq!((info.name.as_str(), info.weight, info.value), ("Tonic", 0.5, 9));
    assert_eq!(info.icon.as_deref(), Some("sf_ui_content://icons/m/flask.dds"));
    assert_eq!(crate::item_pictures::model(&records.0, &id).as_deref(), mw_world::source::resolve_base(&records.0, id.as_str()).unwrap().model.as_deref());
    assert_eq!(records.kind(&id), Some(TakeKind::Item), "it can be picked up");
    assert!(app.world().resource::<Rpg>().records().get::<Alchemy>(&id).is_some(), "the trade's records have it");
}

/// Nothing is left behind by a value that can't be kept, and no id by a run without records.
#[test]
fn a_record_that_cannot_be_stored_is_refused() {
    let (mut app, _) = app();
    let made = |app: &App| app.world().resource::<CreatedRecords>().overlay().created.len();
    for (kind, potion) in [("NOPE", brew("Tonic", 9)), ("WEAP", brew("Tonic", 9)), ("ALCH", Alchemy { data: AlchemyData { weight: f32::NAN, ..AlchemyData::default() }, ..brew("Tonic", 9) })] {
        let refused = get_or_create(app.world_mut(), kind, "potion", &potion);
        assert!(matches!(refused, Err(CreateError::Value(_))), "{kind}: {refused:?}");
        assert_eq!(made(&app), 0);
    }
    assert_eq!(get_or_create(App::new().world_mut(), "ALCH", "potion", &brew("Tonic", 9)), Err(CreateError::NoRecords));
}

/// A saved record file (dev builds) swaps the screens' records: the created ones go over the new content.
#[test]
fn a_reloaded_content_keeps_the_created_records() {
    let (mut app, db) = app();
    let id = make(&mut app, &brew("Tonic", 9));
    app.insert_resource(LiveRecords(db));
    app.update();
    assert!(app.world().resource::<LiveRecords>().0.get::<Alchemy>(&id).is_some());
    let second = make(&mut app, &brew("Second", 9));
    assert!(app.world().resource::<LiveRecords>().0.get::<Alchemy>(&second).is_some());
}

/// A record file saved in the same frame as a brew, before `follow_reload` saw it: the new content stays.
#[test]
fn a_record_made_right_after_a_reload_keeps_the_new_content() {
    let (mut app, db) = app();
    let content = |name: &str| {
        let mut db = RecordDb::over(db.clone());
        let src = db.add_source("file", &[]);
        db.define(src, RecordId::new("p_file"), brew(name, 1)).unwrap();
        LiveRecords(Arc::new(db))
    };
    let named = |app: &App, id: &str| app.world().resource::<LiveRecords>().0.get::<Alchemy>(&RecordId::new(id)).map(|p| p.name.clone());
    app.insert_resource(content("Old"));
    app.update();
    for name in ["New", "Newer"] {
        app.insert_resource(content(name));
        let id = make(&mut app, &brew(name, 9));
        assert_eq!((named(&app, "p_file").as_deref(), named(&app, id.as_str()).as_deref()), (Some(name), Some(name)));
        app.update();
        assert_eq!((named(&app, "p_file").as_deref(), named(&app, id.as_str()).as_deref()), (Some(name), Some(name)));
    }
}

/// The saved layout of a potion is the `tes3` crate's `Alchemy`. Saves hold it, so it may not change unseen: a field the
/// crate adds has no default there, and every potion of an older save would be left out
/// ([`a_potion_without_a_field_of_today_is_left_out`]). When this fails after an update of the crate: raise
/// `RECORDS_VERSION`, give `sf_save_bevy::sections::records` a migration step that brings the old layout over, and
/// only then change the text here.
#[test]
fn the_saved_layout_of_a_potion_is_pinned() {
    use tes3::esp::{AttributeId2, Effect, EffectId2, EffectRange, SkillId2};
    let (mut app, _) = app();
    let effect = Effect { magic_effect: EffectId2::DrainSkill, skill: SkillId2::Alchemy, attribute: AttributeId2::Luck, range: EffectRange::OnSelf, area: 1, duration: 2, min_magnitude: 3, max_magnitude: 4 };
    make(&mut app, &Alchemy { script: "s".into(), effects: vec![effect], ..brew("Tonic", 9) });
    let value = &app.world().resource::<CreatedRecords>().overlay().created[0].value;
    assert_eq!(format!("{value:?}"), POTION_LAYOUT);
}

const POTION_LAYOUT: &str = concat!(
    r#"Struct([("flags", String("")), ("id", String("")), ("name", String("Tonic")), ("script", String("s")), "#,
    r#"("mesh", String("m\\flask.nif")), ("icon", String("m\\flask.tga")), ("effects", Seq([Struct(["#,
    r#"("magic_effect", Enum { variant: "DrainSkill", payload: None }), ("skill", Enum { variant: "Alchemy", payload: None }), "#,
    r#"("attribute", Enum { variant: "Luck", payload: None }), ("range", Enum { variant: "OnSelf", payload: None }), "#,
    r#"("area", U64(1)), ("duration", U64(2)), ("min_magnitude", U64(3)), ("max_magnitude", U64(4))])])), "#,
    r#"("data", Struct([("weight", F64(0.5)), ("value", U64(9)), ("flags", String(""))]))])"#,
);

/// What the pinned layout is there for: no field of the record has a default, and one too many is ignored.
#[test]
fn a_potion_without_a_field_of_today_is_left_out() {
    use sf_save_bevy::sections::SavedValue;
    type Fields = Vec<(String, SavedValue)>;
    let (mut app, _) = app();
    let id = make(&mut app, &brew("Tonic", 9));
    let whole = app.world().resource::<CreatedRecords>().overlay().clone();
    let mut load = |edit: &dyn Fn(&mut Fields)| {
        let mut overlay = whole.clone();
        let SavedValue::Struct(fields) = &mut overlay.created[0].value else { panic!("a struct") };
        edit(fields);
        crate::created::replace(app.world_mut(), overlay.clone());
        assert_eq!(*app.world().resource::<CreatedRecords>().overlay(), overlay, "the save's entry is kept either way");
        app.world().resource::<ItemRecords>().0.get::<Alchemy>(&id).map(|p| p.name.clone())
    };
    assert_eq!(load(&|_| {}).as_deref(), Some("Tonic"));
    assert_eq!(load(&|f| f.push(("of_tomorrow".into(), SavedValue::I64(1)))).as_deref(), Some("Tonic"));
    assert_eq!(load(&|f| f.retain(|(name, _)| name != "script")), None);
}

/// The whole layer is built again for each new record: what the 500th costs.
#[test]
#[ignore = "measurement: the time of one more created record"]
fn time_one_more_record() {
    let (mut app, _) = app();
    for n in 0..500 {
        make(&mut app, &brew("Tonic", n));
    }
    let start = std::time::Instant::now();
    make(&mut app, &brew("Tonic", 500));
    println!("one more over 500: {:?}", start.elapsed());
}
