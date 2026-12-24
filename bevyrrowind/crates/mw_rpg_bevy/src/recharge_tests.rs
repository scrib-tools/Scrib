//! Recharging with a soul gem over the real screens, the shipped words and rows, and made-up gems, souls and rings.

use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy_app::{App, Last};
use bevy_ecs::prelude::*;
use bevy_time::{Time, Virtual};
use mw_game_core::player::HOST_KEY;
use mw_rpg::{ATTR_CHARGE, ATTR_SOUL, SoulGems, soul_of};
use mw_walkers_bevy::physics::Dead;
use sf_ai::{HostileReason, PerceptTarget};
use sf_ai_bevy::{AiActor, AiHostilities};
use sf_audio_bevy::PlaySound;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, AttrValue, Attrs, PlayerId, StackId};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTableRes};
use sf_tunables_bevy::Tunables;
use sf_ui_bevy::{ScreenStackRes, Toasts};
use sf_ui_screens::{InventoryScreen, ListRowChosen, ListScreen, ListScreenModel};
use tes3::esp::{Creature, MiscItem, MiscItemData};

use crate::breakable::charge_left;
use crate::cast::items_tests::{MAX, RING, SCROLL};
use crate::dialogue::Rpg;
use crate::inventory_ui::SCREEN as BAG;
use crate::inventory_ui::item_magic_tests::{now, open_bag, playing_with};
use crate::item_use::UseItemRequest;
use crate::recharge::{RECHARGE, Recharged};

/// Used up with its soul, and one that comes back empty.
const GEM: &str = "test_gem";
const LASTING: &str = "test_gem_lasting";
/// A creature with a soul of 20.
const SPIRIT: &str = "test_spirit";

fn define(d: &mut RecordDb) {
    crate::inventory_ui::tests::shipped_rows(d);
    mw_rpg::register_soul_kinds(d).unwrap();
    let src = d.add_source("gems", &[]);
    let id = RecordId::new;
    let gems = SoulGems { prefix: GEM.into(), keeps: vec![id(LASTING)], restored: Some(id("test_won")), failed: Some(id("test_lost")) };
    d.define(src, id("test"), gems).unwrap();
    let mut spirit = Creature { id: SPIRIT.into(), name: "Pale Spirit".into(), ..Creature::default() };
    spirit.data.soul = 20;
    d.define(src, id(SPIRIT), spirit).unwrap();
    for (gem, name) in [(GEM, "Clear Gem"), (LASTING, "Lasting Gem")] {
        let data = MiscItemData { value: 10, ..MiscItemData::default() };
        d.define(src, id(gem), MiscItem { id: gem.into(), name: name.into(), data, ..MiscItem::default() }).unwrap();
    }
}

/// What went out since the start.
#[derive(Resource, Default)]
struct Told {
    done: Vec<Recharged>,
    sounds: Vec<String>,
    trained: Vec<StatOp>,
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn listen(mut told: ResMut<Told>, mut done: MessageReader<Recharged>, mut sounds: MessageReader<PlaySound>, mut ops: MessageReader<StatCommand>) {
    told.done.extend(done.read().cloned());
    told.sounds.extend(sounds.read().map(|s| s.cue.to_string()));
    told.trained.extend(ops.read().flat_map(|c| c.ops.clone()).filter(|op| matches!(op, StatOp::UseSkill { .. })));
}

/// The game's own systems with the switch on, a player who always succeeds, and a gamepad.
fn playing() -> App {
    // The shipped rows name pictures.
    bevy::tasks::IoTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let mut app = playing_with(define);
    crate::recharge::add(&mut app);
    app.init_resource::<Told>().init_resource::<AiHostilities>().add_systems(Last, listen);
    app.world_mut().spawn(Gamepad::default());
    switch(&mut app, true);
    set(&mut app, "enchant", 200.0);
    app
}

fn frames(app: &mut App) {
    (0..3).for_each(|_| app.update());
}

fn switch(app: &mut App, on: bool) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.id("magic.souls.enabled").expect("registered");
    t.set_text(id, if on { "true" } else { "false" }).expect("a switch value");
    frames(app);
}

fn set(app: &mut App, stat: &str, value: f32) {
    let stat = app.world().resource::<StatTableRes>().0.find(stat).expect(stat);
    app.world_mut().write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rules, vec![StatOp::SetBase { stat, value }]));
    frames(app);
}

