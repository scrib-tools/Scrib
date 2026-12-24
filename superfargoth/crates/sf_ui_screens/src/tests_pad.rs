//! Every stock screen with a pad alone: a real `Gamepad`, no key and no pointer.

use sf_ui::Device;

use super::tests_legend::STOCK;
use super::*;

/// What the screens asked of the app, and the buttons that were activated.
#[derive(Resource, Default)]
struct Asked(Vec<String>);

fn note<M: Message + std::fmt::Debug>(mut events: MessageReader<M>, mut asked: ResMut<Asked>) {
    asked.0.extend(events.read().map(|e| format!("{e:?}")));
}

/// What can be seen. The D-pad looks for visible neighbours; the bare test app lacks the renderer's system that works it out.
fn see(mut nodes: Query<(&Visibility, &mut InheritedVisibility, Option<&ChildOf>)>, order: Query<(Entity, Option<&ChildOf>), With<Visibility>>) {
    for (entity, parent) in &order {
        let mut up = parent.map(ChildOf::parent);
        let mut seen = nodes.get(entity).is_ok_and(|n| *n.0 != Visibility::Hidden);
        while let Some(Ok((visibility, _, parent))) = up.filter(|_| seen).map(|e| nodes.get(e)) {
            seen = *visibility != Visibility::Hidden;
            up = parent.map(ChildOf::parent);
        }
        if let Ok((_, mut inherited, _)) = nodes.get_mut(entity) {
            *inherited = if seen { InheritedVisibility::VISIBLE } else { InheritedVisibility::HIDDEN };
        }
    }
}

fn pad_ui() -> Ui {
    Ui::with(|app| {
        app.insert_resource(UiRegistryRes(registry_with_modal()))
            .init_resource::<Asked>()
            .add_systems(PostUpdate, see)
            .add_observer(|on: On<Activate>, mut asked: ResMut<Asked>| asked.0.push(format!("{:?}", on.event())))
            .add_systems(Last, (note::<ChargenScreenEvent>, note::<ComposeScreenEvent>, note::<ContainerEvent>, note::<CraftScreenEvent>))
            .add_systems(Last, (note::<DeathScreenEvent>, note::<DialogueRequestEvent>, note::<InventoryEvent>, note::<LevelUpScreenEvent>))
            .add_systems(Last, (note::<MainMenuEvent>, note::<MapScreenEvent>, note::<OptionsEvent>, note::<PauseMenuEvent>))
            .add_systems(Last, (note::<RestScreenEvent>, note::<SaveLoadEvent>, note::<SweetSpotEvent>, note::<ServiceScreenEvent>));
    })
}

fn asked(ui: &mut Ui) -> Vec<String> {
    std::mem::take(&mut ui.world_mut().resource_mut::<Asked>().0)
}

/// A key capture started from the pad runs out by itself, on a keyboard slot (no pad button is an answer there) and on a pad
/// slot, in a paused game too; nothing is bound and the pad drives the screen again.
#[test]
fn a_pad_gets_out_of_a_key_capture() {
    for (device, right) in [(Device::Kbm, 0), (Device::Gamepad, 2)] {
        let mut ui = pad_ui();
        let root = open_keybinds(&mut ui);
        ui.world_mut().resource_mut::<Time<Virtual>>().pause();
        (0..right).for_each(|_| ui.tap(GamepadButton::DPadRight));
        let cell = ui.focus();
        let before = ui.world().resource::<UiKeymap>().0.to_tables();
        let capturing = |ui: &Ui| ui.world().resource::<UiRebinder>().0.capturing().map(|s| s.device);

        ui.tap(GamepadButton::South);
        assert_eq!(capturing(&ui), Some(device));
        if device == Device::Kbm {
            for button in [GamepadButton::East, GamepadButton::South, GamepadButton::DPadDown] {
                ui.tap(button);
            }
            assert_eq!((capturing(&ui), ui.focus()), (Some(device), cell), "a pad button is no key");
        }
        let start = ui.world().resource::<Time<Real>>().elapsed_secs();
        while ui.world().resource::<Time<Real>>().elapsed_secs() < start + sf_ui::CAPTURE_TIMEOUT + 0.1 {
            ui.frames(1);
        }
        assert_eq!(capturing(&ui), None, "{device}: the capture never ends");
        assert_eq!(ui.world().resource::<UiKeymap>().0.to_tables(), before, "{device}");
        let overlay = ui.world().get::<KeybindsParts>(root).unwrap().overlay();
        assert_eq!(ui.world().get::<Node>(overlay).unwrap().display, Display::None);
        assert_eq!(ui.focus(), cell, "{device}: back on the slot");
        ui.tap(GamepadButton::DPadDown);
        assert_ne!(ui.focus(), cell, "{device}: the pad moves again");
        ui.tap(GamepadButton::East);
        assert!(!ui.world().resource::<ScreenStackRes>().0.is_open("keybinds"), "{device}: Back closes");
    }
}

/// Every stock screen, opened from its made-up model: the D-pad moves the focus, A does something, B closes the screen or asks
/// the app to (two have no Back: their entries are the way out).
#[test]
fn every_stock_screen_opens_moves_confirms_and_closes_by_pad() {
    let target = |ui: &Ui| ui.world().resource::<ScreenStackRes>().0.input_target().map(|s| s.id.clone());
    let open_now = |open: &fn(&mut Ui)| {
        let mut ui = pad_ui();
        open(&mut ui);
        ui.frames(3);
        asked(&mut ui);
        ui
    };
    let mut still = Vec::new();
    for (name, back, open) in STOCK {
        let mut ui = open_now(open);
        let screen = target(&ui);
        assert!(screen.is_some(), "{name} did not open");
        let mut moved = false;
        for button in [GamepadButton::DPadDown, GamepadButton::DPadRight, GamepadButton::DPadUp, GamepadButton::DPadLeft] {
            let was = ui.focus();
            ui.tap(button);
            moved |= ui.focus() != was;
        }
        if !moved {
            still.push(*name);
        }
        asked(&mut ui);
        ui.tap(GamepadButton::South);
        // The lock's dial reports itself every frame; only a turn is an act.
        let did: Vec<String> = asked(&mut ui).into_iter().filter(|a| !a.contains("turn: false")).collect();
        assert!(!did.is_empty(), "{name}: A does nothing");

        let mut ui = open_now(open);
        ui.tap(GamepadButton::East);
        let said = asked(&mut ui);
        let leaves = |a: &String| ["Close", "Leave", "Goodbye"].iter().any(|w| a.contains(w));
        assert_eq!(target(&ui) != screen || said.iter().any(leaves), *back, "{name}: B: {said:?}");
    }
    // One thing to focus in the first two; the dial turns with the stick, the map moves under the cross.
    assert_eq!(still, ["level up", "sheet", "lock", "map"], "the D-pad moves nothing here");
}
