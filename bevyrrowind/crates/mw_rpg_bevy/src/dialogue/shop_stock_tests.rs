//! A merchant's stock over made-up records: levelled lists rolled once, the restock mark, the look and a search of the body
//! agreeing with it, creature merchants, a store that already exists.

use std::sync::Arc;

use mw_actors::held::{LevelledSeed, inventory_items};
use mw_game_core::player::HOST_KEY;
use mw_rpg::{MwSheets, NoSheets, is_restocking, worn_items};
use mw_stats::{MwGmst, MwTable, SkillInfo, openmw_rules};
use sf_rpg::service::{ServiceEventKind, SessionId};
use sf_rpg::{Attrs, Holder, ItemStack, PlayerId, StackId};
use sf_stats_bevy::sf_stats::{Inputs, Sheet, StatOp, StatOwner};
use tes3::esp::{Clothing, ClothingType, CreatureFlags, FixedString, LeveledItem, LeveledItemFlags, MiscItem, ServiceFlags, Weapon, WeaponType};

use super::super::services::tests::barter;
use super::super::{Rpg, id};
use super::*;
use crate::body_loot::body_store;
use crate::inventory::{GOLD, move_stack};

const SHOP: ActorKey = ActorKey(0x51_0000_0000_0000_0001);
/// The player's level in these shops: above every entry a level 1 look can roll.
const LEVEL: u16 = 10;
const GARMENTS: [&str; 5] = ["rag_robe", "plain_robe", "blue_robe", "fine_robe", "silk_robe"];

fn inventory(items: &[(i32, &str)]) -> Vec<(i32, FixedString<32>)> {
    items.iter().map(|&(n, i)| (n, String::from(i).into())).collect()
}

/// Trinkets and robes at level 1 and at level 10, lists over them, and what `more` adds. A level 1 roll never gives the
/// level 10 things, a level 10 roll never the level 1 ones.
fn db(more: impl FnOnce(&mut RecordDb, sf_records::SourceId)) -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for item in ["bead", "bell", "bowl", "gem", "globe", "goblet", GOLD, "gold_100"] {
        db.define(src, id(item), MiscItem { id: item.into(), ..Default::default() }).unwrap();
    }
    for (value, robe) in (1..).zip(GARMENTS) {
        let mut garment = Clothing { id: robe.into(), ..Default::default() };
        garment.data.clothing_type = ClothingType::Robe;
        garment.data.value = value;
        db.define(src, id(robe), garment).unwrap();
    }
    for (club, damage) in [("stick", 2), ("mace", 9)] {
        let mut weapon = Weapon { id: club.into(), mesh: "w\\club.nif".into(), ..Default::default() };
        weapon.data.weapon_type = WeaponType::BluntOneHand;
        weapon.data.chop_max = damage;
        weapon.data.speed = 1.0;
        db.define(src, id(club), weapon).unwrap();
    }
    let lists: [(&str, &[(&str, u16)]); 4] = [
        ("any_trinket", &[("bead", 1), ("bell", 1), ("bowl", 1), ("gem", 10), ("globe", 10), ("goblet", 10)]),
        ("any_robe", &[("rag_robe", 1), ("plain_robe", 1), ("blue_robe", 1), ("fine_robe", 10), ("silk_robe", 10)]),
        ("any_club", &[("stick", 1), ("mace", 10)]),
        ("any_purse", &[("gold_100", 1)]),
    ];
    for (list, items) in lists {
        let items = items.iter().map(|(i, l)| ((*i).to_owned(), *l)).collect();
        db.define(src, id(list), LeveledItem { id: list.into(), items, ..Default::default() }).unwrap();
    }
    more(&mut db, src);
    db
}

fn merchant(name: &str, items: &[(i32, &str)]) -> Npc {
    let mut npc = Npc { id: name.into(), name: name.into(), inventory: inventory(items), ..Default::default() };
    npc.ai_data.services = ServiceFlags::BARTERS_MISC_ITEMS | ServiceFlags::BARTERS_CLOTHING | ServiceFlags::BARTERS_WEAPONS;
    npc.data.gold = 100;
    npc
}