fn give(app: &mut App, item: &str, count: u32, attr: Option<(&str, AttrValue)>) -> StackId {
    let mut attrs = Attrs::new();
    if let Some((key, value)) = attr {
        attrs.set(RecordId::new(key), value);
    }
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new(item), count, attrs).unwrap()
}

fn give_filled(app: &mut App, gem: &str, count: u32) -> StackId {
    give(app, gem, count, Some((ATTR_SOUL, AttrValue::Id(RecordId::new(SPIRIT)))))
}

fn give_ring(app: &mut App, count: u32, charge: f32) -> StackId {
    give(app, RING, count, Some((ATTR_CHARGE, AttrValue::Float(charge))))
}

/// `(count, has a soul)` of every stack of `gem`.
fn gems(app: &App, gem: &str) -> Vec<(u32, bool)> {
    let stacks = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks();
    stacks.iter().filter(|s| s.item.as_str() == gem).map(|s| (s.count, soul_of(&s.attrs).is_some())).collect()
}

/// `(count, charge)` of every stack of rings.
fn rings(app: &App) -> Vec<(u32, f32)> {
    let stacks = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks();
    stacks.iter().filter(|s| s.item.as_str() == RING).map(|s| (s.count, charge_left(&s.attrs).unwrap_or(MAX))).collect()
}

/// Use in the bag. The world waits while the list is open, as `pause_menu` has it in the whole game.
fn use_gem(app: &mut App, stack: StackId) {
    app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
    frames(app);
    if is_open(app) {
        assert!(app.world().resource::<ScreenStackRes>().0.pauses_game());
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
    }
}

fn choose(app: &mut App, item: StackId) {
    app.world_mut().write_message(ListRowChosen { screen: RECHARGE.into(), key: item.0.to_string() });
    frames(app);
}

fn is_open(app: &App) -> bool {
    app.world().resource::<ScreenStackRes>().0.is_open(RECHARGE)
}

fn bare(s: &str) -> String {
    s.replace(['\u{2068}', '\u{2069}'], "")
}

fn model(app: &mut App) -> ListScreenModel {
    app.world_mut().query::<&ListScreen>().single(app.world()).expect("the list").model.clone()
}

/// `(key, value)` of every row.
fn rows(app: &mut App) -> Vec<(String, String)> {
    model(app).rows().map(|r| (r.key.clone(), bare(&r.value))).collect()
}

fn toasts(app: &App) -> Vec<String> {
    app.world().resource::<Toasts>().queue().visible().iter().map(|t| bare(&t.text)).collect()
}

fn told(app: &App) -> &Told {
    app.world().resource::<Told>()
}

/// Two gems, one ring short of charge among what is not: each use spends one gem, gives a share of the soul by a draw of its
/// own, and trains; with the last gem the window closes.
#[test]
fn a_gem_recharges_the_chosen_item_and_the_last_one_closes_the_list() {
    let mut app = playing();
    let short = give_ring(&mut app, 1, 4.0);
    give(&mut app, RING, 1, None);
    give(&mut app, SCROLL, 1, None);
    let gem = give_filled(&mut app, GEM, 2);
    use_gem(&mut app, gem);
    assert_eq!(rows(&mut app), [(short.0.to_string(), "4 / 50".to_owned())], "neither the full ring nor the scroll");
    let shown = model(&mut app);
    assert_eq!((shown.title.as_str(), shown.groups[0].title.as_str()), ("Recharge an item", "Items short of charge"));
    let detail = &shown.groups[0].rows[0].detail;
    let [charge, spent, effects] = detail.blocks.as_slice() else { panic!("{detail:?}") };
    assert_eq!((charge.lines[0].name.as_str(), charge.lines[0].fraction), ("Charge", Some(4.0 / MAX)));
    let spent = &spent.lines[0];
    assert_eq!([&spent.name, &spent.about, &spent.value].map(|t| bare(t)), ["Clear Gem", "Soul of Pale Spirit, size 20", "2 left"]);
    assert_eq!(effects.title, "Cast when used");
    assert!(!effects.lines.is_empty(), "what its magic does");

    choose(&mut app, short);
    let first = told(&app).done[0].gained.expect("enough skill");
    assert!(first > 0.0 && first < 20.0, "a share of the soul: {first}");
    assert_eq!((rings(&app), gems(&app, GEM)), (vec![(1, 4.0 + first), (1, MAX)], vec![(1, true)]));
    assert_eq!((is_open(&app), rows(&mut app)[0].1.clone()), (true, format!("{} / 50", (4.0 + first).floor())), "the list goes on");
    assert!(toasts(&app)[0].starts_with(&format!("{RING} got ")), "{:?}", toasts(&app));

    choose(&mut app, short);
    let second = told(&app).done[1].gained.expect("enough skill");
    assert!((first - second).abs() > 1e-3, "the world waits, the draw does not repeat: {first}");
    assert_eq!((gems(&app, GEM), is_open(&app)), (vec![], false));
    assert!(toasts(&app).contains(&"That was your last Clear Gem with this soul.".to_owned()), "{:?}", toasts(&app));
    assert_eq!(told(&app).sounds, ["test_won", "test_won"]);

    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    frames(&mut app);
    let skill = app.world().resource::<StatTableRes>().0.find("enchant").unwrap();
    assert_eq!(told(&app).trained, vec![StatOp::UseSkill { skill, use_kind: 0, scale: 1.0 }; 2]);
}

