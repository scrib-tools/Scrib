//! The key bindings screen: its groups, its words, the "reset all" question, the list at the smallest window; and the last row of
//! an options page there.

use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_ui::{ActionDef, ActionRef, Device};

use super::*;
use crate::keybinds::KEYBINDS_PAGE;

const SMALL: UVec2 = UVec2::new(1280, 720);

/// Actions of two contexts, and a record that groups some of them.
fn grouped(ui: &mut Ui, record: &str) {
    let keymap = &mut ui.world_mut().resource_mut::<UiKeymap>().0;
    for (context, name) in [("den", "nap"), ("den", "purr"), ("den", "hiss"), ("yard", "dig"), ("yard", "chase")] {
        keymap.register(ActionDef::button(context, name, [])).unwrap();
    }
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let source = db.add_source("cats", &[]);
    let outcome = apply_record_file(&mut db, source, record, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    ui.world_mut().resource_mut::<UiRegistryRes>().0.set_option_pages(&db);
}

/// The lines of the list from top to bottom: a heading's words, or a row's name after "- ".
fn lines(ui: &Ui, root: Entity) -> Vec<String> {
    let list = with_class(ui, root, "sf-keybinds-rows")[0];
    let line = |e: Entity| match with_class(ui, e, "sf-keybinds-label").first() {
        Some(name) => format!("- {}", ui.text_of(*name)),
        None => ui.text_of(e),
    };
    let kept = |e: &Entity| ui.world().get::<scroll_mark::ScrollMark>(*e).is_none();
    ui.world().get::<Children>(list).unwrap().iter().filter(kept).map(line).collect()
}

/// The groups stand in the record's order with the rows in its order, an action of any context in any group; a name without an action and
/// a group without rows are passed over; what no group names follows under its context.
#[test]
fn keybinds_stand_in_the_groups_of_the_record() {
    let mut ui = Ui::new();
    let page = format!(
        r#"[define(kind: "ui.option_page", id: "{KEYBINDS_PAGE}", value: (order: 1, groups: [
            (id: "loud", rows: ["yard.chase", "den.hiss", "den.nobody"]),
            (id: "none", rows: ["den.nobody"]),
            (id: "still", rows: ["den.nap"]),
        ]))]"#
    );
    grouped(&mut ui, &page);
    let root = ui.open("keybinds", KeybindsScreen::new(None));
    ui.frames(2);
    let all = lines(&ui, root);
    assert_eq!(all[..5], ["Loud", "- Chase", "- Hiss", "Still", "- Nap"], "{all:?}");
    let rest = all.iter().position(|l| l == "Den").expect("the den's other actions");
    assert_eq!(all[rest..rest + 2], ["Den", "- Purr"], "{all:?}");
    assert!(all.windows(2).any(|w| w == ["Yard", "- Dig"]), "{all:?}");
    let first = ui.world().get::<KeybindsParts>(root).unwrap().row(&ActionRef::new("yard", "chase")).unwrap();
    assert_eq!(ui.world().get::<ChildOf>(ui.world().get::<ChildOf>(ui.focus().unwrap()).unwrap().parent()).unwrap().parent(), first, "the focus starts at the top row");
}

/// Two actions on one input have a sign after their names, and a refused "clear" says why in the player's words.
#[test]
fn keybinds_mark_a_shared_input_and_name_a_needed_one() {
    let mut ui = Ui::new();
    let root = open_keybinds(&mut ui);
    let (confirm, back) = (sf_ui_bevy::UiAction::Confirm.id(), sf_ui_bevy::UiAction::Back.id());
    let name = |ui: &Ui, action: &ActionRef| {
        let row = ui.world().get::<KeybindsParts>(root).unwrap().row(action).unwrap();
        ui.text_of(with_class(ui, row, "sf-keybinds-label")[0])
    };
    assert_eq!(name(&ui, &confirm), "Confirm");
    ui.world_mut().resource_mut::<UiKeymap>().0.set(&confirm, Device::Gamepad, &["pad:East"]).unwrap();
    ui.frames(2);
    assert_eq!([name(&ui, &confirm), name(&ui, &back)], ["Confirm  !", "Back  !"]);

    // Up is needed: X on its only button takes nothing.
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::West);
    let status = with_class(&ui, root, "sf-keybinds-status")[0];
    assert_eq!(ui.text_of(status), "Nav up needs at least one key or button.");
    assert_eq!(ui.world().resource::<UiKeymap>().0.bound(&sf_ui_bevy::UiAction::NavUp.id(), Device::Gamepad), ["pad:DPadUp"]);
}