/// [`db`] with one merchant, `peddler`, carrying `items`.
fn shop(items: &[(i32, &str)]) -> RecordDb {
    db(|db, src| db.define(src, id("peddler"), merchant("peddler", items)).unwrap())
}

fn stacks(store: &CharacterRpg) -> Vec<(&str, u32)> {
    store.loadout.inventory().stacks().iter().map(|s| (s.item.as_str(), s.count)).collect()
}

/// The host player at [`LEVEL`], nobody else.
struct Levelled(MwTable, Sheet);

impl MwSheets for Levelled {
    fn table(&self) -> Option<&MwTable> {
        Some(&self.0)
    }

    fn player(&self, player: PlayerId) -> Option<&Sheet> {
        (player == PlayerId::HOST).then_some(&self.1)
    }

    fn actor(&self, _: ActorKey) -> Option<&Sheet> {
        None
    }
}

fn levelled() -> Levelled {
    let skill = |_| SkillInfo { governing: 0, specialization: 0, use_values: [1.0, 0.0, 0.0, 0.0] };
    let table = MwTable::with_skills(std::array::from_fn(skill)).unwrap();
    let rules = openmw_rules(&table, &MwGmst::vanilla());
    let inputs = Inputs { is_player: true, ..Inputs::default() };
    let level = StatOp::SetBase { stat: table.idx.level, value: f32::from(LEVEL) };
    let sheet = mw_stats::new_sheet(&table, &rules, StatOwner::Player(HOST_KEY), &inputs, &[level]).0;
    Levelled(table, sheet)
}

/// A host with `base` standing at [`SHOP`].
fn host(db: RecordDb, base: &str) -> Rpg {
    let mut rpg = Rpg::new(Arc::new(db)).unwrap();
    assert!(rpg.add_actor(SHOP, &id(base), "Test Street"));
    rpg
}

/// Talks to the merchant and presses Barter: the session.
fn trade(rpg: &mut Rpg, sheets: &dyn MwSheets) -> SessionId {
    let (mut talk, mut view) = rpg.open(SHOP, sheets).unwrap();
    rpg.request_at(&mut talk, &mut view, &barter(), sheets, 3);
    let opened = rpg.take_service_events().into_iter().find_map(|e| match e.kind {
        ServiceEventKind::ServiceOpened { session, .. } => session,
        _ => None,
    });
    opened.expect("the barter window opened")
}

/// What the barter window lists with a price, by item.
fn offered(rpg: &Rpg, session: SessionId) -> Vec<RecordId> {
    let quotes = rpg.trade_quotes(session, &NoSheets, 4).unwrap();
    let store = &rpg.state.inventories[&SHOP].loadout;
    let item = |stack: StackId| store.inventory().get(stack).unwrap().item.clone();
    quotes.provider.into_iter().filter(|(_, price)| price.is_some()).map(|(stack, _)| item(stack)).collect()
}

#[test]
fn a_merchants_levelled_list_fills_the_stock_once() {
    let mut rpg = host(shop(&[(1, "bowl"), (3, "any_trinket"), (2, "any_purse")]), "peddler");
    let sheets = levelled();
    let session = trade(&mut rpg, &sheets);
    let stock = rpg.state.inventories[&SHOP].clone();
    let [("bowl", 1), (pick, 3), (GOLD, 2)] = stacks(&stock)[..] else { panic!("{:?}", stacks(&stock)) };
    assert!(["gem", "globe", "goblet"].contains(&pick), "rolled at the player's level: {pick}");
    assert_eq!(offered(&rpg, session), [id("bowl"), id(pick)], "for sale");
    // Sold out stays sold out: the next visit does not roll again, whatever the level.
    let sold = stock.loadout.inventory().stacks()[1].id;
    move_stack(&mut rpg.state, Holder::Actor(SHOP), Holder::Player(PlayerId::HOST), sold, 3).unwrap();
    trade(&mut rpg, &NoSheets);
    assert_eq!(stacks(&rpg.state.inventories[&SHOP]), [("bowl", 1), (GOLD, 2)]);
}

