//! The line of keys (`legend.rs`): menus only, from the live keymap; a click on a hint does what its key does.

use std::sync::Arc;

use sf_ui::Device;
use sf_ui_bevy::{GamepadFamily, InputMode, MessageBoxConfig, MessageBoxView, MessageBoxes, RichReader, UiAction};

use super::*;
use super::{tests_chargen, tests_chargen_windows, tests_compose, tests_craft, tests_list, tests_map};
use crate::tests_services::{list_screen, trade_screen};
use crate::{ChargenWindowsScreen, Legend, LegendKey, LegendShown, ListScreen, RestScreen, RestScreenModel, SheetRow, SheetScreen, SheetScreenModel, SheetSectionView};

pub(super) fn legend_ui(device: Device) -> Ui {
    let mut ui = Ui::with(|app| {
        app.insert_resource(UiRegistryRes(registry_with_modal())).insert_resource(LegendShown(true));
    });
    ui.world_mut().resource_mut::<InputMode>().0 = device;
    ui
}

/// The words on screen, a button and what it does each; empty: no bar.
pub(super) fn line(ui: &mut Ui) -> Vec<String> {
    ui.frames(3);
    let Some(bar) = ui.world_mut().query_filtered::<Entity, With<Legend>>().iter(ui.world()).next() else { return Vec::new() };
    if !shown(ui, bar) {
        return Vec::new();
    }
    let hints: Vec<Entity> = ui.world().get::<Children>(bar).map(|c| c.to_vec()).unwrap_or_default();
    hints.into_iter().filter(|h| shown(ui, *h)).map(|h| ui.text_of(h)).collect()
}

fn sheet(key: &str) -> SheetScreen {
    let row = SheetRow { name: "Ember".into(), key: key.into(), ..SheetRow::default() };
    SheetScreen::new(SheetScreenModel { columns: vec![vec![SheetSectionView { title: "Songs".into(), rows: vec![row] }]], ..SheetScreenModel::default() })
}

#[test]
fn the_legend_names_the_bound_buttons() {
    let mut ui = legend_ui(Device::Gamepad);
    ui.open("lockpick", sheet("ember"));
    assert_eq!(line(&mut ui), ["ASelect", "BBack"]);
    ui.tap(GamepadButton::East);
    assert!(line(&mut ui).is_empty(), "closed");
    ui.open("lockpick", sheet(""));
    assert_eq!(line(&mut ui), ["BBack"], "a row that cannot be chosen offers no Select");
}

#[test]
fn a_rebind_changes_the_legend() {
    let mut ui = legend_ui(Device::Gamepad);
    ui.open("lockpick", saveload_model());
    // The newest save is selected from the start.
    let before = line(&mut ui);
    assert!(before.contains(&"XDelete".to_owned()), "{before:?}");
    let slot = sf_ui::SlotRef { action: UiAction::Context1.id(), device: Device::Gamepad, slot: 0 };
    ui.world_mut().resource_mut::<UiKeymap>().0.set(&slot.action, Device::Gamepad, &["pad:Select"]).unwrap();
    let rebound: Vec<String> = line(&mut ui).into_iter().filter(|h| h.ends_with("Delete")).collect();
    assert!(rebound.len() == 1 && rebound[0] != "XDelete", "{rebound:?}");
    ui.world_mut().resource_mut::<UiKeymap>().0.unbind(&slot).unwrap();
    assert!(line(&mut ui).iter().all(|h| !h.contains("Delete")), "unbound: left out");
}

#[test]
fn nothing_to_delete_offers_no_delete() {
    let mut ui = legend_ui(Device::Gamepad);
    ui.open("lockpick", SaveLoadScreen::new(SaveLoadModel { entries: Vec::new(), ..saves(SaveLoadMode::Load) }));
    let line = line(&mut ui);
    assert!(line.contains(&"BBack".to_owned()) && line.iter().all(|h| !h.contains("Delete")), "{line:?}");
}

#[test]
fn the_classic_main_menu_has_no_bar_over_its_last_button() {
    let mut ui = legend_ui(Device::Gamepad);
    ui.open("main_menu", MainMenuScreen::new(demo::main_menu()).with_look(sf_ui::MainMenuLook::Classic));
    assert_eq!(line(&mut ui), Vec::<String>::new());
}

