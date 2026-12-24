//! Rest and wait (`rest_screen.rs`): the mouse, the keys and the pad change the hours alike, and the hours are what is sent.

use bevy_ui_widgets::SliderValue;

use super::*;
use crate::{RestChoice, RestScreen, RestScreenEvent, RestScreenModel, RestScreenParts};

#[derive(Resource, Default)]
struct Sent(Vec<RestScreenEvent>);

fn open(model: RestScreenModel) -> (Ui, Entity) {
    let mut ui = Ui::with(|app| {
        app.init_resource::<Sent>().add_systems(Last, |mut m: MessageReader<RestScreenEvent>, mut sent: ResMut<Sent>| sent.0.extend(m.read()));
    });
    let root = ui.open("lockpick", RestScreen::new(model, 8));
    (ui, root)
}

fn model() -> RestScreenModel {
    RestScreenModel { can_sleep: true, max_hours: 12, rest_label: "Nap".into(), wait_label: "Linger".into(), ok_label: "Fine".into(), ..RestScreenModel::default() }
}

fn parts(ui: &Ui, root: Entity) -> &RestScreenParts {
    ui.world().get(root).unwrap()
}

fn hours(ui: &Ui, root: Entity) -> u32 {
    ui.world().get::<RestScreen>(root).unwrap().hours()
}

fn press(ui: &mut Ui, entity: Entity) {
    ui.world_mut().trigger(Activate { entity });
    ui.frames(2);
}

#[test]
fn the_mouse_changes_the_hours_by_the_buttons_and_the_slider() {
    let (mut ui, root) = open(model());
    let [less, more] = parts(&ui, root).steps();
    let slider = parts(&ui, root).slider();
    let entry = ui.focus();
    press(&mut ui, more);
    assert_eq!(hours(&ui, root), 9);
    press(&mut ui, less);
    press(&mut ui, less);
    assert_eq!(hours(&ui, root), 7);
    assert_eq!(slider_value(&ui, slider), SliderValue(7.0));
    assert_eq!(ui.focus(), entry, "the focus stays on the entry");
    let off = |ui: &Ui, e| ui.world().get::<bevy_ui::InteractionDisabled>(e).is_some();
    assert!(!off(&ui, less) && !off(&ui, more));

    drag_slider(&mut ui, slider, 11.6);
    assert_eq!((hours(&ui, root), slider_value(&ui, slider)), (12, SliderValue(12.0)));
    ui.frames(1);
    assert!(off(&ui, more), "nothing beyond the most");
    drag_slider(&mut ui, slider, 1.2);
    ui.frames(1);
    assert_eq!((hours(&ui, root), slider_value(&ui, slider)), (1, SliderValue(1.0)));
    assert!(off(&ui, less) && !off(&ui, more));

    let wait = parts(&ui, root).entry(RestChoice::Wait).unwrap();
    press(&mut ui, wait);
    assert_eq!(ui.world().resource::<Sent>().0, [RestScreenEvent { screen: root, choice: RestChoice::Wait, hours: 1 }]);
}

#[test]
fn left_and_right_step_the_hours_from_any_entry() {
    let (mut ui, root) = open(model());
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadDown);
    tap_key(&mut ui, KeyCode::ArrowRight);
    assert_eq!(hours(&ui, root), 10);
    tap_key(&mut ui, KeyCode::ArrowLeft);
    ui.tap(GamepadButton::South);
    assert_eq!(ui.world().resource::<Sent>().0, [RestScreenEvent { screen: root, choice: RestChoice::Wait, hours: 9 }]);
}

#[test]
fn a_refusal_shows_its_reason_and_one_way_out() {
    let (mut ui, root) = open(RestScreenModel { refused: true, note: "Wolves.".into(), ..model() });
    let text = ui.text_of(root);
    assert!(text.contains("Wolves.") && text.contains("Fine") && !text.contains("Nap") && !text.contains("Linger"), "{text}");
    let amount = ui.world().get::<ChildOf>(parts(&ui, root).hours_line()).unwrap().parent();
    assert_eq!(ui.world().get::<Node>(amount).unwrap().display, Display::None);
    ui.tap(GamepadButton::South);
    assert_eq!(ui.world().resource::<Sent>().0, [RestScreenEvent { screen: root, choice: RestChoice::Cancel, hours: 8 }]);
}

/// An entry is as wide as the column, and its word stands on one line.
#[test]
fn an_entry_is_a_whole_row() {
    let (ui, root) = open(model());
    let size = |e: Entity| ui.world().get::<ComputedNode>(e).unwrap().size();
    let line = ui.world().get::<ChildOf>(parts(&ui, root).slider()).unwrap().parent();
    for choice in [RestChoice::Rest, RestChoice::Wait] {
        let entry = parts(&ui, root).entry(choice).unwrap();
        let word = ui.world().get::<Children>(entry).unwrap()[0];
        println!("{choice:?}: row {}, word {}, line {}", size(entry), size(word), size(line));
        assert!((size(entry).x - size(line).x).abs() < 1.0, "{choice:?}");
        assert_eq!(ui.world().get::<bevy::text::ComputedTextBlock>(word).unwrap().buffer().lines().count(), 1, "{choice:?}");
    }
}
