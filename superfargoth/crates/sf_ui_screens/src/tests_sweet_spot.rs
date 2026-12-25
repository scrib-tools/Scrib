//! The sweet spot view (`sweet_spot_screen.rs`): the model turns the parts, the pad and mouse become events.

use bevy::ecs::system::SystemState;
use bevy::math::Rot2;

use super::*;
use crate::{SweetSpotEvent, SweetSpotFeel, SweetSpotModel, SweetSpotParts, SweetSpotScreen};

fn open(ui: &mut Ui) -> Entity {
    let model = SweetSpotModel { title: "Adept lock".into(), done: 1, of: 3, ..SweetSpotModel::default() };
    ui.open("lockpick", SweetSpotScreen { model, feel: SweetSpotFeel { mouse_deg_per_px: 0.5, stick_deg_per_s: 90.0 } })
}

fn events(ui: &mut Ui) -> Vec<SweetSpotEvent> {
    ui.world_mut().resource_mut::<Messages<SweetSpotEvent>>().drain().collect()
}

#[test]
fn the_model_turns_the_pick_and_the_cylinder_and_fills_the_notches() {
    let mut ui = Ui::new();
    let root = open(&mut ui);
    ui.world_mut().get_mut::<SweetSpotScreen>(root).unwrap().model.aim_deg = -30.0;
    ui.world_mut().get_mut::<SweetSpotScreen>(root).unwrap().model.turn01 = 0.5;
    ui.world_mut().get_mut::<SweetSpotScreen>(root).unwrap().model.done = 2;
    ui.frames(2);
    let parts = ui.world().get::<SweetSpotParts>(root).unwrap();
    let turn = |e: Entity| ui.world().get::<UiTransform>(e).unwrap().rotation;
    assert_eq!(turn(parts.pick()), Rot2::degrees(-30.0));
    assert_eq!(turn(parts.cylinder()), Rot2::degrees(45.0));
    let fills: Vec<Color> = parts.dots().iter().map(|d| ui.world().get::<BackgroundColor>(*d).unwrap().0).collect();
    assert_eq!(fills.len(), 3);
    assert!(fills[0] == fills[1] && fills[1] != fills[2]);
    // The strain is a bar with a word, not only a colour.
    let mut screen = ui.world_mut().get_mut::<SweetSpotScreen>(root).unwrap();
    (screen.model.strain01, screen.model.strain) = (0.7, "Strain".into());
    ui.frames(2);
    let bar = ui.world_mut().query::<&StatBar>().iter(ui.world()).next().map(|b| b.current);
    assert!(bar == Some(0.7) && ui.text_of(root).contains("Strain"));
    assert!(ui.text_of(root).contains("Adept lock"));
}

/// A press of `button` and what it sent (messages live two frames).
fn pressed(ui: &mut Ui, button: GamepadButton) -> Vec<SweetSpotEvent> {
    ui.set_button(button, true);
    ui.frames(1);
    let got = events(ui);
    ui.set_button(button, false);
    ui.frames(1);
    got
}

#[test]
fn the_mouse_aims_the_button_turns_and_back_leaves() {
    let mut ui = Ui::new();
    let screen = open(&mut ui);
    events(&mut ui);
    let mut state = SystemState::<MessageWriter<bevy::input::mouse::MouseMotion>>::new(ui.world_mut());
    state.get_mut(ui.world_mut()).unwrap().write(bevy::input::mouse::MouseMotion { delta: Vec2::new(20.0, 4.0) });
    ui.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    ui.frames(1);
    assert_eq!(events(&mut ui), [SweetSpotEvent::Input { screen, aim_deg: 10.0, turn: true }]);
    ui.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
    let got = pressed(&mut ui, GamepadButton::West);
    assert!(!got.contains(&SweetSpotEvent::Auto { screen }), "not offered: {got:?}");
    ui.world_mut().get_mut::<SweetSpotScreen>(screen).unwrap().model.auto = true;
    let got = pressed(&mut ui, GamepadButton::West);
    assert!(got.contains(&SweetSpotEvent::Auto { screen }), "{got:?}");
    assert!(got.contains(&SweetSpotEvent::Input { screen, aim_deg: 0.0, turn: false }));
    assert!(pressed(&mut ui, GamepadButton::South).iter().any(|e| matches!(e, SweetSpotEvent::Input { turn: true, .. })), "confirm holds the turn");
    assert!(pressed(&mut ui, GamepadButton::East).contains(&SweetSpotEvent::Leave { screen }));
}