#[test]
fn another_pad_family_changes_the_buttons() {
    let mut ui = legend_ui(Device::Gamepad);
    ui.open("lockpick", sheet("ember"));
    let xbox = line(&mut ui);
    ui.world_mut().insert_resource(GamepadFamily(sf_ui::PadFamily::PlayStation));
    let other = line(&mut ui);
    assert!(other.len() == xbox.len() && other != xbox, "{xbox:?} {other:?}");
}

fn saveload_model() -> SaveLoadScreen {
    SaveLoadScreen::new(SaveLoadModel { can_delete: true, ..saves(SaveLoadMode::Load) })
}

#[test]
fn no_legend_over_play() {
    for device in [Device::Kbm, Device::Gamepad] {
        let mut ui = legend_ui(device);
        ui.open("hud", HudScreen);
        assert!(line(&mut ui).is_empty());
    }
}

#[test]
fn by_mouse_and_keys_the_line_leaves_select_out_and_a_click_is_the_key() {
    let mut ui = legend_ui(Device::Kbm);
    ui.open("lockpick", sheet("ember"));
    assert_eq!(line(&mut ui), ["EscBack"]);
    let back = ui.world_mut().query_filtered::<Entity, With<LegendKey>>().iter(ui.world()).next().unwrap();
    let (pointer, hit) = pointer_hit(&mut ui);
    let button = PointerButton::Primary;
    ui.world_mut().trigger(PointerClick { entity: back, pointer, hit, button, duration: Duration::ZERO, count: 1 });
    assert!(line(&mut ui).is_empty(), "closed as by Esc");
    assert!(!ui.world().resource::<ScreenStackRes>().0.is_open("lockpick"));
}

/// Options and Key bindings have no Back button: the line of keys is the mouse's way out.
#[test]
fn a_click_on_the_line_leaves_options_and_key_bindings() {
    for name in ["options", "key bindings"] {
        let mut ui = legend_ui(Device::Kbm);
        (STOCK.iter().find(|s| s.0 == name).unwrap().2)(&mut ui);
        let line = line(&mut ui);
        assert!(line.contains(&"EscBack".to_owned()), "{name}: {line:?}");
        let back = ui.world_mut().query::<(Entity, &LegendKey)>().iter(ui.world()).find(|(_, key)| key.0 == UiAction::Back).unwrap().0;
        let (pointer, hit) = pointer_hit(&mut ui);
        let button = PointerButton::Primary;
        ui.world_mut().trigger(PointerClick { entity: back, pointer, hit, button, duration: Duration::ZERO, count: 1 });
        ui.frames(2);
        assert!(ui.world().resource::<ScreenStackRes>().0.input_target().is_none(), "{name}: closed as by Esc");
    }
}

#[test]
fn the_carry_views_verbs_stand_in_the_line() {
    let mut ui = legend_ui(Device::Gamepad);
    let root = open_carry(&mut ui, 5);
    let line = line(&mut ui);
    assert!(says(&line, "Take off") && says(&line, "Back"), "{line:?}");
    assert_eq!(with_class(&ui, root, "sf-carry-verb").len(), 0, "no second line");
}

#[test]
fn the_legend_is_the_top_screens() {
    let mut ui = legend_ui(Device::Gamepad);
    ui.open("lockpick", sheet("ember"));
    ui.open("confirm", RestScreen::new(RestScreenModel::default(), 1));
    ui.world_mut().resource_mut::<ScreenStackRes>().0.close("confirm");
    assert_eq!(line(&mut ui), ["ASelect", "BBack"]);
    ui.open("confirm", Node::default());
    assert!(line(&mut ui).is_empty(), "a modal without a list hides the menu's");
}

#[test]
fn an_override_turns_the_legend_on() {
    let mut ui = legend_ui(Device::Gamepad);
    ui.open("lockpick", sheet("ember"));
    ui.world_mut().insert_resource(LegendShown::default());
    assert!(line(&mut ui).is_empty(), "off by default");
    ui.world_mut().insert_resource(LegendShown(true));
    assert_eq!(line(&mut ui).len(), 2);
}

