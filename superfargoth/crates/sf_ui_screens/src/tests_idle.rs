//! What the screens cost while nothing happens, counted in systems that start, never in time.

use bevy::ecs::schedule::{InternedSystemSet, SystemSet};
use sf_ui_bevy::{UiAction, UiActionEvent};

use super::*;
use crate::demo::sizes::{self, SizeCase};
use crate::open::{Moved, Open, Told};

/// How many systems of `sets` started in one more frame.
fn started(ui: &mut Ui, sets: &[InternedSystemSet]) -> usize {
    let runs = |ui: &Ui| {
        let update = ui.world().resource::<Schedules>().get(Update).unwrap();
        let ours: Vec<_> = sets.iter().flat_map(|set| update.graph().systems_in_set(*set).unwrap()).copied().collect();
        update.systems().unwrap().filter(|(key, _)| ours.contains(key)).map(|(_, s)| s.get_last_run()).collect::<Vec<_>>()
    };
    let before = runs(ui);
    ui.frames(1);
    runs(ui).iter().zip(&before).filter(|(now, before)| now != before).count()
}

fn all() -> [InternedSystemSet; 3] {
    [ScreenSystems::Spawn.intern(), ScreenSystems::Input.intern(), ScreenSystems::Sync.intern()]
}

/// The HUD as in play: every part shown once, nothing changing.
fn playing() -> Ui {
    let mut ui = Ui::with(|app| {
        app.add_plugins(QuestLinePlugin)
            .insert_resource(demo::hud())
            .init_resource::<HudMarks>()
            .init_resource::<HudReticle>()
            .init_resource::<ReplyPanelView>();
    });
    ui.open("hud", HudScreen);
    ui.frames(10);
    ui
}

#[test]
fn with_every_screen_closed_no_screen_system_starts() {
    let mut ui = playing();
    let count: usize = (0..100).map(|_| started(&mut ui, &all())).sum();
    assert_eq!(count, 0);

    ui.world_mut().resource_mut::<HudView>().heading = Some(90.0);
    assert_eq!(started(&mut ui, &all()), 1, "only the part of the HUD that shows it");
    assert_eq!(started(&mut ui, &all()), 0);
}

#[test]
fn an_open_screen_starts_only_its_own_systems() {
    let mut ui = playing();
    open_inventory(&mut ui, 40);
    ui.frames(10);
    let others = [Open::Dialogue, Open::Journal, Open::Container, Open::Trade, Open::Map, Open::Options, Open::Loading].map(|set| set.intern());
    for _ in 0..20 {
        assert_eq!(started(&mut ui, &others), 0);
    }
    // Untouched it rests, too (`an_open_screen_nobody_touches_starts_no_system`).
    ui.world_mut().resource_mut::<ScreenColors>().set_changed();
    assert!(started(&mut ui, &[Open::Inventory.intern()]) > 0);
}

/// A press from before a screen was there is not for it.
#[test]
fn a_screen_does_not_answer_to_what_came_before_it_opened() {
    let mut ui = playing();
    // Written during a frame, as the router does: it can still be read in the next one.
    let press = |mut sent: Local<bool>, mut out: MessageWriter<UiActionEvent>| {
        if !std::mem::replace(&mut *sent, true) {
            out.write(UiActionEvent { action: UiAction::Back, screen: "inventory".into() });
        }
    };
    ui.app.add_systems(Update, press.in_set(UiSystems::Dispatch));
    ui.frames(1);
    let root = open_inventory(&mut ui, 40);
    assert!(ui.world().get_entity(root).is_ok() && ui.world().resource::<ScreenStackRes>().0.is_open("inventory"));
}

/// Closed and opened again, a screen is drawn and answers as the first time.
#[test]
fn a_screen_opened_again_works() {
    let mut ui = playing();
    for _ in 0..2 {
        let root = ui.open("pause", PauseMenuScreen::new(PauseMenuModel::default()));
        assert!(ui.world().get::<Children>(root).is_some_and(|c| !c.is_empty()));
        assert!(ui.focus().is_some());
        ui.world_mut().resource_mut::<ScreenStackRes>().0.close("pause");
        ui.frames(3);
        assert!(ui.world().get_entity(root).is_err());
        assert_eq!(started(&mut ui, &all()), 0);
    }
}

