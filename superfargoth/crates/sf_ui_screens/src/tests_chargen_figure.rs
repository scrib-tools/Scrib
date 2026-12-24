//! A creation window with a picture (`chargen_figure.rs`): the steppers go round, the slider turns it, every device gets everywhere.

use bevy::input::keyboard::Key;
use bevy::math::CompassOctant::{East, North, South, West};
use bevy::picking::PickingPlugin;
use bevy_ui_widgets::SliderValue;

use super::tests_chargen::{key, typing_ui_with};
use super::*;
use crate::ChargenWindowsIntent as Intent;
use crate::ChargenWindowsPart::{Back, Done, Item, Less, More, Stepper, Turn};
use crate::tests_hud_edit::Mouse;
use crate::{ChargenFigure, ChargenWindowPart, ChargenWindowsEvent, ChargenWindowsModel, ChargenWindowsPart, ChargenWindowsParts, ChargenWindowsScreen};

/// A list of kin; hats and scarves by steps; what the kin gives, under and beside.
fn looks(hat: usize, scarf: usize) -> ChargenWindowsModel {
    let options = |what: &str, n: usize| (0..n).map(|i| format!("{what} {i}")).collect();
    let stepper = |title: &str, n, picked| ChargenWindowPart::Stepper { title: title.into(), options: options(title, n), picked: Some(picked) };
    let lines = |title: &str, under| ChargenWindowPart::Lines { title: title.into(), text: format!("{title} +5"), under };
    let list = ChargenWindowPart::List { title: "Kin".into(), options: options("Sort", 4), picked: Some(1) };
    ChargenWindowsModel {
        window: "looks".into(),
        size: Some([800, 541]),
        parts: vec![list, stepper("Hat", 3, hat), stepper("Scarf", 2, scarf), lines("Gift", true), lines("Tune", false)],
        figure: Some(ChargenFigure { title: "Picture".into(), shown: true, turned: 600 }),
        back: Some("Back".into()),
        done: Some("Next".into()),
        ..ChargenWindowsModel::default()
    }
}

fn state(ui: &Ui, root: Entity) -> (Option<ChargenWindowsPart>, Option<f32>) {
    let screen = ui.world().get::<ChargenWindowsScreen>(root).unwrap();
    (screen.focus(), screen.turned())
}

fn entry(ui: &Ui, root: Entity, part: ChargenWindowsPart) -> Entity {
    ui.world().get::<ChargenWindowsParts>(root).unwrap().entry(part).unwrap()
}

/// Every ask so far: a message is gone two frames later, and a key takes four.
#[derive(Resource, Default)]
struct Asked(Vec<Intent>);

fn keep(app: &mut App) {
    app.init_resource::<Asked>().add_systems(Last, |mut events: MessageReader<ChargenWindowsEvent>, mut asked: ResMut<Asked>| asked.0.extend(events.read().map(|e| e.intent.clone())));
}

fn intents(ui: &mut Ui) -> Vec<Intent> {
    std::mem::take(&mut ui.world_mut().resource_mut::<Asked>().0)
}

#[test]
fn a_stepper_goes_round_both_ways_and_the_slider_stops_at_its_ends() {
    let hat = |option| Some(Intent::Pick { part: 1, option });
    let mut s = ChargenWindowsScreen::new(looks(2, 0));
    assert_eq!((s.focus(), s.turned()), (Some(Item(0, 1)), Some(600.0)), "it opens on the list's pick, turned as the file says");
    assert_eq!((s.navigate(West), s.focus(), s.navigate(South), s.focus()), (None, Some(Turn), None, Some(Stepper(1))));
    assert_eq!((s.navigate(East), s.activate(More(1), true), s.activate(Stepper(1), false)), (hat(0), hat(0), hat(0)), "past the last: the first");
    assert_eq!(s.activate(Stepper(1), true), None, "a click on the words is no step");
    s.model = looks(0, 0);
    assert_eq!((s.navigate(West), s.activate(Less(1), true), s.focus()), (hat(2), hat(2), Some(Stepper(1))), "before the first: the last");
    assert_eq!(s.navigate(South), None);
    assert_eq!(s.navigate(West), Some(Intent::Pick { part: 2, option: 1 }));
    for (to, there) in [(-5.0, 0.0), (5000.0, 999.0), (500.0, 500.0)] {
        s.turn(to);
        assert_eq!(s.turned(), Some(there));
    }
    // Nothing to step through, or only what is there: no pick, and no focus on an empty one.
    let mut bare = looks(0, 0);
    bare.parts[1] = ChargenWindowPart::Stepper { title: "Hat".into(), options: Vec::new(), picked: None };
    bare.parts[2] = ChargenWindowPart::Stepper { title: "Scarf".into(), options: vec!["Red".into()], picked: Some(0) };
    let mut s = ChargenWindowsScreen::new(bare);
    s.navigate(West);
    s.navigate(South);
    assert_eq!((s.focus(), s.navigate(East), s.activate(More(1), true)), (Some(Stepper(2)), None, None));
    // Without a picture the steppers are all there is to walk through.
    let mut s = ChargenWindowsScreen::new(ChargenWindowsModel { figure: None, ..looks(0, 0) });
    assert_eq!((s.navigate(East), s.focus(), s.turned()), (None, Some(Stepper(1)), None));
    assert_eq!((s.navigate(North), s.focus()), (None, Some(Item(0, 1))));
}