#[test]
fn the_same_merchant_rolls_the_same() {
    let db = shop(&[(1, "any_trinket"), (1, "any_trinket"), (1, "any_trinket")]);
    let seed = |key: u128| seed_store(&db, &id("peddler"), ActorKey(key), LEVEL);
    assert_eq!(seed(SHOP.0), seed(SHOP.0));
    assert!((1..20).any(|other| seed(other) != seed(SHOP.0)), "another merchant of the record rolls their own");
}

#[test]
fn a_restocking_list_marks_what_it_gives() {
    let each = |db: &mut RecordDb, src| {
        let leveled_item_flags = LeveledItemFlags::CALCULATE_FOR_EACH_ITEM;
        let items = vec![("bead".to_owned(), 1), ("bell".to_owned(), 1)];
        db.define(src, id("each_trinket"), LeveledItem { id: "each_trinket".into(), leveled_item_flags, items, ..Default::default() }).unwrap();
        db.define(src, id("peddler"), merchant("peddler", &[(-4, "any_trinket"), (-6, "each_trinket"), (1, "any_trinket")])).unwrap();
    };
    let store = seed_store(&db(each), &id("peddler"), SHOP, LEVEL);
    let count = |marked: bool| -> u32 { store.loadout.inventory().stacks().iter().filter(|s| is_restocking(&s.attrs) == marked).map(|s| s.count).sum() };
    assert_eq!((count(true), count(false)), (10, 1), "{store:?}");
}

/// Many merchants, each dressed from the record alone: at a level where the list gives other robes, the store still has the
/// one they are seen in, worn and so not for sale, and no second one; a search of the body opens the same store.
#[test]
fn a_merchant_offers_no_other_garment_than_the_one_they_wear() {
    let names: Vec<String> = (0..12).map(|n| format!("tailor_{n}")).collect();
    let mut worn_robes = std::collections::BTreeSet::new();
    for sign in [1, -1] {
        for name in &names {
            let items = [(sign, "any_robe"), (1, "any_club"), (1, "any_trinket")];
            let db = db(|db, src| db.define(src, id(name), merchant(name, &items)).unwrap());
            let rolled = inventory_items(&db, &id(name), items, LevelledSeed::BY_RECORD);
            let robe = rolled[0].clone();
            let mut rpg = host(db, name);
            let session = trade(&mut rpg, &levelled());
            let store = rpg.state.inventories[&SHOP].clone();
            assert_eq!(worn_items(&store.loadout), std::slice::from_ref(&robe), "{name}");
            let garments = store.loadout.inventory().stacks().iter().filter(|s| GARMENTS.contains(&s.item.as_str()));
            assert_eq!(garments.map(|s| &s.item).collect::<Vec<_>>(), [&robe], "{name}");
            assert_eq!((store.loadout.count(&id("stick")), store.loadout.count(&id("mace"))), (1, 0), "{name}: the club at their side");
            let offers = offered(&rpg, session);
            assert!(matches!(&offers[..], [one] if ["gem", "globe", "goblet"].contains(&one.as_str())), "{name}: {offers:?}");
            let db = rpg.content.records.clone();
            assert_eq!(*body_store(&mut rpg.state, &db, SHOP, NPC_KIND, &id(name)), store, "{name}: a search finds the stock");
            worn_robes.insert(robe);
        }
    }
    assert!(worn_robes.len() > 1, "the looks differ: {worn_robes:?}");
}

