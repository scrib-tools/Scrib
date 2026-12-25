//! What an item says of its magic, through the real screens and the shipped words.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::RunSystemOnce;
use bevy_ui::prelude::*;
use mw_rpg::ATTR_CHARGE;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, AttrValue, Attrs, CharacterRpg, PlayerId, StackId};
use sf_ui_bevy::{ScreenStackRes, UiPart, UiRegistryRes};
use sf_ui_screens::{ContainerParts, ContainerScreen, ContainerSide, InventoryScreen};
use sf_world::PlacementId;
use tes3::esp::{
    Armor, AttributeId2, Book, Clothing, ClothingData, ClothingType, Effect, EffectId2, EffectRange, EnchantType, Enchanting, EnchantingData, SkillId2,
    Weapon,
};

use super::{CarryMemory, CarryRecords, PcSlots, carry_screen, compare_focus, compare_loot, open, open_containers, remember, sync_open};
use crate::cast::bolts::BoltSettings;
use crate::cast::items::ItemSettings;
use crate::cast::items_tests::{RING, SCROLL};
use crate::cast::strikes::StrikeSettings;
use crate::created::get_or_create;
use crate::dialogue::Rpg;
use crate::inventory::ContainerOpened;
use crate::item_magic::ItemMagic;
use crate::magic_window::tests::with_a_bag_of;
use crate::worn::WornSettings;

const SWORD: &str = "made_up_sword";
const HELM: &str = "made_up_helm";
const CLUB: &str = "made_up_club";
const CHEST: ActorKey = ActorKey(9);

fn effect(magic_effect: EffectId2, range: EffectRange, (min_magnitude, max_magnitude): (u32, u32), duration: u32) -> Effect {
    Effect { magic_effect, skill: SkillId2::None, attribute: AttributeId2::Strength, range, area: 0, duration, min_magnitude, max_magnitude }
}

fn enchanting(id: &str, enchant_type: EnchantType, effect: Effect) -> Enchanting {
    let data = EnchantingData { enchant_type, cost: 5, max_charge: 80, ..EnchantingData::default() };
    Enchanting { id: id.into(), effects: vec![effect], data, ..Enchanting::default() }
}

fn strike(id: &str) -> Enchanting {
    enchanting(id, EnchantType::CastOnStrike, effect(EffectId2::DrainAttribute, EffectRange::OnTouch, (2, 6), 30))
}

/// Its record has a time and a range, as the game's own have.
fn constant(id: &str) -> Enchanting {
    enchanting(id, EnchantType::ConstantEffect, effect(EffectId2::FortifyAttribute, EffectRange::OnSelf, (4, 4), 3))
}

fn sword(id: &str, enchanting: &str) -> Weapon {
    Weapon { id: id.into(), name: format!("The {id}"), enchanting: enchanting.into(), ..Weapon::default() }
}

fn define(d: &mut RecordDb) {
    let src = d.add_source("described", &[]);
    d.define(src, RecordId::new("strike_e"), strike("strike_e")).unwrap();
    d.define(src, RecordId::new("constant_e"), constant("constant_e")).unwrap();
    d.define(src, RecordId::new(SWORD), sword(SWORD, "strike_e")).unwrap();
    d.define(src, RecordId::new(CLUB), sword(CLUB, "")).unwrap();
    d.define(src, RecordId::new(HELM), Armor { id: HELM.into(), enchanting: "constant_e".into(), ..Armor::default() }).unwrap();
}

/// The game's own systems of the screens, over a bag; none of the made-up items in it yet.
fn playing() -> App {
    playing_with(define)
}

/// As [`playing`], over the records of `define`.
pub(crate) fn playing_with(define: impl FnOnce(&mut RecordDb)) -> App {
    let (mut app, _) = with_a_bag_of(define);
    app.world_mut().resource_mut::<UiRegistryRes>().0.extend_screens(&mw_boot_bevy::ui_screens::screens());
    app.add_message::<ContainerOpened>().init_resource::<PcSlots>().init_resource::<CarryMemory>().add_systems(
        bevy_app::Update,
        (open_containers.before(sf_ui_screens::ScreenSystems::Spawn), (sync_open, compare_focus, compare_loot, remember).chain().before(sf_ui_screens::ScreenSystems::Sync)),
    );
    switch(&mut app, [true; 3]);
    app
}

/// `magic.items.enabled`, `magic.strikes.enabled`, `magic.worn.enabled`.
fn switch(app: &mut App, [items, strikes, worn]: [bool; 3]) {
    let world = app.world_mut();
    world.get_resource_or_insert_with(ItemSettings::default).enabled = items;
    world.get_resource_or_insert_with(StrikeSettings::default).enabled = strikes;
    world.get_resource_or_insert_with(WornSettings::default).enabled = worn;
}