/// Without skill, wits and luck the soul is lost, and something is learned all the same.
#[test]
fn a_failed_try_spends_the_gem_and_trains_too() {
    let mut app = playing();
    for stat in ["enchant", "intelligence", "luck"] {
        set(&mut app, stat, 0.0);
    }
    let ring = give_ring(&mut app, 1, 4.0);
    let gem = give_filled(&mut app, GEM, 2);
    use_gem(&mut app, gem);
    choose(&mut app, ring);
    assert_eq!(told(&app).done.iter().map(|d| (d.gained, d.last)).collect::<Vec<_>>(), [(None, false)]);
    assert_eq!((rings(&app), gems(&app, GEM), is_open(&app)), (vec![(1, 4.0)], vec![(1, true)], true));
    assert_eq!((told(&app).trained.len(), told(&app).sounds.clone()), (1, vec!["test_lost".to_owned()]));
    assert_eq!(toasts(&app), [format!("That did not work. {RING} got no charge, and the soul is gone.")]);
}

/// Full is full, however much soul is left; a gem that lasts comes back empty; and with nothing short the list says so.
#[test]
fn a_lasting_gem_comes_back_empty_and_no_item_gets_more_than_it_holds() {
    let mut app = playing();
    let ring = give_ring(&mut app, 1, MAX - 0.01);
    let gem = give_filled(&mut app, LASTING, 2);
    use_gem(&mut app, gem);
    choose(&mut app, ring);
    assert_eq!((rings(&app), gems(&app, LASTING)), (vec![(1, MAX)], vec![(1, false), (1, true)]));
    let shown = model(&mut app);
    assert!(is_open(&app) && shown.rows().next().is_none() && shown.empty == "None of your items is short of charge." && !shown.rest.blocks.is_empty(), "{shown:?}");
    // The bag changes underneath: the open list has it at once.
    let ring = give_ring(&mut app, 1, 0.0);
    frames(&mut app);
    choose(&mut app, ring);
    assert_eq!((gems(&app, LASTING), is_open(&app)), (vec![(2, false)], false), "both empty, together again");
}

/// Of two equal rings one gets the charge.
#[test]
fn one_piece_of_a_stack_is_recharged() {
    let mut app = playing();
    let two = give_ring(&mut app, 2, 4.0);
    let gem = give_filled(&mut app, GEM, 1);
    use_gem(&mut app, gem);
    choose(&mut app, two);
    let gained = told(&app).done[0].gained.unwrap();
    let mut now = rings(&app);
    now.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert_eq!(now, [(1, 4.0), (1, 4.0 + gained)]);
}

/// Whether Use on `gem` opens the list, and what the bag says under its name.
fn tried(app: &mut App, bag: Entity, gem: StackId) -> (bool, String) {
    app.world_mut().get_mut::<InventoryScreen>(bag).unwrap().view.set_focus(Some(gem));
    use_gem(app, gem);
    let opened = is_open(app);
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(RECHARGE);
    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    frames(app);
    (opened, now(app))
}