/// Open `bundle` in a fresh UI with a pad.
fn on_pad(bundle: impl Bundle) -> (Ui, Entity) {
    let mut ui = legend_ui(Device::Gamepad);
    let root = ui.open("lockpick", bundle);
    (ui, root)
}

/// What `button` says it does.
fn says(line: &[String], word: &str) -> bool {
    line.iter().any(|h| h.ends_with(word))
}

fn open_scroll(ui: &mut Ui, lines: usize, takeable: bool) {
    let root = ui.open("lockpick", Node { width: Val::Px(500.0), height: Val::Px(300.0), ..default() });
    let mut doc = sf_ui::RichDoc::default();
    for i in 0..lines {
        let mut line = sf_ui::Paragraph::new(sf_ui::Align::Start);
        line.push_text(&format!("Line {i} of a long letter."), &sf_ui::RunStyle::default());
        doc.push(sf_ui::Block::Paragraph(line));
    }
    ui.world_mut().spawn((RichReader::scroll(Arc::new(doc)).takeable(takeable), ChildOf(root)));
    ui.frames(6);
}

#[test]
fn a_slider_row_has_no_select_and_one_page_no_page_buttons() {
    let registry = demo::registry();
    let mut model = OptionsModel::from_settings(&registry, None, None);
    let (mut ui, root) = on_pad(OptionsScreen::new(model.clone()));
    show_options_page(&mut ui, root, "gameplay");
    ui.frames(2);
    let mut seen = Vec::new();
    for _ in 0..3 {
        let list = line(&mut ui);
        assert!(says(&list, "Previous") && says(&list, "Next") && says(&list, "Back"), "{list:?}");
        let focus = ui.world().get::<OptionsScreen>(root).unwrap().focus().clone();
        seen.push((focus, says(&list, "Select")));
        ui.tap(GamepadButton::DPadDown);
    }
    let row = |k: &str| OptionsFocus::Row(k.into());
    assert_eq!(seen, [(row("demo.difficulty"), false), (row("demo.subtitles"), true), (row("demo.subtitles"), true)]);

    // A staged row: Apply has a button of its own.
    let subtitles = model.pages.iter_mut().flat_map(|p| &mut p.rows).find(|r| r.key == "demo.subtitles").unwrap();
    subtitles.in_force = Some(sf_ui::SettingValue::Bool(false));
    let (mut ui, root) = on_pad(OptionsScreen::new(model.clone()));
    assert!(says(&line(&mut ui), "Apply"));
    ui.world_mut().get_mut::<OptionsScreen>(root).unwrap().model.set_enabled("demo.subtitles", false);
    ui.frames(2);
    assert!(!says(&line(&mut ui), "Apply"));

    model.pages.truncate(1);
    let (mut ui, _) = on_pad(OptionsScreen::new(model));
    let list = line(&mut ui);
    assert!(!says(&list, "Previous") && !says(&list, "Next") && says(&list, "Back"), "{list:?}");
}

#[test]
fn a_count_dialog_offers_only_yes_and_no() {
    let inventory = DemoInventory::new(12);
    let (mut ui, root) = on_pad(demo::DemoContainer::default().screen(&inventory));
    // The panes' keys are in the one line.
    let footer = |ui: &mut Ui| {
        assert_eq!(line(ui).len(), loot::footer(ui, root).len(), "all of them, once");
        loot::footer(ui, root)
    };
    assert!(says(&footer(&mut ui), "Take all"));
    let several = {
        let screen = ui.world().get::<ContainerScreen>(root).unwrap();
        screen.container.rows().iter().find(|(_, r)| r.stack.count > 1).map(|(k, _)| *k).unwrap()
    };
    ui.world_mut().get_mut::<ContainerScreen>(root).unwrap().container.set_focus(Some(several));
    assert!(says(&footer(&mut ui), "How many?"));
    ui.tap(GamepadButton::West);
    assert_eq!(line(&mut ui), ["AOK", "BCancel"]);
    ui.tap(GamepadButton::East);
    assert!(says(&footer(&mut ui), "Take all"), "back in the panes");
}

