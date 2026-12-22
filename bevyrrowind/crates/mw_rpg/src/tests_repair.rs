//! Merchant repair (A6), exact: which stacks are listed, their order and prices, the purchase's effects and a stale row.
//! Made-up items, vanilla GMSTs (`fRepairMult` 1), and even terms (the buying offer is the base price).

use mw_stats::MwGmst;
use sf_records::{RecordDb, RecordId};
use sf_rpg::service::{EntryDetail, EntryRefusal, ServiceEffect};
use sf_rpg::{AttrValue, Attrs, Holder, Loadout, PlayerId, StackId};
use tes3::esp::{Armor, Clothing, Lockpick, RepairItem, Weapon, WeaponType};

use crate::{ATTR_HEALTH, BarterTerms, PartyTerms, repair_entries, repair_entry, repair_purchase};

const P: PlayerId = PlayerId::HOST;

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn even() -> BarterTerms {
    let side = PartyTerms { mercantile: 30.0, luck: 40.0, personality: 40.0, fatigue_term: 1.25 };
    BarterTerms { merchant_is_creature: false, disposition: 50, pc: side, npc: side }
}

fn weapon(name: &str, value: u32, health: u16, weapon_type: WeaponType) -> Weapon {
    let mut w = Weapon { name: name.into(), ..Default::default() };
    (w.data.value, w.data.health, w.data.weapon_type) = (value, health, weapon_type);
    w
}

fn db() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, id("sword"), weapon("moss Sword", 100, 400, WeaponType::LongBladeOneHand)).unwrap();
    db.define(src, id("axe"), weapon("Bog Axe", 1000, 400, WeaponType::AxeOneHand)).unwrap();
    db.define(src, id("dart"), weapon("Dart", 1, 10, WeaponType::MarksmanThrown)).unwrap();
    db.define(src, id("husk"), weapon("Husk", 5, 0, WeaponType::AxeOneHand)).unwrap();
    let mut hat = Armor { name: "Clay Hat".into(), ..Default::default() };
    (hat.data.value, hat.data.health) = (20, 100);
    db.define(src, id("hat"), hat).unwrap();
    let mut pick = Lockpick { name: "Pick".into(), ..Default::default() };
    pick.data.uses = 25;
    db.define(src, id("pick"), pick).unwrap();
    let mut hammer = RepairItem { name: "Hammer".into(), ..Default::default() };
    hammer.data.uses = 10;
    db.define(src, id("hammer"), hammer).unwrap();
    db.define(src, id("ring"), Clothing { name: "Ring".into(), ..Default::default() }).unwrap();
    db
}

fn worn_to(health: i64) -> Attrs {
    Attrs::new().with(ATTR_HEALTH, AttrValue::Int(health))
}

/// The items of the rows, in order.
fn listed(l: &Loadout) -> Vec<String> {
    repair_entries(&db(), P, l, Some(even()), &MwGmst::vanilla()).iter().map(|e| e.label.0.as_str().to_owned()).collect()
}

fn price(item: &str, health: i64, count: u32) -> i64 {
    let mut l = Loadout::new();
    l.add(id(item), count, worn_to(health)).unwrap();
    repair_entries(&db(), P, &l, Some(even()), &MwGmst::vanilla())[0].price
}

#[test]
fn whole_items_and_tools_are_not_listed() {
    let mut l = Loadout::new();
    l.add(id("sword"), 1, Attrs::new()).unwrap();
    l.add(id("axe"), 1, worn_to(400)).unwrap();
    for item in ["pick", "hammer", "dart", "husk", "ring"] {
        l.add(id(item), 1, worn_to(0)).unwrap();
    }
    assert_eq!(listed(&l), [""; 0], "whole, tools, thrown, no health at all, a ring");
    let hat = l.add(id("hat"), 1, worn_to(0)).unwrap();
    let rows = repair_entries(&db(), P, &l, Some(even()), &MwGmst::vanilla());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].detail, EntryDetail::Item { holder: Holder::Player(P), stack: hat, condition: 0, max: 100 });
}

#[test]
fn rows_are_sorted_by_name() {
    let mut l = Loadout::new();
    for (item, health) in [("sword", 10), ("hat", 10), ("axe", 10), ("sword", 9)] {
        l.add(id(item), 1, worn_to(health)).unwrap();
    }
    assert_eq!(listed(&l), ["axe", "hat", "sword", "sword"], "Bog Axe, Clay Hat, moss Sword: without case");
    let rows = repair_entries(&db(), P, &l, Some(even()), &MwGmst::vanilla());
    let conditions: Vec<i32> = rows.iter().filter_map(|e| if let EntryDetail::Item { condition, .. } = e.detail { Some(condition) } else { None }).collect();
    assert_eq!(conditions, [10, 10, 10, 9], "the same name keeps the inventory's order, each stack its own row");
}

#[test]
fn the_price_is_openmws() {
    // p = 100, r = int(400 / 100) = 4, x = int(350 / 4) = 87.
    assert_eq!(price("sword", 50, 1), 87);
    // Worth more than its health: r = max(1, int(0.4)) = 1, x = 350.
    assert_eq!(price("axe", 50, 1), 350);
    // `OpenMW` prices the stack entry once, whatever its count.
    assert_eq!(price("sword", 50, 3), 87);
    // Nearly whole: x = int(1 / 4) = 0, at least 1.
    assert_eq!(price("sword", 399, 1), 1);
}

#[test]
fn a_stale_row_is_refused() {
    let (db, g) = (db(), MwGmst::vanilla());
    let mut l = Loadout::new();
    let sword = l.add(id("sword"), 1, worn_to(50)).unwrap();
    let whole = l.add(id("hat"), 1, Attrs::new()).unwrap();
    let buy = |l: &Loadout, stack| repair_purchase(&db, P, l, Some(even()), &g, &repair_entry(P, stack));
    assert_eq!(
        buy(&l, sword),
        Ok(vec![
            ServiceEffect::Pay { amount: 87 },
            ServiceEffect::SetAttr { holder: Holder::Player(P), stack: sword, key: id(ATTR_HEALTH), value: None },
        ])
    );
    assert_eq!(buy(&l, whole), Err(EntryRefusal::Unknown), "whole");
    assert_eq!(buy(&l, StackId(99)), Err(EntryRefusal::Unknown), "never there");
    l.set_attr(sword, id(ATTR_HEALTH), None).unwrap();
    assert_eq!(buy(&l, sword), Err(EntryRefusal::Unknown), "mended meanwhile");
    l.set_attr(sword, id(ATTR_HEALTH), Some(AttrValue::Int(50))).unwrap();
    l.remove(&id("sword"), 1).unwrap();
    assert_eq!(buy(&l, sword), Err(EntryRefusal::Unknown), "gone");
}