/// Of several restocking robes one is worn, the others stay endless; an ordinary one is worn before them.
#[test]
fn wearing_leaves_the_restocking_stack_for_sale() {
    let robes = |items: &[(i32, &str)]| {
        let store = seed_store(&shop(items), &id("peddler"), SHOP, LEVEL).loadout;
        let sold: Vec<ItemStack> = store.inventory().stacks().iter().filter(|s| !store.is_equipped(s.id)).cloned().collect();
        sold.iter().map(|s| (s.count, is_restocking(&s.attrs))).collect::<Vec<_>>()
    };
    assert_eq!(robes(&[(-3, "blue_robe")]), [(2, true)]);
    assert_eq!(robes(&[(-3, "blue_robe"), (1, "blue_robe")]), [(3, true)]);
}

/// The store only: no creature can be talked to yet ([`Rpg::add_actor`] takes NPCs).
#[test]
fn a_creature_merchant_has_stock() {
    let creature = |db: &mut RecordDb, src| {
        let mut imp = Creature { id: "imp".into(), name: "Imp".into(), inventory: inventory(&[(2, "bowl"), (-1, "any_trinket"), (1, "any_club")]), ..Default::default() };
        imp.creature_flags = CreatureFlags::WEAPON_AND_SHIELD;
        imp.data.combat = 40;
        db.define(src, id("imp"), imp).unwrap();
    };
    let store = seed_store(&db(creature), &id("imp"), SHOP, LEVEL);
    let marks: Vec<bool> = store.loadout.inventory().stacks().iter().map(|s| is_restocking(&s.attrs)).collect();
    let [("bowl", 2), (pick, 1), ("stick", 1)] = stacks(&store)[..] else { panic!("{:?}", stacks(&store)) };
    assert!(["gem", "globe", "goblet"].contains(&pick), "{pick}");
    assert_eq!(marks, [false, true, false]);
    assert!(store.loadout.is_equipped(store.loadout.inventory().stacks()[2].id), "the club in its hand");
}

/// No migration: a store a save brought back, filled before lists were rolled, is the merchant's store.
#[test]
fn a_store_that_exists_is_left_as_it_is() {
    let mut rpg = host(shop(&[(1, "bowl"), (3, "any_trinket"), (1, "any_robe")]), "peddler");
    let mut saved = CharacterRpg::default();
    saved.loadout.add(id("bowl"), 1, Attrs::new()).unwrap();
    rpg.state.inventories.insert(SHOP, saved.clone());
    trade(&mut rpg, &levelled());
    assert_eq!(rpg.state.inventories[&SHOP], saved);
}

/// A script's `AddItem` on somebody nobody dealt with yet fills the store first, lists too.
#[test]
fn a_scripts_added_item_joins_what_the_lists_gave() {
    let mut rpg = host(shop(&[(3, "any_trinket"), (1, "any_robe")]), "peddler");
    let sheets = levelled();
    rpg.run_console("AddItem \"bowl\" 2", Some(SHOP), &sheets).unwrap();
    let mut expected = seed_store(&rpg.content.records, &id("peddler"), SHOP, LEVEL);
    expected.loadout.add(id("bowl"), 2, Attrs::new()).unwrap();
    assert_eq!(rpg.state.inventories[&SHOP], expected);
}

/// What the player takes off a dead merchant is ordinary: sold elsewhere it would be endless there.
#[test]
fn a_restock_mark_does_not_leave_the_shop() {
    let mut rpg = host(shop(&[(-5, "bowl")]), "peddler");
    trade(&mut rpg, &NoSheets);
    let stack = rpg.state.inventories[&SHOP].loadout.inventory().stacks()[0].id;
    move_stack(&mut rpg.state, Holder::Actor(SHOP), Holder::Player(PlayerId::HOST), stack, 2).unwrap();
    let taken = rpg.state.pc.loadout.inventory().stacks();
    assert_eq!((taken.len(), taken[0].count, is_restocking(&taken[0].attrs)), (1, 2, false));
    assert!(is_restocking(&rpg.state.inventories[&SHOP].loadout.inventory().stacks()[0].attrs));
}