fn frames(app: &mut App) {
    (0..3).for_each(|_| app.update());
}

fn give(app: &mut App, item: &RecordId, charge: Option<f32>) -> StackId {
    let mut attrs = Attrs::new();
    if let Some(charge) = charge {
        attrs.set(RecordId::new(ATTR_CHARGE), AttrValue::Float(charge));
    }
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(item.clone(), 1, attrs).unwrap()
}

/// As the inventory action opens it.
pub(crate) fn open_bag(app: &mut App) -> Entity {
    app.world_mut()
        .run_system_once(
            |mut commands: Commands, mut stack: ResMut<ScreenStackRes>, registry: Res<UiRegistryRes>, records: CarryRecords, slots: Res<PcSlots>, rpg: Res<Rpg>, memory: Res<CarryMemory>, magic: ItemMagic| {
                open(&mut commands, &mut stack, &registry, records.offered(carry_screen(records.db(), &slots.0, &rpg.state.pc, &memory, records.equip(), &magic)));
            },
        )
        .unwrap();
    frames(app);
    app.world_mut().query_filtered::<Entity, With<InventoryScreen>>().single(app.world()).unwrap()
}

/// All text under `e`, without the marks Fluent puts around values.
fn shown(app: &App, e: Entity) -> String {
    let own = app.world().get::<Text>(e).map(|t| t.0.clone()).or_else(|| app.world().get::<bevy::text::TextSpan>(e).map(|t| t.0.clone()));
    let below = app.world().get::<Children>(e).into_iter().flatten().map(|c| shown(app, *c));
    own.into_iter().chain(below).collect::<String>().replace(['\u{2068}', '\u{2069}'], "")
}

/// The text under the focused item's name, once the player is on `stack`.
fn read(app: &mut App, screen: Entity, stack: StackId) -> String {
    app.world_mut().get_mut::<InventoryScreen>(screen).unwrap().view.set_focus(Some(stack));
    frames(app);
    now(app)
}

/// What stands under the focused item's name.
pub(crate) fn now(app: &mut App) -> String {
    let line = app.world_mut().query::<(Entity, &UiPart)>().iter(app.world()).find(|(_, p)| p.0 == "sf-carry-line").expect("the Carry view").0;
    shown(app, line)
}

const STRIKES: &str = "drainattribute: strength, 2 to 6 points, for 30 s, on touch";
const WORN: &str = "Works while worn\nfortifyattribute: strength, 4 points";

#[test]
fn every_kind_of_magic_item_says_how_it_is_cast_and_what_it_does() {
    let mut app = playing();
    let [ring, scroll, blade, helm, club] = [RING, SCROLL, SWORD, HELM, CLUB].map(|i| give(&mut app, &RecordId::new(i), None));
    let bag = open_bag(&mut app);
    let is = |text: String, kind: &str, magic: &str| {
        let whole = if kind.is_empty() { magic.to_owned() } else { format!("{kind}\n{magic}") };
        assert_eq!(text.to_lowercase(), whole.to_lowercase());
    };
    is(read(&mut app, bag, ring), "", "Cast when used, charge 50 / 50\nfortifyattribute: strength, 7 points, for 600 s, on yourself");
    is(read(&mut app, bag, scroll), "", "Cast once, then used up\nfortifyattribute: strength, 9 points, for 600 s, on yourself");
    let plain = read(&mut app, bag, club);
    assert!(!plain.is_empty() && !plain.contains('\n'), "no magic, as before: {plain}");
    is(read(&mut app, bag, blade), &plain, &format!("Cast when it strikes, charge 80 / 80\n{STRIKES}"));
    is(read(&mut app, bag, helm), "Light", WORN);
}

/// Each kind has its own switch, and the open screen follows it, the player on the item.
#[test]
fn magic_that_is_switched_off_says_first_that_it_does_nothing_yet() {
    let mut app = playing();
    let [ring, scroll, blade, helm, club] = [RING, SCROLL, SWORD, HELM, CLUB].map(|i| give(&mut app, &RecordId::new(i), None));
    let bag = open_bag(&mut app);
    let idle = "This does nothing yet.\n";
    for (stack, how, kind) in [(ring, "Cast when used", 0), (scroll, "Cast once", 0), (blade, "Cast when it strikes", 1), (helm, "Works while worn", 2)] {
        switch(&mut app, [true; 3]);
        let on = read(&mut app, bag, stack);
        assert!(on.contains(how) && !on.contains("nothing yet"), "{on}");
        let mut only_it_off = [true; 3];
        only_it_off[kind] = false;
        switch(&mut app, only_it_off);
        frames(&mut app);
        assert_eq!(now(&mut app), on.replace(how, &format!("{idle}{how}")));
        let mut only_it_on = [false; 3];
        only_it_on[kind] = true;
        switch(&mut app, only_it_on);
        frames(&mut app);
        assert_eq!(now(&mut app), on);
    }
    switch(&mut app, [false; 3]);
    let plain = read(&mut app, bag, club);
    assert!(!plain.contains("nothing yet"), "no magic to speak of: {plain}");
}