#[test]
fn an_empty_container_has_no_take_all() {
    let inventory = DemoInventory::new(12);
    let screen = demo::DemoContainer { loadout: sf_rpg::Loadout::new() }.screen(&inventory);
    let (mut ui, root) = on_pad(screen);
    ui.frames(3);
    let list = loot::footer(&ui, root);
    assert!(!says(&list, "Take all") && says(&list, "Back"), "{list:?}");
}

#[test]
fn goodbye_is_named_only_when_it_is_allowed() {
    let mut ui = legend_ui(Device::Gamepad);
    let root = open_dialogue(&mut ui);
    assert!(says(&line(&mut ui), "BGoodbye"));
    ui.world_mut().get_mut::<DialogueScreen>(root).unwrap().view.activate(DialogueFocus::Topic(sf_rpg::RecordId::new("ferries"))).unwrap();
    ui.world_mut().resource_scope(|world, mut demo_world: Mut<DemoWorld>| {
        world.resource_scope(|world, mut talk: Mut<demo::DemoTalk>| {
            let mut screen = world.get_mut::<DialogueScreen>(root).unwrap();
            let ask = sf_rpg_ui::DialogueRequest::Ask(sf_rpg::RecordId::new("ferries"));
            talk.apply(&mut demo_world.world, &mut screen.view, &ask);
        });
    });
    assert_eq!(dialogue(&ui, root).0.view.mode(), DialogueMode::Choosing);
    assert_eq!(line(&mut ui), ["ASelect"], "an answer is due");
}

#[test]
fn a_trade_names_what_each_part_of_it_does() {
    let (mut ui, root) = on_pad(trade_screen());
    let list = line(&mut ui);
    assert!(says(&list, "Inventory") && says(&list, "The deal") && says(&list, "BCancel"), "{list:?}");
    assert!(!says(&list, "Accept") && !says(&list, "Reset") && !says(&list, "Trader"), "nothing is staged, and this is the trader's side: {list:?}");
    ui.tap(GamepadButton::RightThumb);
    let list = line(&mut ui);
    assert!(!says(&list, "The deal") && says(&list, "Trader") && says(&list, "BBack"), "{list:?}");
    ui.tap(GamepadButton::East);
    assert!(says(&line(&mut ui), "BCancel"), "from a pane Back leaves");
    assert!(ui.world().get::<TradeScreen>(root).is_some());
}

#[test]
fn an_offer_out_of_reach_has_no_select_and_a_question_has_no() {
    let (mut ui, _) = on_pad(list_screen());
    assert!(says(&line(&mut ui), "Select"));
    ui.tap(GamepadButton::DPadDown);
    let list = line(&mut ui);
    assert!(!says(&list, "Select") && says(&list, "Close"), "too dear: {list:?}");
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    assert_eq!(line(&mut ui), ["ASelect", "BNo"]);
}

#[test]
fn composing_says_what_back_does_now() {
    for (model, back) in [(tests_compose::model(1, None), "BClose"), (tests_compose::model(1, Some(0)), "BDone"), (tests_compose::asking(1), "BNever mind")] {
        let (mut ui, _) = on_pad(ComposeScreen::new(model));
        let list = line(&mut ui);
        assert_eq!(list.last().map(String::as_str), Some(back), "{list:?}");
    }
}

#[test]
fn a_letter_names_take_and_its_pages_only_when_there_are() {
    let mut ui = legend_ui(Device::Gamepad);
    open_scroll(&mut ui, 60, true);
    let list = line(&mut ui);
    assert!(says(&list, "XTake") && says(&list, "Next") && !says(&list, "Previous") && says(&list, "BClose"), "{list:?}");
    let mut ui = legend_ui(Device::Gamepad);
    open_scroll(&mut ui, 1, false);
    let list = line(&mut ui);
    assert!(!says(&list, "Take") && !says(&list, "Next") && says(&list, "BClose"), "{list:?}");
}