/// Every row of `screens!`: its case of `demo::sizes`, and the systems it owns.
const ROWS: &[(&str, Open, Told, Moved)] = &[
    ("dialogue", Open::Dialogue, Told::Dialogue, Moved::Dialogue),
    ("inventory", Open::Inventory, Told::Inventory, Moved::Inventory),
    ("inventory count", Open::Inventory, Told::Inventory, Moved::Inventory),
    ("carry", Open::Inventory, Told::Inventory, Moved::Inventory),
    ("wear", Open::Inventory, Told::Inventory, Moved::Inventory),
    ("container", Open::Container, Told::Container, Moved::Container),
    ("trade", Open::Trade, Told::Trade, Moved::Trade),
    ("service list", Open::ServiceList, Told::ServiceList, Moved::ServiceList),
    ("keybinds", Open::Keybinds, Told::Keybinds, Moved::Keybinds),
    ("save", Open::SaveLoad, Told::SaveLoad, Moved::SaveLoad),
    ("pause", Open::Pause, Told::Pause, Moved::Pause),
    ("death", Open::Death, Told::Death, Moved::Death),
    ("rest", Open::Rest, Told::Rest, Moved::Rest),
    ("level up", Open::LevelUp, Told::LevelUp, Moved::LevelUp),
    ("sheet", Open::Sheet, Told::Sheet, Moved::Sheet),
    ("list", Open::List, Told::List, Moved::List),
    ("list empty", Open::List, Told::List, Moved::List),
    ("map", Open::Map, Told::Map, Moved::Map),
    ("hud edit", Open::HudEdit, Told::HudEdit, Moved::HudEdit),
    ("creation text", Open::Chargen, Told::Chargen, Moved::Chargen),
    ("creation options", Open::Chargen, Told::Chargen, Moved::Chargen),
    ("creation window text", Open::ChargenWindows, Told::ChargenWindows, Moved::ChargenWindows),
    ("creation window lists", Open::ChargenWindows, Told::ChargenWindows, Moved::ChargenWindows),
    ("creation window review", Open::ChargenWindows, Told::ChargenWindows, Moved::ChargenWindows),
    ("creation shape", Open::Chargen, Told::Chargen, Moved::Chargen),
    ("craft", Open::Craft, Told::Craft, Moved::Craft),
    ("compose", Open::Compose, Told::Compose, Moved::Compose),
    ("compose question", Open::Compose, Told::Compose, Moved::Compose),
    ("sweet spot", Open::SweetSpot, Told::SweetSpot, Moved::SweetSpot),
    ("main menu classic", Open::MainMenu, Told::MainMenu, Moved::MainMenu),
    ("main menu modern", Open::MainMenu, Told::MainMenu, Moved::MainMenu),
    ("options", Open::Options, Told::Options, Moved::Options),
    ("loading", Open::Loading, Told::Loading, Moved::Loading),
    ("journal", Open::Journal, Told::Journal, Moved::Journal),
    ("setup folder", Open::Setup, Told::Setup, Moved::Setup),
    ("setup refused", Open::Setup, Told::Setup, Moved::Setup),
    ("setup ready", Open::Setup, Told::Setup, Moved::Setup),
    ("setup working", Open::Setup, Told::Setup, Moved::Setup),
    ("setup failed", Open::Setup, Told::Setup, Moved::Setup),
    ("start home", Open::Start, Told::Start, Moved::Start),
    ("start running", Open::Start, Told::Start, Moved::Start),
    ("start details", Open::Start, Told::Start, Moved::Start),
    ("start mods", Open::Start, Told::Start, Moved::Start),
];