/// The whole window and back to its start, by the arrow keys and by a pad.
#[test]
fn keys_and_a_pad_walk_through_the_whole_window() {
    for pad in [false, true] {
        let mut ui = typing_ui_with(keep);
        let root = ui.open("lockpick", ChargenWindowsScreen::new(looks(0, 0)));
        ui.frames(3);
        intents(&mut ui);
        let go = |ui: &mut Ui, way| {
            match (pad, way) {
                (true, North) => ui.tap(GamepadButton::DPadUp),
                (true, South) => ui.tap(GamepadButton::DPadDown),
                (true, West) => ui.tap(GamepadButton::DPadLeft),
                (true, _) => ui.tap(GamepadButton::DPadRight),
                (false, North) => key(ui, KeyCode::ArrowUp, Key::ArrowUp),
                (false, South) => key(ui, KeyCode::ArrowDown, Key::ArrowDown),
                (false, West) => key(ui, KeyCode::ArrowLeft, Key::ArrowLeft),
                (false, _) => key(ui, KeyCode::ArrowRight, Key::ArrowRight),
            }
            state(ui, root)
        };
        assert_eq!(go(&mut ui, West), (Some(Turn), Some(600.0)));
        assert_eq!(go(&mut ui, East), (Some(Turn), Some(650.0)));
        assert_eq!([go(&mut ui, West).1, go(&mut ui, West).1], [Some(600.0), Some(550.0)]);
        assert_eq!(go(&mut ui, North).0, Some(Item(0, 1)), "up from the top: the list again");
        assert_eq!([go(&mut ui, West).0, go(&mut ui, South).0], [Some(Turn), Some(Stepper(1))]);
        assert_eq!(intents(&mut ui), [], "nothing was picked on the way");
        go(&mut ui, East);
        assert_eq!(intents(&mut ui), [Intent::Pick { part: 1, option: 1 }]);
        assert_eq!([go(&mut ui, South).0, go(&mut ui, South).0], [Some(Stepper(2)), Some(Done)]);
        assert_eq!([go(&mut ui, West).0, go(&mut ui, North).0], [Some(Back), Some(Item(0, 1))]);
        assert_eq!(ui.focus(), Some(entry(&ui, root, Item(0, 1))), "pad: {pad}");
        // The slider's thumb stands where the picture was left.
        ui.frames(2);
        let sliders: Vec<f32> = ui.world_mut().query::<&SliderValue>().iter(ui.world()).map(|v| v.0).collect();
        assert_eq!(sliders, [550.0]);
    }
}

/// The scroll stick to a side turns the picture, wherever the focus is.
#[test]
fn the_scroll_stick_turns_the_picture() {
    let mut ui = typing_ui_with(|_| {});
    let root = ui.open("lockpick", ChargenWindowsScreen::new(looks(0, 0)));
    ui.frames(3);
    let screen = ui.world().get::<UiScreenRoot>(root).unwrap().0.clone();
    ui.world_mut().write_message(sf_ui_bevy::UiScrollEvent { screen, pages: Vec2::new(0.5, 0.0) });
    ui.frames(2);
    let (focus, turned) = state(&ui, root);
    assert!(focus == Some(Item(0, 1)) && (turned.unwrap() - (600.0 + 0.5 * 0.3 * 999.0)).abs() < 0.01, "{turned:?}");
}

