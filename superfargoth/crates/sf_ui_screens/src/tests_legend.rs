//! The button legend (`legend.rs`): a pad only, menus only, from the live keymap.

use sf_ui::Device;
use sf_ui_bevy::{GamepadFamily, InputMode, UiAction};

use super::*;
use crate::{Legend, LegendShown, RestScreen, RestScreenModel, SheetRow, SheetScreen, SheetScreenModel, SheetSectionView};

fn legend_ui(device: Device) -> Ui {
    let mut ui = Ui::with(|app| {
        app.insert_resource(UiRegistryRes(registry_with_modal())).insert_resource(LegendShown(true));
    });
    ui.world_mut().resource_mut::<InputMode>().0 = device;
    ui
}

/// The words on screen, a button and what it does each; empty: no bar.
fn line(ui: &mut Ui) -> Vec<String> {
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
fn no_legend_for_mouse_and_keyboard_or_over_play() {
    let mut ui = legend_ui(Device::Kbm);
    ui.open("lockpick", sheet("ember"));
    assert!(line(&mut ui).is_empty());
    let mut ui = legend_ui(Device::Gamepad);
    ui.open("hud", HudScreen);
    assert!(line(&mut ui).is_empty());
}

#[test]
fn the_carry_view_has_no_second_legend() {
    let mut ui = legend_ui(Device::Gamepad);
    open_carry(&mut ui, 5);
    assert!(line(&mut ui).is_empty());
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
