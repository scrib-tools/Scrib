//! Repair at a smith over the dialogue, headless: made-up damaged gear, the host's own prices.

use mw_rpg::{ATTR_HEALTH, MwEquipRules, repair_entry};
use sf_rpg::{AttrValue, StackId};
use tes3::esp::{Armor, Weapon, WeaponType};

use super::*;

/// The smith (100 gold) and the player with `gold`; "sword" (Moss Sword, 400) and "hat" (Clay Hat, 100).
fn smith(gold: u32) -> (App, Entity) {
    app_with(gold, ServiceFlags::OFFERS_REPAIRS, |db, src| {
        let mut sword = Weapon { name: "Moss Sword".into(), ..Default::default() };
        (sword.data.value, sword.data.health, sword.data.weapon_type) = (100, 400, WeaponType::LongBladeOneHand);
        db.define(src, id("sword"), sword).unwrap();
        let mut hat = Armor { name: "Clay Hat".into(), ..Default::default() };
        (hat.data.value, hat.data.health) = (20, 100);
        db.define(src, id("hat"), hat).unwrap();
    })
}

fn give(app: &mut App, item: &str, health: Option<i64>) -> StackId {
    let attrs = health.map_or_else(Attrs::new, |h| Attrs::new().with(ATTR_HEALTH, AttrValue::Int(h)));
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(id(item), 1, attrs).unwrap()
}

fn row(stack: StackId) -> EntryId {
    repair_entry(PlayerId::HOST, stack)
}

fn stacks(app: &App, item: &str) -> Vec<(StackId, u32, bool)> {
    let l = &app.world().resource::<Rpg>().state.pc.loadout;
    let whole = |a: &Attrs| a.get(&id(ATTR_HEALTH)).is_none();
    l.inventory().stacks().iter().filter(|s| s.item == id(item)).map(|s| (s.id, s.count, whole(&s.attrs))).collect()
}

#[test]
fn repair_mends_the_item_and_moves_the_gold() {
    let (mut app, dialogue) = smith(1000);
    let sword = give(&mut app, "sword", Some(50));
    let hat = give(&mut app, "hat", Some(10));
    let screen = open_service(&mut app, dialogue, MwService::Repair);
    let v = view(&mut app, screen);
    assert_eq!(v.title(), &label("sRepair"));
    assert_eq!(v.order(), [row(hat), row(sword)]);
    let price = v.row(&row(sword)).unwrap().entry.price;
    assert!(price > 0);
    app.world_mut().resource_mut::<Messages<UiFeelEvent>>().clear();
    // No question: nothing but gold is spent.
    let bought = view(&mut app, screen).activate(&row(sword)).expect("buys at once");
    send(&mut app, screen, bought);
    let paid = 1000 - u64::try_from(price).unwrap();
    assert_eq!((gold(&app), app.world().resource::<Rpg>().services.gold(TRAINER)), (paid, Some(100 + price)));
    assert_eq!(stacks(&app, "sword"), [(sword, 1, true)]);
    app.update();
    let v = view(&mut app, screen);
    let shown = (v.order().to_vec(), v.player_gold());
    assert_eq!(shown, (vec![row(hat)], paid), "it leaves the list, which stays open");
    let heard: Vec<_> = app.world_mut().resource_mut::<Messages<UiFeelEvent>>().drain().map(|e| (e.action, e.variant)).collect();
    let [(action, Some(service))] = &heard[..] else { panic!("one sound: {heard:?}") };
    let mut db = RecordDb::new();
    sf_ui::motion::register_feel_kind(&mut db).unwrap();
    let src = db.add_source("base", &[]);
    let _ = sf_records::apply_record_file(&mut db, src, &mw_base::GAME.text("records/self_repair.ron"), sf_records::RecordFormat::Ron).unwrap();
    let feel = sf_ui::motion::FeelTable::from_db(&db);
    let sound = |service: &str| feel.resolve(action, Some(service)).sound.map(|s| s.as_str().to_ascii_lowercase());
    assert_eq!((sound(service), sound("mw.training")), (Some("repair".to_owned()), None));
    // The same press again finds nothing to mend and takes nothing.
    let again = buy_from(&mut app, screen, MwService::Repair, row(sword));
    assert_eq!((refused(&again), gold(&app)), (vec![EntryRefusal::Unknown], paid));
}