/// `case` open over the HUD, standing still.
fn resting(case: &str) -> Ui {
    // Its case opens the HUD itself.
    let mut ui = if case == "hud edit" { Ui::with(|app| _ = app.add_plugins(QuestLinePlugin)) } else { playing() };
    ui.world_mut().insert_resource(UiRegistryRes(sizes::registry()));
    let table = [sizes::WINDOWS, sizes::VIEWS, sizes::MENUS, sizes::SMALL];
    let found: &SizeCase = table.into_iter().flatten().find(|c| c.name == case).unwrap_or_else(|| panic!("no case {case}"));
    found.show(&mut ui.app, false);
    // The HUD of `demo::sizes` has quick replies up, whose time runs.
    ui.world_mut().insert_resource(ReplyPanelView::default());
    if case == "loading" {
        // Without a known progress its bar sweeps: the one screen that never rests.
        let mut screens = ui.world_mut().query::<&mut LoadingScreen>();
        screens.iter_mut(ui.app.world_mut()).for_each(|mut s| s.model.progress = Some(0.25));
    }
    ui.frames(60);
    ui
}

/// The three sets, and what a screen has outside of them.
fn everything() -> Vec<InternedSystemSet> {
    let mut sets = all().to_vec();
    sets.push(Open::Inventory.intern()); // `slide::advance_leaving`
    sets
}

#[test]
fn an_open_screen_nobody_touches_starts_no_system() {
    let mut awake = Vec::new();
    for (case, open, ..) in ROWS {
        let mut ui = resting(case);
        let count: usize = (0..20).map(|_| started(&mut ui, &everything())).sum();
        let own = ui.world().resource::<Schedules>().get(Update).unwrap().graph().systems_in_set(open.intern()).unwrap().len();
        println!("{case}: {own} systems of its own, {count} starts in 20 frames");
        if count > 0 {
            awake.push((*case, count));
        }
    }
    assert!(awake.is_empty(), "{awake:?}");
}