#[test]
fn clear_is_named_on_a_slot_that_can_be_cleared() {
    let mut ui = legend_ui(Device::Gamepad);
    open_keybinds(&mut ui);
    assert!(!says(&line(&mut ui), "Clear"), "the last input of an action that needs one stays");
    let mut steps = 0;
    while !says(&line(&mut ui), "XClear") {
        steps += 1;
        assert!(steps < 40, "no slot can be cleared");
        ui.tap(GamepadButton::DPadDown);
    }
    ui.tap(GamepadButton::West);
    ui.tap(GamepadButton::West);
    let list = line(&mut ui);
    assert!(!says(&list, "Clear") && says(&list, "Back"), "nothing left to clear: {list:?}");
}

#[test]
fn a_message_box_names_its_way_out() {
    let mut ui = Ui::with(|app| {
        app.insert_resource(UiRegistryRes(registry_with_modal())).insert_resource(LegendShown(true));
        app.insert_resource(MessageBoxConfig { screen: "confirm".into(), ..MessageBoxConfig::default() });
    });
    ui.world_mut().resource_mut::<InputMode>().0 = Device::Gamepad;
    let config = ui.world().resource::<MessageBoxConfig>().clone();
    ui.world_mut().resource_mut::<MessageBoxes>().show("Sure?", vec!["Yes".into(), "Never".into()], &config);
    ui.frames(3);
    let cancel = ui.world().resource::<MessageBoxes>().0.current().unwrap().cancel;
    let list = line(&mut ui);
    assert!(says(&list, "Select"), "{list:?}");
    assert_eq!(list.len(), 1 + usize::from(cancel.is_some()), "{list:?}");
    let bar = ui.world_mut().query_filtered::<&GlobalZIndex, With<Legend>>().single(ui.world()).unwrap().0;
    let under = ui.world_mut().query_filtered::<&GlobalZIndex, With<MessageBoxView>>().single(ui.world()).unwrap().0;
    assert!(bar > under, "over the box's backdrop");
}

/// Its Back goes from page to page and never closes it, so only the pages behind the first name it.
#[test]
fn the_start_page_names_back_on_the_pages_behind_the_first() {
    let mut ui = legend_ui(Device::Kbm);
    let root = ui.open("lockpick", StartPage::new(StartPageModel { play: true, ..StartPageModel::default() }));
    assert_eq!(line(&mut ui), Vec::<String>::new());
    for view in [StartAct::Mods, StartAct::Details] {
        ui.world_mut().get_mut::<StartPage>(root).unwrap().activate(&view);
        assert_eq!(line(&mut ui), ["EscBack"], "{view:?}");
        let back = ui.world_mut().query_filtered::<Entity, With<LegendKey>>().iter(ui.world()).next().unwrap();
        let (pointer, hit) = pointer_hit(&mut ui);
        ui.world_mut().trigger(PointerClick { entity: back, pointer, hit, button: PointerButton::Primary, duration: Duration::ZERO, count: 1 });
        assert_eq!(line(&mut ui), Vec::<String>::new(), "home again by a click");
        assert!(ui.world().resource::<ScreenStackRes>().0.is_open("lockpick"));
    }
}

/// Of the rows of a creation step a slider has nothing to confirm.
#[test]
fn a_chargen_slider_row_has_no_select() {
    let mut ui = legend_ui(Device::Gamepad);
    tests_chargen::open_rows(&mut ui);
    for select in [true, false, true] {
        assert_eq!(says(&line(&mut ui), "Select"), select);
        ui.tap(GamepadButton::DPadDown);
    }
}

