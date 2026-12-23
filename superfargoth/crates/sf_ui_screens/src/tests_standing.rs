//! How much the speaker likes the player, under the name in the dialogue window.

use bevy::picking::Pickable;
use sf_rpg_ui::Standing;
use sf_ui_bevy::UiFocusable;

use super::*;

fn set(ui: &mut Ui, root: Entity, standing: Option<Standing>) {
    ui.world_mut().get_mut::<DialogueScreen>(root).unwrap().view.set_standing(standing);
    ui.frames(2);
}

fn height(ui: &Ui, e: Entity) -> f32 {
    ui.world().get::<ComputedNode>(e).unwrap().size().y
}

#[test]
fn the_bar_follows_the_standing() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    let [_, bar, number] = dialogue(&ui, root).1.standing();
    let fill = ui.world().get::<Children>(bar).unwrap()[0];
    for (value, text, width) in [(40, "40/100", 40.0), (65, "65/100", 65.0), (0, "0/100", 0.0), (130, "100/100", 100.0)] {
        set(&mut ui, root, Some(Standing::new(value, 100)));
        assert_eq!(ui.text_of(number), text);
        assert_eq!(ui.world().get::<Node>(fill).unwrap().width, Val::Percent(width));
    }
    assert!(ui.world().get::<ComputedNode>(bar).unwrap().size().min_element() > 0.0, "laid out");
    // The app's own words.
    ui.world_mut().resource_mut::<ScreenLabels>().standing = "{value} of {highest}".into();
    set(&mut ui, root, Some(Standing::new(3, 10)));
    assert_eq!(ui.text_of(number), "3 of 10");
}

/// Without a standing the text starts where it did before there was one, and it does again once it goes.
#[test]
fn no_standing_no_bar_and_no_gap() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    let parts = dialogue(&ui, root).1;
    let ([row, ..], log) = (parts.standing(), parts.log());
    let full = height(&ui, log);
    assert_eq!((height(&ui, row), ui.world().get::<Node>(row).unwrap().display), (0.0, Display::None));
    set(&mut ui, root, Some(Standing::new(50, 100)));
    let shown = height(&ui, row);
    assert!(shown > 0.0 && height(&ui, log) < full, "the row takes its place: {shown}");
    set(&mut ui, root, None);
    assert_eq!((height(&ui, row), height(&ui, log)), (0.0, full));
}

#[test]
fn the_bar_takes_no_focus_and_no_clicks() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    set(&mut ui, root, Some(Standing::new(50, 100)));
    let [row, bar, number] = dialogue(&ui, root).1.standing();
    let fill = ui.world().get::<Children>(bar).unwrap()[0];
    for part in [row, bar, number, fill] {
        let e = ui.world().entity(part);
        assert_eq!(e.get::<Pickable>(), Some(&Pickable::IGNORE));
        assert!(!e.contains::<UiFocusable>() && !e.contains::<DialogueTarget>());
    }
    // A change leaves the focus where the player has it.
    ui.tap(GamepadButton::DPadDown);
    let (before, view) = (ui.focus(), dialogue(&ui, root).0.view.focus().cloned());
    set(&mut ui, root, Some(Standing::new(51, 100)));
    assert!(before.is_some());
    assert_eq!((ui.focus(), dialogue(&ui, root).0.view.focus().cloned()), (before, view));
}