/// What every screen shows, changed after a long rest, reaches it in the same frame, and it rests again.
#[test]
fn a_resting_screen_hears_every_cause() {
    type Cause = (&'static str, fn(&mut World));
    let causes: [Cause; 6] = [
        ("words", |w| w.resource_mut::<ScreenLabels>().set_changed()),
        ("colours", |w| w.resource_mut::<ScreenColors>().set_changed()),
        ("keys", |w| w.resource_mut::<UiKeymap>().set_changed()),
        ("device", |w| w.resource_mut::<InputMode>().set_changed()),
        ("text size", |w| w.resource_mut::<UiSettings>().text_scale = 1.25),
        ("focus", |w| w.resource_mut::<InputFocus>().clear()),
    ];
    for (case, _, told, moved) in ROWS.iter().filter(|r| r.0 != "journal") {
        let mut ui = resting(case);
        for (cause, change) in causes {
            change(ui.world_mut());
            assert!(started(&mut ui, &[moved.intern()]) > 0, "{case}: {cause}");
            ui.frames(40);
            assert_eq!(started(&mut ui, &everything()), 0, "{case} rests again after: {cause}");
        }
        ui.world_mut().write_message(sf_ui_bevy::UiNavEvent { screen: "nobody".into(), direction: bevy_math::CompassOctant::South, repeated: false });
        assert!(*case == "loading" || started(&mut ui, &[told.intern()]) > 0, "{case}: a press"); // it takes no input
    }
}

/// The sweep of an unknown progress is time: it runs, and stops with the first number.
#[test]
fn a_loading_bar_runs_only_while_it_sweeps() {
    let mut ui = resting("loading");
    let set = |ui: &mut Ui, progress| {
        let mut screens = ui.world_mut().query::<&mut LoadingScreen>();
        screens.iter_mut(ui.app.world_mut()).for_each(|mut s| s.model.progress = progress);
    };
    set(&mut ui, None);
    assert!((0..20).all(|_| started(&mut ui, &[Moved::Loading.intern()]) == 1));
    set(&mut ui, Some(0.5));
    let fill = {
        let mut parts = ui.world_mut().query::<&LoadingParts>();
        parts.single(ui.world()).unwrap().fill()
    };
    ui.frames(1);
    assert_eq!(ui.world().get::<Node>(fill).unwrap().width, Val::Percent(50.0));
    ui.frames(2);
    assert_eq!(started(&mut ui, &all()), 0);
}

/// After a rest: a hovered slot is chosen when its time is up, and a view slid out is gone when it arrived.
#[test]
fn what_runs_on_time_in_a_resting_bag_ends() {
    let mut ui = resting("wear");
    let of = |ui: &mut Ui| {
        let mut screens = ui.world_mut().query_filtered::<Entity, With<InventoryScreen>>();
        screens.single(ui.world()).unwrap()
    };
    let root = of(&mut ui);
    ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().wear.hover = Some((1, 0.1));
    ui.frames(3);
    assert!(ui.world().get::<InventoryScreen>(root).unwrap().wear.hover.is_some());
    ui.frames(10);
    let screen = ui.world().get::<InventoryScreen>(root).unwrap();
    assert!(screen.wear.hover.is_none() && screen.wear.slot == 1);

    ui.frames(60);
    ui.world_mut().get_mut::<InventoryScreen>(root).unwrap().switch_view();
    ui.frames(1);
    assert!(ui.world().get::<InventoryParts>(root).is_some(), "the other page is made in the same frame");
    ui.frames(120);
    assert!(!slide::leaves_of(ui.world().get::<ViewSlide>(root).unwrap()), "the page that left is gone");
    assert_eq!(started(&mut ui, &everything()), 0);
}

/// A pin set by the game shows in the same frame after a rest, at its place on the map.
#[test]
fn a_resting_map_shows_a_new_pin() {
    let mut ui = resting("map");
    let mut screens = ui.world_mut().query::<&mut MapScreen>();
    let pins = screens.single(ui.world()).unwrap().pins.len();
    screens.single_mut(ui.app.world_mut()).unwrap().pins.push((sf_map::PinId(987_654), Vec2::ZERO));
    let shown = |ui: &mut Ui| ui.world_mut().query::<&sf_ui_bevy::UiPart>().iter(ui.world()).filter(|p| p.0 == "sf-map-pin").count();
    ui.frames(1);
    assert_eq!(shown(&mut ui), pins + 1);
}

/// After a rest: a chest's list glides on after the wheel, and rests where it arrived.
#[test]
fn a_chest_glides_after_the_wheel_and_rests() {
    let (mut ui, root) = open_container_full(1000);
    // The full pane is the player's.
    ui.tap(GamepadButton::RightTrigger);
    ui.frames(60);
    assert_eq!(started(&mut ui, &everything()), 0);
    let wheel = bevy_input::mouse::MouseScrollUnit::Line;
    let phase = bevy_input::touch::TouchPhase::Moved;
    ui.world_mut().write_message(bevy_input::mouse::MouseWheel { unit: wheel, x: 0.0, y: -3.0, window: Entity::PLACEHOLDER, phase });
    let place = |ui: &Ui| {
        let screen = container(ui, root).0;
        screen.grids[screen.active.index()].scroll()
    };
    ui.frames(2);
    let early = place(&ui);
    ui.frames(120);
    assert!(early > 0.0 && place(&ui) > early, "it went on: {early} to {}", place(&ui));
    assert_eq!(started(&mut ui, &everything()), 0);
}

/// Another language's words for the first start reach its resting page.
#[test]
fn a_resting_setup_page_hears_its_own_words() {
    let mut ui = resting("setup ready");
    ui.world_mut().resource_mut::<SetupLabels>().prepare = "Go".into();
    ui.frames(2);
    assert!(ui.world_mut().query::<&Text>().iter(ui.world()).any(|t| t.0 == "Go"));
    let mut ui = resting("start home");
    ui.world_mut().resource_mut::<StartLabels>().play = "Go".into();
    ui.frames(2);
    assert!(ui.world_mut().query::<&Text>().iter(ui.world()).any(|t| t.0 == "Go"));
}

/// A map that learns its camera only after its first frames looks for the pointer again, though nothing else moved.
#[test]
fn a_resting_map_looks_again_when_its_camera_is_found() {
    let mut ui = resting("map");
    let world = ui.world_mut();
    let map = world.query_filtered::<Entity, With<MapScreen>>().single(world).expect("one map");
    world.get_mut::<ComputedUiTargetCamera>(map).expect("a camera").set_changed();
    assert!(started(&mut ui, &[Told::Map.intern()]) > 0);
    ui.frames(40);
    assert_eq!(started(&mut ui, &everything()), 0);
}