/// A stock screen: its name, whether its Back does something (else the app gives it), how to open it from a made-up model.
pub(super) type Stock = (&'static str, bool, fn(&mut Ui));

pub(super) const STOCK: &[Stock] = &[
    ("pause", true, |ui| _ = ui.open("pause", PauseMenuScreen::new(PauseMenuModel::default()))),
    // Its Back is the app's to give; the demo gives none.
    ("main menu", false, |ui| _ = ui.open("main_menu", MainMenuScreen::new(demo::main_menu()).with_look(sf_ui::MainMenuLook::Modern))),
    ("death", false, |ui| _ = ui.open("death", DeathScreen::new(DeathScreenModel { fade: 1.0, ..DeathScreenModel::default() }))),
    ("rest", true, |ui| _ = ui.open("lockpick", RestScreen::new(RestScreenModel { can_sleep: true, max_hours: 24, ..RestScreenModel::default() }, 1))),
    ("level up", true, |ui| _ = ui.open("lockpick", LevelUpScreen::new(LevelUpScreenModel::default()))),
    ("sheet", true, |ui| _ = ui.open("lockpick", sheet("ember"))),
    ("creation", true, |ui| _ = ui.open("lockpick", ChargenScreen::new(tests_chargen::model()))),
    ("creation form", true, |ui| _ = ui.open("lockpick", ChargenWindowsScreen::new(tests_chargen_windows::papers("Reeds")))),
    ("creation lists", true, |ui| _ = ui.open("lockpick", ChargenWindowsScreen::new(tests_chargen_windows::kin(3, 3)))),
    ("creation question", true, |ui| _ = ui.open("lockpick", ChargenWindowsScreen::new(tests_chargen_windows::question()))),
    ("creation review", true, |ui| _ = ui.open("lockpick", ChargenWindowsScreen::new(tests_chargen_windows::summary()))),
    ("list", true, |ui| _ = ui.open("lockpick", ListScreen::new(tests_list::model(&[5, 45])))),
    ("saves", true, |ui| _ = ui.open("saveload", saveload_model())),
    ("start", false, |ui| _ = ui.open("lockpick", StartPage::new(StartPageModel { play: true, ..StartPageModel::default() }))),
    ("options", true, |ui| _ = ui.open("options", OptionsScreen::new(OptionsModel::from_settings(&demo::registry(), None, None)))),
    ("key bindings", true, |ui| _ = open_keybinds(ui)),
    ("journal", true, |ui| _ = open_journal(ui)),
    ("letter", true, |ui| open_scroll(ui, 60, true)),
    ("dialogue", true, |ui| _ = open_dialogue(ui)),
    ("inventory", true, |ui| _ = open_inventory(ui, 12)),
    ("container", true, |ui| _ = ui.open("container", demo::DemoContainer::default().screen(&DemoInventory::new(12)))),
    ("trade", true, |ui| _ = ui.open("container", trade_screen())),
    ("services", true, |ui| _ = ui.open("container", list_screen())),
    ("crafting", true, |ui| _ = ui.open("lockpick", CraftScreen::new(tests_craft::model(&[1, 2], 2)))),
    ("composing", true, |ui| _ = ui.open("lockpick", ComposeScreen::new(tests_compose::model(1, None)))),
    ("lock", true, |ui| _ = ui.open("lockpick", SweetSpotScreen::default())),
    ("map", true, |ui| _ = ui.open("lockpick", tests_map::screen())),
];

/// Every stock screen, opened from made-up models, says something, and Back where Back does something.
#[test]
fn every_stock_screen_names_its_buttons() {
    for (name, back, open) in STOCK {
        let mut ui = legend_ui(Device::Gamepad);
        open(&mut ui);
        let list = line(&mut ui);
        println!("{name}: {list:?}");
        assert!(!list.is_empty(), "{name} names nothing");
        assert_eq!(list.iter().any(|h| h.starts_with('B')), *back, "{name}: {list:?}");
        assert!(list.iter().all(|h| h.chars().count() > 1), "{name}: a button without a word: {list:?}");
    }
}

/// A list whose rows are readied has one that opens something instead.
#[test]
fn a_row_can_say_for_itself_what_choosing_it_does() {
    use crate::{ListGroup, ListRow, ListScreen, ListScreenModel};
    let row = |key: &str, act: &str| ListRow { key: key.into(), name: key.into(), act: act.into(), ..ListRow::default() };
    let groups = vec![ListGroup { rows: vec![row("new", "Begin one"), row("ember", "")], ..ListGroup::default() }];
    let (mut ui, _) = on_pad(ListScreen::new(ListScreenModel { groups, act: "Make ready".into(), ..ListScreenModel::default() }));
    let own = line(&mut ui);
    assert!(says(&own, "Begin one") && !says(&own, "Make ready"), "{own:?}");
    ui.tap(GamepadButton::DPadDown);
    let shared = line(&mut ui);
    assert!(says(&shared, "Make ready") && !says(&shared, "Begin one"), "{shared:?}");
}
