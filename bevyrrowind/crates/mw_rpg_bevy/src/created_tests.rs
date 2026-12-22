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

/// A made sword in the player's hand is what a fight and a bash read; after a load without it neither has it.
#[test]
fn a_made_sword_in_the_hand_is_in_the_fight_until_a_load_takes_it() {
    use mw_player_bevy::defense::{DefenseRecords, weapon_stats};
    use tes3::esp::{Weapon, WeaponData, WeaponType};
    let mut db = RecordDb::over(test_records::db(&[]));
    db.register::<Weapon>("WEAP").unwrap();
    db.add_serde_codec::<Weapon>("WEAP").unwrap();
    let db = Arc::new(db);
    let mut app = App::new();
    app.insert_resource(Rpg::new(db.clone()).unwrap());
    crate::inventory::add(&mut app, Some(db.clone()));
    app.insert_resource(DefenseRecords::new(db.clone(), mw_actors::equip::EquipRules::from_db(&db), 1.0));
    let data = WeaponData { weapon_type: WeaponType::LongBladeOneHand, chop_max: 21, health: 50, ..WeaponData::default() };
    let id = get_or_create(app.world_mut(), "WEAP", "sword", &Weapon { data, ..Weapon::default() }).unwrap();
    let rules = mw_rpg::MwEquipRules::from_records(&app.world().resource::<ItemRecords>().0);
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    let stack = rpg.state.pc.loadout.add(id.clone(), 1, Attrs::new()).unwrap();
    rules.equip(&mut rpg.state.pc.loadout, stack).unwrap();
    let seen = |app: &App| {
        let rpg = app.world().resource::<Rpg>();
        let fight = app.world().resource::<DefenseRecords>().db().get::<Weapon>(&id).map(|w| weapon_stats(w).ranges[0].1);
        (fight, crate::bash::held_weapon(&rpg.state.pc, rpg.records()).map(|w| w.best_max))
    };
    assert_eq!(seen(&app), (Some(21.0), Some(21.0)));
    crate::created::replace(app.world_mut(), sf_save_bevy::sections::RecordOverlay::default());
    assert_eq!(seen(&app), (None, None));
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