/// What only flies at a target does nothing while no bolts fly, cast by hand; a blade's lands on whom it strikes all the same.
/// An enchanted arrow does nothing: no shot casts what it carries. The open screen follows the switch.
#[test]
fn magic_that_nothing_carries_to_its_target_says_that_it_does_nothing_yet() {
    let mut app = playing();
    let world = app.world_mut();
    let flies = |kind| enchanting("", kind, effect(EffectId2::DrainAttribute, EffectRange::OnTarget, (2, 6), 30));
    let [used, struck] = [EnchantType::CastWhenUsed, EnchantType::CastOnStrike].map(|k| get_or_create(world, "ENCH", "enchantment", &flies(k)).unwrap());
    let mut arrow = sword("", "strike_e");
    arrow.data.weapon_type = tes3::esp::WeaponType::Arrow;
    let ring = ClothingData { clothing_type: ClothingType::Ring, ..ClothingData::default() };
    let ring = get_or_create(world, "CLOT", "ring", &Clothing { enchanting: used.to_string(), data: ring, ..Clothing::default() }).unwrap();
    let blade = get_or_create(world, "WEAP", "sword", &sword("", struck.as_str())).unwrap();
    let arrow = get_or_create(world, "WEAP", "arrow", &arrow).unwrap();
    let [ring, blade, arrow] = [ring, blade, arrow].map(|i| give(&mut app, &i, None));
    let bag = open_bag(&mut app);
    for bolts in [false, true, false] {
        app.world_mut().get_resource_or_insert_with(BoltSettings::default).enabled = bolts;
        for (stack, how, idle) in [(ring, "Cast when used", !bolts), (blade, "Cast when it strikes", false), (arrow, "Cast when it strikes", true)] {
            let text = read(&mut app, bag, stack);
            assert_eq!((text.contains(how), text.contains("This does nothing yet.\nCast")), (true, idle), "bolts {bolts}: {text}");
        }
        read(&mut app, bag, ring);
        app.world_mut().resource_mut::<BoltSettings>().enabled = !bolts;
        frames(&mut app);
        assert_eq!(now(&mut app).contains("nothing yet"), bolts, "the open screen follows");
    }
}

/// Two pieces of one record are not alike, and the open screen follows what one gains and loses, the player on it.
#[test]
fn each_piece_shows_its_own_charge_and_the_open_screen_follows_it() {
    let mut app = playing();
    let item = RecordId::new(SWORD);
    let (used, full) = (give(&mut app, &item, Some(12.9)), give(&mut app, &item, None));
    let bag = open_bag(&mut app);
    assert!(read(&mut app, bag, full).contains("charge 80 / 80"));
    assert!(read(&mut app, bag, used).contains("charge 12 / 80"), "{}", now(&mut app));

    let refilled = AttrValue::Float(30.0);
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.set_attr(used, RecordId::new(ATTR_CHARGE), Some(refilled)).unwrap();
    frames(&mut app);
    assert!(now(&mut app).contains("charge 30 / 80"), "{}", now(&mut app));
    assert_eq!(app.world().get::<InventoryScreen>(bag).unwrap().focused(), Some(used), "still on it");
}

#[test]
fn items_made_in_play_say_it_too() {
    let mut app = playing();
    let world = app.world_mut();
    let strikes = get_or_create(world, "ENCH", "enchantment", &strike("")).unwrap();
    let works = get_or_create(world, "ENCH", "enchantment", &constant("")).unwrap();
    let ring = ClothingData { clothing_type: ClothingType::Ring, ..ClothingData::default() };
    let made = [
        get_or_create(world, "WEAP", "sword", &sword("", strikes.as_str())).unwrap(),
        get_or_create(world, "ARMO", "helm", &Armor { enchanting: works.to_string(), ..Armor::default() }).unwrap(),
        get_or_create(world, "CLOT", "ring", &Clothing { enchanting: works.to_string(), data: ring, ..Clothing::default() }).unwrap(),
        get_or_create(world, "BOOK", "scroll", &Book { enchanting: format!("{SCROLL}_e"), ..Book::default() }).unwrap(),
    ];
    let stacks = made.map(|item| give(&mut app, &item, None));
    let bag = open_bag(&mut app);
    for (stack, says) in stacks.into_iter().zip([STRIKES, WORN, WORN, "then used up"]) {
        let text = read(&mut app, bag, stack).to_lowercase();
        assert!(text.contains(&says.to_lowercase()), "{text}");
    }
}