/// Two presses in one frame, before the screen heard of the first.
#[test]
fn a_double_press_pays_once() {
    let (mut app, dialogue) = smith(1000);
    let sword = give(&mut app, "sword", Some(50));
    let screen = open_service(&mut app, dialogue, MwService::Repair);
    let price = view(&mut app, screen).row(&row(sword)).unwrap().entry.price;
    let request = ServiceRequest::BuyEntry { provider: TRAINER, kind: MwService::Repair.kind(), entry: row(sword) };
    for _ in 0..2 {
        app.world_mut().write_message(ServiceScreenEvent { screen, intent: ServiceIntent::Request(request.clone()) });
    }
    app.update();
    assert_eq!(gold(&app), 1000 - u64::try_from(price).unwrap());
}

#[test]
fn a_worn_piece_stays_worn_after_repair() {
    let (mut app, dialogue) = smith(1000);
    // A whole one in the bag, which the mended one must not vanish into.
    give(&mut app, "hat", None);
    let hat = give(&mut app, "hat", Some(10));
    let slots = |app: &App| app.world().resource::<Rpg>().state.pc.loadout.equipped().collect::<Vec<_>>();
    {
        let mut rpg = app.world_mut().resource_mut::<Rpg>();
        let rules = MwEquipRules::from_records(&rpg.content.records);
        rules.equip(&mut rpg.state.pc.loadout, hat).unwrap();
    }
    let worn = slots(&app);
    assert_eq!(worn.iter().map(|(_, s)| *s).collect::<Vec<_>>(), [hat]);
    let screen = open_service(&mut app, dialogue, MwService::Repair);
    buy_from(&mut app, screen, MwService::Repair, row(hat));
    assert_eq!(slots(&app), worn, "the same stack in the same slot");
    assert!(stacks(&app, "hat").contains(&(hat, 1, true)));
}

#[test]
fn a_repaired_piece_joins_its_plain_stack() {
    let (mut app, dialogue) = smith(1000);
    let plain = give(&mut app, "hat", None);
    let hat = give(&mut app, "hat", Some(10));
    let screen = open_service(&mut app, dialogue, MwService::Repair);
    buy_from(&mut app, screen, MwService::Repair, row(hat));
    assert_eq!(stacks(&app, "hat"), [(plain, 2, true)]);
}

#[test]
fn the_rows_show_item_names() {
    let (mut app, dialogue) = smith(1000);
    let sword = give(&mut app, "sword", Some(50));
    app.insert_resource(words());
    let screen = open_service(&mut app, dialogue, MwService::Repair);
    let v = view(&mut app, screen);
    let row = v.row(&row(sword)).unwrap().entry.clone();
    assert!(matches!(row.detail, EntryDetail::Item { condition: 50, max: 400, .. }), "{:?}", row.detail);
    let texts = app.world().get::<ServiceListScreen>(screen).unwrap().texts.clone();
    let labels = app.world().resource::<ServiceLabels>();
    assert_eq!((labels.text(&row.label.0), labels.text(&row.id.0)), ("Moss Sword".into(), "Moss Sword".into()));
    assert_eq!(labels.text(&texts.empty.unwrap().0), "You have nothing that needs repair.");
    assert!(plain(&labels.text(&texts.bought.unwrap().0)).starts_with("{entry} repaired for {price}"));
}

#[test]
fn repair_is_refused_when_the_gold_is_short() {
    let (mut app, dialogue) = smith(1);
    let sword = give(&mut app, "sword", Some(50));
    let screen = open_service(&mut app, dialogue, MwService::Repair);
    let v = view(&mut app, screen);
    assert_eq!(v.row(&row(sword)).unwrap().reason, Some(RowReason::TooExpensive));
    assert_eq!(v.activate(&row(sword)), None, "a greyed row");
    let events = buy_from(&mut app, screen, MwService::Repair, row(sword));
    assert_eq!(refused(&events), [EntryRefusal::TooExpensive]);
    assert_eq!((gold(&app), stacks(&app, "sword")), (1, vec![(sword, 1, false)]));
}
