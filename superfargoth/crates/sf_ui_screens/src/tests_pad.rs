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
            .add_systems(Last, (note::<RestScreenEvent>, note::<SaveLoadEvent>, note::<SweetSpotEvent>, note::<ServiceScreenEvent>))
            .add_systems(Last, (note::<ChargenWindowsEvent>, note::<ListRowChosen>));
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
        let leaves = |a: &String| ["Close", "Leave", "Goodbye", "intent: Back"].iter().any(|w| a.contains(w));
        assert_eq!(target(&ui) != screen || said.iter().any(leaves), *back, "{name}: B: {said:?}");
    }
    // One thing to focus in the first two; the dial turns with the stick, the map moves under the cross.
    assert_eq!(still, ["level up", "sheet", "lock", "map"], "the D-pad moves nothing here");
}

/// What a pad does without the cross: the part of a control's name, and the way. A new control that the cross cannot reach fails
/// [`every_control_in_view_is_reached_by_pad`] until it can be reached or its button stands here.
const OTHER_WAY: &[(&str, &str)] = &[
    ("sf-chargen-tab", "the shoulder buttons"),
    ("sf-options-tab", "the shoulder buttons"),
    ("sf-inventory-tab", "the shoulder buttons"),
    // For the mouse: on the row itself left and right do the same.
    ("sf-options-less", "left"),
    ("sf-options-more", "right"),
    ("sf-rest-step", "left and right"),
    ("sf-craft-step", "left and right"),
    ("sf-trade-offer", "a click of the right stick, then the cross"),
];

/// The controls in view that are not in `reached`, by name, without [`OTHER_WAY`].
fn unreached(ui: &mut Ui, reached: &std::collections::HashSet<Entity>) -> std::collections::BTreeMap<String, usize> {
    let world = ui.world_mut();
    let mut controls = world.query_filtered::<(Entity, &Name, &ComputedNode, &InheritedVisibility, Option<&InventoryCell>), (
        Or<(With<bevy_ui_widgets::Button>, With<sf_ui_bevy::UiFocusable>)>,
        Without<bevy::ui::InteractionDisabled>,
        Without<LegendKey>,
    )>();
    let mut left = std::collections::BTreeMap::<String, usize>::new();
    controls
        .iter(world)
        // A grid's last row may have places without an item.
        .filter(|(.., cell)| cell.is_none_or(|c| c.0.is_some()))
        .filter(|(e, _, node, seen, _)| !reached.contains(e) && seen.get() && node.size().min_element() > 0.0)
        .map(|(_, name, ..)| name.to_string())
        .filter(|name| !OTHER_WAY.iter().any(|(part, _)| name == part))
        .for_each(|name| *left.entry(name).or_default() += 1);
    left
}

/// Every control in view on every stock screen gets the focus from the cross and the shoulder buttons alone. Walks at random (seeded),
/// never presses A, and names what it did not reach.
#[test]
fn every_control_in_view_is_reached_by_pad() {
    const RUNS: usize = 60;
    // More rows than any made-up list has.
    const ROWS: usize = 60;
    let ways = [
        GamepadButton::DPadDown,
        GamepadButton::DPadRight,
        GamepadButton::DPadUp,
        GamepadButton::DPadLeft,
        GamepadButton::DPadDown,
        GamepadButton::DPadRight,
        GamepadButton::RightTrigger,
        GamepadButton::LeftTrigger,
    ];
    let walk = |(screen, _, open): &tests_legend::Stock| {
        let mut missed = Vec::new();
        let mut ui = pad_ui();
        open(&mut ui);
        ui.frames(3);
        let mut reached = std::collections::HashSet::new();
        let mut seed = 7_u32;
        for run in 0..RUNS {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            // First from page to page, then over all of the page it is on: what is in view at the end is compared.
            let ways = if run < RUNS / 3 { &ways[..] } else { &ways[..6] };
            let way = ways[(seed >> 16) as usize % ways.len()];
            // Several steps the same way, or a walk at random hardly leaves the place it starts at; one page at a time.
            let steps = if matches!(way, GamepadButton::RightTrigger | GamepadButton::LeftTrigger) { 1 } else { 1 + (seed >> 24) as usize % 9 };
            for _ in 0..steps {
                reached.extend(ui.focus());
                ui.tap(way);
            }
        }
        // Then every column of a long list from its top to its end.
        for column in 0..8 {
            for (way, steps) in [(GamepadButton::DPadUp, ROWS), (GamepadButton::DPadLeft, 8), (GamepadButton::DPadRight, column), (GamepadButton::DPadDown, ROWS)] {
                for _ in 0..steps {
                    ui.tap(way);
                    reached.extend(ui.focus());
                }
            }
        }
        let mut left = unreached(&mut ui, &reached);
        // Columns under a field that spans them: from the end up into each, and from there to its both ends.
        for (column, end) in (0..8).flat_map(|c| [(c, GamepadButton::DPadUp), (c, GamepadButton::DPadDown)]) {
            if left.is_empty() {
                break;
            }
            for (way, steps) in [(GamepadButton::DPadDown, ROWS), (GamepadButton::DPadLeft, 8), (GamepadButton::DPadUp, 1), (GamepadButton::DPadRight, column), (end, ROWS)] {
                for _ in 0..steps {
                    ui.tap(way);
                    reached.extend(ui.focus());
                }
            }
            left = unreached(&mut ui, &reached);
        }
        missed.extend(left.into_iter().map(|(name, count)| format!("{screen}: {name} ({count})")));
        missed
    };
    // The screens share nothing, so they walk beside each other.
    let missed: Vec<String> = std::thread::scope(|s| {
        let parts: Vec<_> = (0..4).map(|n| s.spawn(move || STOCK.iter().skip(n).step_by(4).flat_map(walk).collect::<Vec<_>>())).collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    });
    assert!(missed.is_empty(), "out of a pad's reach:\n{}", missed.join("\n"));
}