/// A chest's ring, from the outside.
#[test]
fn a_container_says_what_its_ring_does() {
    let mut app = playing();
    let mut store = CharacterRpg::default();
    let ring = store.loadout.add(RecordId::new(RING), 1, Attrs::new()).unwrap();
    app.world_mut().resource_mut::<Rpg>().state.inventories.insert(CHEST, store);
    let opened = ContainerOpened { player: PlayerId::HOST, target: PlacementId(CHEST.0), record: RecordId::new("chest") };
    app.world_mut().write_message(opened);
    frames(&mut app);
    let screen = app.world_mut().query_filtered::<Entity, With<ContainerScreen>>().single(app.world()).unwrap();
    app.world_mut().get_mut::<ContainerScreen>(screen).unwrap().view_mut(ContainerSide::Container).set_focus(Some(ring));
    frames(&mut app);
    let tip = |app: &App| shown(app, app.world().get::<ContainerParts>(screen).unwrap().detail()[4]);
    let on = tip(&app);
    assert!(on.contains("Cast when used, charge 50 / 50\n") && on.contains("7 points") && !on.contains("nothing yet"), "{on}");
    switch(&mut app, [false, true, true]);
    frames(&mut app);
    assert!(tip(&app).contains("This does nothing yet.\nCast when used"), "{}", tip(&app));
}

/// A chest's weapon: its number in the panel, and the difference to the one the player holds, though both have one id.
#[test]
fn a_chests_weapon_is_compared_with_the_held_one() {
    let mut app = playing_with(|db| {
        super::tests::shipped_rows(db);
        let src = db.add_source("weapons", &[]);
        for (id, slash) in [("short", 5), ("long", 9)] {
            let mut w = sword(id, "");
            w.data.slash_max = slash;
            db.define(src, RecordId::new(id), w).unwrap();
        }
    });
    let held = give(&mut app, &RecordId::new("short"), None);
    let rules = mw_rpg::MwEquipRules::from_records(&app.world().resource::<crate::inventory::ItemRecords>().0);
    rules.equip(&mut app.world_mut().resource_mut::<Rpg>().state.pc.loadout, held).unwrap();
    app.insert_resource(crate::item_use::PcEquip(rules));
    let mut store = CharacterRpg::default();
    let long = store.loadout.add(RecordId::new("long"), 1, Attrs::new()).unwrap();
    assert_eq!(long, held, "the same id on both sides");
    app.world_mut().resource_mut::<Rpg>().state.inventories.insert(CHEST, store);
    app.world_mut().write_message(ContainerOpened { player: PlayerId::HOST, target: PlacementId(CHEST.0), record: RecordId::new("chest") });
    frames(&mut app);
    frames(&mut app);
    let screen = app.world_mut().query_filtered::<Entity, With<ContainerScreen>>().single(app.world()).unwrap();
    let panel = |app: &App| {
        let [_, name, number, delta, line] = app.world().get::<ContainerParts>(screen).unwrap().detail();
        assert!(!shown(app, line).is_empty(), "what kind of weapon it is");
        [name, number, delta].map(|e| shown(app, e))
    };
    assert_eq!(panel(&app), ["The long", "9", "+4"]);
    app.world_mut().get_mut::<ContainerScreen>(screen).unwrap().set_active(ContainerSide::Player);
    frames(&mut app);
    assert_eq!(panel(&app), ["The short", "5", ""], "the held one, against nothing");
}

/// A thing is drawn from the same side in a chest as in the bag: the picture rules see the same item.
#[test]
fn a_chest_and_the_bag_choose_the_same_picture() {
    use sf_rpg::ItemStack;
    use sf_ui_inventory::{ItemCatalog, PictureSubject};

    use super::{carry_info, inventory_data};
    let app = playing();
    let db = &app.world().resource::<crate::inventory::ItemRecords>().0;
    let data = inventory_data(db);
    for item in [HELM, SWORD, RING].map(RecordId::new) {
        let bag = carry_info(db, &data, &item);
        let chest = crate::inventory::ItemRecords(db.clone()).describe(&ItemStack { id: StackId(1), item: item.clone(), count: 1, attrs: Attrs::new() });
        assert_eq!(PictureSubject::of(&chest), PictureSubject::of(&bag));
        assert!(!chest.keywords.is_empty(), "{item:?} says what it is");
        assert!(chest.stats.is_empty(), "no numbers without a word for them");
    }
}
