//! The character window (`sheet_screen.rs`): the pad moves the focus, the rows say what the model says, long columns scroll.

use super::*;
use crate::{SheetPart, SheetRow, SheetScreen, SheetScreenModel, SheetScreenParts, SheetSectionView};

fn model() -> SheetScreenModel {
    let row = |i: usize| SheetRow { name: format!("Craft {i}"), value: i.to_string(), detail: format!("About craft {i}"), ..SheetRow::default() };
    let section = |title: &str, rows| SheetSectionView { title: title.into(), rows };
    SheetScreenModel {
        heading: "Ash".into(),
        about: "Of nowhere".into(),
        columns: vec![vec![section("Few", (0..2).map(row).collect())], vec![section("Many", (0..60).map(row).collect())]],
    }
}

fn part(ui: &Ui, root: Entity, column: usize, row: usize) -> Entity {
    ui.world().get::<SheetScreenParts>(root).unwrap().row(SheetPart { column, row }).unwrap()
}

#[test]
fn the_pad_moves_the_focus_over_drawn_rows_and_the_focused_row_scrolls_into_view() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", SheetScreen::new(model()));
    let text = ui.text_of(root);
    for shown in ["Ash", "Of nowhere", "Few", "Many", "Craft 59", "About craft 0"] {
        assert!(text.contains(shown), "{shown}");
    }
    assert_eq!(ui.focus(), Some(part(&ui, root, 0, 0)));
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), Some(part(&ui, root, 0, 1)));
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(ui.focus(), Some(part(&ui, root, 1, 1)));
    let last = part(&ui, root, 1, 59);
    let y = |ui: &Ui| ui.world().get::<UiGlobalTransform>(last).unwrap().translation.y;
    assert!(y(&ui) > TARGET.as_vec2().y, "sixty rows do not fit: {}", y(&ui));
    for _ in 0..58 {
        ui.tap(GamepadButton::DPadDown);
    }
    ui.frames(3);
    assert_eq!(ui.focus(), Some(last));
    assert!(y(&ui) > 0.0 && y(&ui) < TARGET.as_vec2().y, "the last row is in view: {}", y(&ui));
    assert!(ui.text_of(root).contains("About craft 59"));
}

#[test]
fn a_new_value_changes_the_row_in_place() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", SheetScreen::new(model()));
    let row = part(&ui, root, 0, 1);
    let mut next = model();
    next.columns[0][0].rows[1].value = "77".into();
    ui.world_mut().get_mut::<SheetScreen>(root).unwrap().model = next;
    ui.frames(2);
    assert_eq!(part(&ui, root, 0, 1), row, "the same entity");
    let value = ui.world().get::<SheetScreenParts>(root).unwrap().value(SheetPart { column: 0, row: 1 }).unwrap();
    assert_eq!(ui.text_of(value), "77");
}