/// A mouse over the real picking: the slider dragged, the wheel over the picture, the arrows pressed.
#[test]
fn a_mouse_turns_the_picture_and_presses_the_arrows() {
    let mut ui = Ui::with(|app| {
        app.add_plugins(bevy::ui_widgets::ButtonPlugin);
        keep(app);
    });
    assert!(ui.app.is_plugin_added::<PickingPlugin>());
    let mut mouse = Mouse::new(&mut ui.app, 1.0);
    let root = ui.open("lockpick", ChargenWindowsScreen::new(looks(0, 0)));
    ui.frames(4);
    let place = |ui: &Ui, e: Entity| (ui.world().get::<UiGlobalTransform>(e).unwrap().translation, ui.world().get::<ComputedNode>(e).unwrap().size());
    let slider = ui.world_mut().query_filtered::<Entity, With<SliderValue>>().single(ui.world()).unwrap();
    let (middle, size) = place(&ui, slider);
    println!("slider {middle} {size}");
    assert!(size.x > 150.0, "{size}");
    let at = |share: f32| middle + Vec2::new((share - 0.5) * size.x, 0.0);
    mouse.go(&mut ui.app, at(0.5));
    mouse.press(&mut ui.app);
    let pressed = state(&ui, root);
    assert!(pressed.0 == Some(Turn) && (pressed.1.unwrap() - 500.0).abs() < 30.0, "{pressed:?}");
    mouse.go(&mut ui.app, at(0.6));
    mouse.go(&mut ui.app, at(0.75));
    let dragged = state(&ui, root).1.unwrap();
    assert!((dragged - 757.0).abs() < 30.0, "{dragged}");
    mouse.go(&mut ui.app, at(2.0));
    mouse.release(&mut ui.app);
    assert_eq!(state(&ui, root).1, Some(999.0), "it stops at the end");
    // The wheel over the picture: up is back.
    let picture = ui.world().get::<ChargenWindowsParts>(root).unwrap().picture().unwrap();
    let (centre, extent) = place(&ui, picture);
    assert!(extent.x > 150.0 && extent.y > 100.0, "{extent}");
    mouse.go(&mut ui.app, centre);
    mouse.turn(&mut ui.app, 1.0);
    assert_eq!(state(&ui, root).1, Some(949.0));
    mouse.turn(&mut ui.app, -2.0);
    assert_eq!(state(&ui, root).1, Some(999.0));
    // The arrows.
    intents(&mut ui);
    for (arrow, option) in [(More(1), 1), (Less(1), 2)] {
        let (at, _) = place(&ui, entry(&ui, root, arrow));
        mouse.go(&mut ui.app, at);
        mouse.press(&mut ui.app);
        mouse.release(&mut ui.app);
        assert_eq!((intents(&mut ui), state(&ui, root).0), (vec![Intent::Pick { part: 1, option }], Some(Stepper(1))));
    }
    // Where things stand: picture over steppers, the list right of them, one text under it, the other beside it.
    let x = |ui: &Ui, part| place(ui, entry(ui, root, part)).0;
    assert!(centre.y < middle.y && middle.y < x(&ui, Stepper(1)).y && x(&ui, Stepper(1)).y < x(&ui, Stepper(2)).y);
    let mut lines: Vec<Vec2> = ui.world_mut().query::<(&Name, &UiGlobalTransform)>().iter(ui.world()).filter(|(n, _)| n.as_str() == "sf-chargen-lines").map(|(_, t)| t.translation).collect();
    lines.sort_by(|a, b| a.x.total_cmp(&b.x));
    let list = x(&ui, Item(0, 0));
    assert!(middle.x < list.x && (lines[0].x - list.x).abs() < 40.0 && lines[0].y > list.y && lines[1].x > list.x + 100.0, "{list} {lines:?}");
    // Another window, and this one again: turned as the file says.
    let other = ChargenWindowsModel { window: "other".into(), figure: None, ..looks(0, 0) };
    for (model, turned) in [(other, None), (looks(0, 0), Some(600.0))] {
        ui.world_mut().get_mut::<ChargenWindowsScreen>(root).unwrap().model = model;
        ui.frames(2);
        assert_eq!(state(&ui, root).1, turned);
    }
}