/// "Reset all" asks, with No in focus; No and Back leave every key as it is, Yes sets them back; with nothing changed it asks nothing.
#[test]
fn reset_all_asks_first() {
    let mut ui = Ui::new();
    let root = open_keybinds(&mut ui);
    let sprint = ActionRef::new("gameplay", "sprint");
    let changed = |ui: &Ui| ui.world().resource::<UiKeymap>().0.rows(None).iter().any(|r| r.modified);
    let parts = |ui: &Ui| {
        let parts = ui.world().get::<KeybindsParts>(root).unwrap();
        (parts.reset_all(), parts.question(), parts.answers())
    };
    let (reset, question, [yes, no]) = parts(&ui);
    let press = |ui: &mut Ui, e: Entity| {
        ui.world_mut().trigger(Activate { entity: e });
        ui.frames(2);
    };
    assert!(ui.class_of(reset).contains("disabled"));
    press(&mut ui, reset);
    assert!(!shown(&ui, question), "nothing to reset");

    // A change of another context counts: the button is for all.
    let keymap = &mut ui.world_mut().resource_mut::<UiKeymap>().0;
    keymap.register(ActionDef::button("gameplay", "sprint", ["key:KeyV"])).unwrap();
    keymap.set(&sprint, Device::Kbm, &["key:KeyN"]).unwrap();
    ui.frames(2);
    assert!(!ui.class_of(reset).contains("disabled"));

    for leave in [GamepadButton::South, GamepadButton::East] {
        press(&mut ui, reset);
        assert!(shown(&ui, question));
        assert_eq!(ui.focus(), Some(no), "a slip costs no keys");
        ui.tap(GamepadButton::DPadDown);
        assert_eq!(ui.focus(), Some(no), "the question keeps the focus");
        ui.tap(leave);
        ui.frames(2);
        assert!(!shown(&ui, question) && changed(&ui), "{leave:?}");
        assert_eq!(ui.focus(), Some(reset), "{leave:?}: back where it was asked");
        assert!(ui.world().resource::<ScreenStackRes>().0.is_open("keybinds"), "{leave:?}: the screen stays");
    }
    press(&mut ui, reset);
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(ui.focus(), Some(yes));
    ui.tap(GamepadButton::South);
    ui.frames(2);
    assert!(!changed(&ui) && !shown(&ui, question));
    assert_eq!(ui.focus(), Some(reset));
}

/// What is asked about a key lies over a dim ground that takes the clicks.
#[test]
fn a_key_capture_dims_the_list() {
    let mut ui = Ui::new();
    let root = open_keybinds(&mut ui);
    let up = |ui: &Ui| with_class(ui, root, "sf-question-dim").into_iter().filter(|e| shown(ui, *e)).count();
    assert_eq!(up(&ui), 0);
    let cell = ui.focus().unwrap();
    ui.world_mut().trigger(Activate { entity: cell });
    ui.frames(2);
    assert_eq!(up(&ui), 1);
}

/// `inner` stands whole in the view of `outer`.
fn whole(ui: &Ui, inner: Entity, outer: Entity) -> bool {
    let edges = |e: Entity| {
        let half = ui.world().get::<ComputedNode>(e).unwrap().size().y / 2.0;
        let at = ui.world().get::<UiGlobalTransform>(e).unwrap().translation.y;
        (at - half, at + half)
    };
    let ((top, bottom), (from, to)) = (edges(inner), edges(outer));
    top >= from - 1.0 && bottom <= to + 1.0
}

/// The first thing in `list` that is not its scroll mark.
fn heading(ui: &Ui, list: Entity) -> Entity {
    ui.world().get::<Children>(list).unwrap().iter().find(|e| ui.world().get::<scroll_mark::ScrollMark>(*e).is_none()).unwrap()
}

/// On the smallest window every row one steps to stands whole in the list, down to the last and up again to the first.
#[test]
fn every_focused_row_is_whole_on_the_smallest_window() {
    let mut ui = Ui::sized(SMALL, |_| {});
    let root = ui.open("keybinds", KeybindsScreen::new(None));
    ui.frames(3);
    let list = with_class(&ui, root, "sf-keybinds-rows")[0];
    let is_row = |e: &Entity| ui.class_of(*e).split_whitespace().any(|c| c == "sf-keybinds-row");
    let rows: Vec<Entity> = ui.world().get::<Children>(list).unwrap().iter().filter(is_row).collect();
    for button in [GamepadButton::DPadDown, GamepadButton::DPadUp] {
        let mut order: Vec<Entity> = rows.clone();
        if button == GamepadButton::DPadUp {
            order.reverse();
            // From "reset all" to the last row.
            ui.tap(button);
            ui.frames(3);
        }
        for (i, row) in order.iter().enumerate() {
            assert!(with_class(&ui, *row, "sf-keybinds-slot").contains(&ui.focus().unwrap()), "{button:?}: row {i} has no focus");
            assert!(whole(&ui, ui.focus().unwrap(), list), "{button:?}: row {i}");
            ui.tap(button);
            ui.frames(3);
        }
    }
    let heading = heading(&ui, list);
    assert!(whole(&ui, heading, list), "the first heading comes back");
}

/// The same for an options page with every kind of row.
#[test]
fn every_focused_option_is_whole_on_the_smallest_window() {
    let mut ui = Ui::sized(SMALL, |_| {});
    let open = demo::sizes::MENUS.iter().find(|c| c.name == "options page").unwrap().open;
    let root = open(ui.world_mut(), false);
    ui.frames(4);
    let list = with_class(&ui, root, "sf-options-rows")[0];
    // A disabled row takes no focus.
    let enabled = |k: &String| !ui.class_of(options_parts(&ui, root).row(k).unwrap()).contains("disabled");
    let keys: Vec<String> = options_parts(&ui, root).row_keys().into_iter().filter(enabled).collect();
    let rows: Vec<Entity> = keys.iter().map(|k| options_parts(&ui, root).row(k).unwrap()).collect();
    for down in [true, false] {
        let order: Vec<usize> = if down { (0..rows.len()).collect() } else { (0..rows.len()).rev().collect() };
        for i in order {
            for _ in 0..rows.len() + 4 {
                if ui.focus() == Some(rows[i]) {
                    break;
                }
                ui.tap(if down { GamepadButton::DPadDown } else { GamepadButton::DPadUp });
            }
            assert_eq!(ui.focus(), Some(rows[i]), "{}: no way there", keys[i]);
            ui.frames(3);
            assert!(whole(&ui, rows[i], list), "down {down}: {}", keys[i]);
        }
    }
    let heading = heading(&ui, list);
    assert!(whole(&ui, heading, list), "the first heading comes back");
}