#[test]
fn an_empty_gem_a_fight_and_the_switch_refuse() {
    let mut app = playing();
    give_ring(&mut app, 1, 4.0);
    let empty = give(&mut app, GEM, 1, None);
    let filled = give_filled(&mut app, GEM, 1);
    let bag = open_bag(&mut app);
    let opens = (true, String::new());
    assert_eq!(tried(&mut app, bag, filled), opens);
    assert_eq!(tried(&mut app, bag, empty), (false, "This gem holds no soul.".to_owned()));

    let cfg = sf_ai_bevy::AiCombatConfig::default().0;
    let clock = sf_ai::PerceptClock { tick: 0, tick_s: 1.0 / 60.0 };
    let foe = ActorKey(7);
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(foe).add(PerceptTarget::Player(HOST_KEY), HostileReason::Script, clock, &cfg);
    let body = app.world_mut().spawn(AiActor(foe)).id();
    assert_eq!(tried(&mut app, bag, filled), (false, "You cannot do that while someone is fighting you.".to_owned()));
    app.world_mut().entity_mut(body).insert(Dead);
    assert_eq!(tried(&mut app, bag, filled), opens, "the fight is over");

    switch(&mut app, false);
    assert_eq!(tried(&mut app, bag, filled), (false, "You can't use this".to_owned()), "as any miscellaneous item");
    switch(&mut app, true);
    assert_eq!(tried(&mut app, bag, filled), opens);
}

fn press(app: &mut App, button: GamepadButton, down: bool) {
    let mut pad = app.world_mut().query::<&mut Gamepad>().single_mut(app.world_mut()).unwrap();
    if down {
        pad.digital_mut().press(button);
    } else {
        pad.digital_mut().release(button);
    }
    pad.analog_mut().set(button, if down { 1.0 } else { 0.0 });
}

fn tap(app: &mut App, button: GamepadButton) {
    for down in [true, false] {
        press(app, button, down);
        frames(app);
    }
}

/// The bag's cells are laid out for a picture of this size.
fn look(app: &mut App) {
    use bevy::camera::{Camera, Camera2d, ComputedCameraValues, RenderTargetInfo, Viewport};
    let size = bevy::math::UVec2::new(1280, 720);
    let computed = ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: size, scale_factor: 1.0 }), ..ComputedCameraValues::default() };
    app.world_mut().spawn((Camera2d, Camera { computed, viewport: Some(Viewport { physical_size: size, ..Viewport::default() }), ..Camera::default() }));
}

/// With the pad alone: the gem's own verb in the bag opens the list over it, Confirm is the list's while it is there (a held
/// one too), and Back is the bag again.
#[test]
fn the_list_opens_over_the_bag_and_takes_the_pad() {
    let mut app = playing();
    look(&mut app);
    give_ring(&mut app, 1, 4.0);
    let gem = give_filled(&mut app, GEM, 3);
    let bag = open_bag(&mut app);
    app.world_mut().get_mut::<InventoryScreen>(bag).unwrap().view.set_focus(Some(gem));
    frames(&mut app);
    press(&mut app, GamepadButton::South, true);
    (0..90).for_each(|_| app.update());
    assert!(is_open(&app));
    assert_eq!((told(&app).done.len(), gems(&app, GEM)), (0, vec![(3, true)]), "still held: nothing is chosen");
    press(&mut app, GamepadButton::South, false);
    frames(&mut app);

    tap(&mut app, GamepadButton::South);
    assert_eq!((told(&app).done.len(), gems(&app, GEM)), (1, vec![(2, true)]), "one press, one gem");
    let lists = app.world_mut().query::<&ListScreen>().iter(app.world()).count();
    assert_eq!(lists, 1, "the bag underneath did not open another");

    tap(&mut app, GamepadButton::East);
    let stack = &app.world().resource::<ScreenStackRes>().0;
    assert!(!is_open(&app) && stack.is_open(BAG), "back in the bag");
    assert_eq!(app.world().get::<InventoryScreen>(bag).unwrap().view.focus(), Some(gem));
    tap(&mut app, GamepadButton::South);
    assert!(is_open(&app), "and again");
}

/// The bag offers it only while the switch is on.
#[test]
fn the_bag_offers_it_only_while_it_is_switched_on() {
    for on in [true, false] {
        let mut app = playing();
        switch(&mut app, on);
        let gem = give_filled(&mut app, GEM, 1);
        let bag = open_bag(&mut app);
        let screen = app.world().get::<InventoryScreen>(bag).unwrap();
        let row = screen.view.row(gem).unwrap();
        assert_eq!(row.info.category.as_str(), "soul_gem");
        let kind = screen.data.category(&row.info.category).unwrap();
        assert_eq!(kind.verbs.iter().map(|v| v.label.as_str()).collect::<Vec<_>>(), if on { vec!["inventory-verb-recharge"] } else { vec![] });
        assert_eq!(kind.more.len(), 1, "dropped as ever");
    }
}
