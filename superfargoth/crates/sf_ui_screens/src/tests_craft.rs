//! The making screen (`craft_screen.rs`): every control by focus, a pad alone, typing in the name, the mouse.

use bevy::input::keyboard::Key;
use bevy::picking::events::{PointerOver, PointerPress};
use bevy::text::EditableText;
use bevy_ui_widgets::Activate;

use super::tests_chargen::{key, typing_ui_with};
use super::*;
use crate::{CraftIntent, CraftItemView, CraftPart, CraftScreen, CraftScreenEvent, CraftScreenModel, CraftScreenParts, CraftSlotView, ListDetail};

/// What the screen asked for, since the last look.
#[derive(Resource, Default)]
struct Got(Vec<CraftIntent>);

/// `items` carried, `used` of four places filled.
pub(super) fn model(items: &[u64], used: usize) -> CraftScreenModel {
    CraftScreenModel {
        items: items.iter().map(|k| CraftItemView { key: *k, name: format!("Thing {k}"), matches: false, ..CraftItemView::default() }).collect(),
        no_items: "Nothing left".into(),
        slots: (0..4).map(|n| CraftSlotView { text: format!("Place {n}"), filled: n < used, ..CraftSlotView::default() }).collect(),
        result: ListDetail { notes: vec!["Warm, 5 points".into()], ..ListDetail::default() },
        name: "Stew".into(),
        amount: "1 of 3".into(),
        more: true,
        note: "Say when".into(),
        make_label: "Make".into(),
        ready: used > 1,
        ..CraftScreenModel::default()
    }
}

fn craft_ui(model: CraftScreenModel) -> (Ui, Entity) {
    let mut ui = typing_ui_with(|app| {
        app.init_resource::<Got>()
            .add_systems(Last, |mut events: MessageReader<CraftScreenEvent>, mut got: ResMut<Got>| got.0.extend(events.read().map(|e| e.intent.clone())));
    });
    // The demo registry has no making screen: any menu screen's id will do.
    let root = ui.open("lockpick", CraftScreen::new(model));
    ui.frames(2);
    got(&mut ui);
    (ui, root)
}

fn got(ui: &mut Ui) -> Vec<CraftIntent> {
    std::mem::take(&mut ui.world_mut().resource_mut::<Got>().0)
}

fn at(ui: &Ui, root: Entity) -> CraftPart {
    let part = ui.world().get::<CraftScreen>(root).unwrap().focus().unwrap();
    assert_eq!(ui.focus(), entity(ui, root, part), "the UI's focus is there too");
    part
}

fn entity(ui: &Ui, root: Entity, part: CraftPart) -> Option<Entity> {
    ui.world().get::<CraftScreenParts>(root).unwrap().entry(part)
}

fn answer(ui: &mut Ui, root: Entity, model: CraftScreenModel) {
    ui.world_mut().get_mut::<CraftScreen>(root).unwrap().model = model;
    ui.frames(2);
}

#[test]
fn craft_every_control_is_reached_by_the_pad() {
    use CraftPart::{Amount, Item, Less, Make, More, Name, Slot};
    let (mut ui, root) = craft_ui(model(&[7, 8], 2));
    let mut seen = vec![at(&ui, root)];
    let walk = [GamepadButton::DPadDown, GamepadButton::DPadRight, GamepadButton::DPadRight, GamepadButton::DPadLeft];
    for button in walk.into_iter().chain([GamepadButton::DPadUp; 6]) {
        ui.tap(button);
        seen.push(at(&ui, root));
    }
    assert_eq!(seen, [Item(7), Item(8), Make, Make, Item(8), Item(7), Item(7), Item(7), Item(7), Item(7), Item(7)]);
    ui.tap(GamepadButton::DPadRight);
    seen.clear();
    for _ in 0..6 {
        ui.tap(GamepadButton::DPadUp);
        seen.push(at(&ui, root));
    }
    assert_eq!(seen, [Amount, Name, Slot(3), Slot(2), Slot(1), Slot(0)]);
    for part in [Item(7), Item(8), Slot(0), Slot(3), Name, Less, Amount, More, Make] {
        let node = ui.world().get::<ComputedNode>(entity(&ui, root, part).unwrap()).unwrap();
        assert!(node.size().min_element() > 0.0, "{part:?} is on the screen");
    }
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(at(&ui, root), Item(7), "back where the list was left");
    assert_eq!(got(&mut ui), []);
}

#[test]
fn craft_with_a_pad_alone() {
    let (mut ui, root) = craft_ui(model(&[1, 2, 3], 0));
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    assert_eq!(got(&mut ui), [CraftIntent::Add(2)]);
    answer(&mut ui, root, model(&[1, 3], 1));
    assert_eq!(at(&ui, root), CraftPart::Item(3), "the one now in its place");
    ui.tap(GamepadButton::South);
    assert_eq!(got(&mut ui), [CraftIntent::Add(3)]);
    answer(&mut ui, root, model(&[1], 1));
    assert_eq!(at(&ui, root), CraftPart::Item(1), "the last one");
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::South);
    assert_eq!(got(&mut ui), [], "not ready");
    answer(&mut ui, root, model(&[1], 2));
    ui.tap(GamepadButton::DPadUp);
    ui.tap(GamepadButton::DPadLeft);
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(got(&mut ui), [CraftIntent::More], "it cannot go down");
    ui.tap(GamepadButton::DPadUp);
    ui.tap(GamepadButton::South);
    assert_eq!(at(&ui, root), CraftPart::Make, "confirm on the name goes on");
    ui.tap(GamepadButton::South);
    assert_eq!(got(&mut ui), [CraftIntent::Make]);
    answer(&mut ui, root, model(&[], 1));
    assert_eq!((at(&ui, root), got(&mut ui)), (CraftPart::Make, vec![]));
    assert!(ui.text_of(root).contains("Nothing left"));
    for _ in 0..6 {
        ui.tap(GamepadButton::DPadUp);
    }
    ui.tap(GamepadButton::South);
    assert_eq!(got(&mut ui), [CraftIntent::Remove(0)]);
    ui.tap(GamepadButton::East);
    assert!(ui.world().get_entity(root).is_err(), "Back leaves");
}

#[test]
fn craft_the_name_takes_the_keys_and_follows_the_app() {
    let (mut ui, root) = craft_ui(model(&[1], 2));
    ui.tap(GamepadButton::DPadRight);
    ui.tap(GamepadButton::DPadUp);
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(at(&ui, root), CraftPart::Name);
    key(&mut ui, KeyCode::KeyE, Key::Character("e".into()));
    let typed = got(&mut ui);
    assert!(matches!(typed.last(), Some(CraftIntent::Name(n)) if n.contains('e') && n.len() == 5), "{typed:?}");
    answer(&mut ui, root, CraftScreenModel { name: "Broth".into(), ..model(&[1], 2) });
    let field = entity(&ui, root, CraftPart::Name).unwrap();
    assert_eq!(ui.world().get::<EditableText>(field).unwrap().value().to_string(), "Broth");
    assert_eq!(got(&mut ui), [], "the app's name is not the player's");
    key(&mut ui, KeyCode::Enter, Key::Enter);
    assert_eq!(at(&ui, root), CraftPart::Make);
}

#[test]
fn craft_with_the_mouse() {
    let (mut ui, root) = craft_ui(model(&[1, 2], 2));
    let name = entity(&ui, root, CraftPart::Name).unwrap();
    let (pointer, hit) = pointer_hit(&mut ui);
    ui.world_mut().trigger(PointerPress { entity: name, pointer, hit, button: PointerButton::Primary, count: 1 });
    ui.frames(2);
    assert_eq!(at(&ui, root), CraftPart::Name, "a click on the name stays there");
    for (part, intent, focus) in [
        (CraftPart::More, Some(CraftIntent::More), CraftPart::Amount),
        (CraftPart::Less, None, CraftPart::Amount),
        (CraftPart::Item(2), Some(CraftIntent::Add(2)), CraftPart::Item(2)),
        (CraftPart::Slot(1), Some(CraftIntent::Remove(1)), CraftPart::Slot(1)),
        (CraftPart::Slot(3), None, CraftPart::Slot(3)),
        (CraftPart::Make, Some(CraftIntent::Make), CraftPart::Make),
    ] {
        let entity = entity(&ui, root, part).unwrap();
        ui.world_mut().trigger(Activate { entity });
        ui.frames(2);
        assert_eq!((got(&mut ui), at(&ui, root)), (intent.into_iter().collect(), focus), "{part:?}");
    }
}

/// The confirm that opened the screen (Use in the bag) is still held when it comes up.
#[test]
fn craft_a_held_confirm_does_nothing_on_the_new_screen() {
    let (mut ui, first) = craft_ui(model(&[1], 0));
    ui.set_button(GamepadButton::South, true);
    ui.frames(2);
    assert_eq!(got(&mut ui), [CraftIntent::Add(1)]);
    ui.open("options", CraftScreen::new(model(&[1], 0)));
    ui.frames(60);
    assert_eq!(got(&mut ui), []);
    assert!(ui.world().get_entity(first).is_ok());
}

#[test]
fn craft_a_long_list_stays_inside_the_window() {
    let keys: Vec<u64> = (0..60).collect();
    let (mut ui, root) = craft_ui(model(&keys, 2));
    for _ in 0..59 {
        ui.world_mut().get_mut::<CraftScreen>(root).unwrap().navigate(bevy::math::CompassOctant::South);
    }
    ui.frames(4);
    let high = |part| ui.world().get::<ComputedNode>(entity(&ui, root, part).unwrap()).unwrap().size().y;
    assert!(high(CraftPart::Item(59)) < 60.0 && high(CraftPart::Slot(0)) < 60.0, "a short name takes one line: {}", high(CraftPart::Item(59)));
    let y = |part| ui.world().get::<UiGlobalTransform>(entity(&ui, root, part).unwrap()).unwrap().translation.y;
    assert!(y(CraftPart::Item(59)) > 0.0 && y(CraftPart::Item(59)) < TARGET.as_vec2().y, "{}", y(CraftPart::Item(59)));
    assert!(y(CraftPart::Make) < TARGET.as_vec2().y);
}

/// Large text in a small window: the amount and Make stay in sight, what is above them scrolls.
#[test]
fn craft_make_stays_in_sight_when_the_rest_does_not_fit() {
    let mut full = model(&[1, 2, 3], 2);
    full.result.notes = (0..40).map(|n| format!("Warm, {n} points")).collect();
    let (mut ui, root) = craft_ui(full);
    ui.frames(4);
    let lower = |part| {
        let entity = entity(&ui, root, part).unwrap();
        ui.world().get::<UiGlobalTransform>(entity).unwrap().translation.y + ui.world().get::<ComputedNode>(entity).unwrap().size().y / 2.0
    };
    assert!(lower(CraftPart::Amount) < lower(CraftPart::Make), "the amount is above Make");
    assert!(lower(CraftPart::Make) < TARGET.as_vec2().y, "{}", lower(CraftPart::Make));
    assert!(lower(CraftPart::Slot(0)) > 0.0, "the places are at the list's beginning");
}

/// Those that go with the choice stand first; the mouse shows what it is over, but leaves the name's field only by a click.
#[test]
fn craft_the_matching_ones_stand_first_and_the_mouse_shows_the_one_under_it() {
    let mut shown = model(&[1, 2, 3], 1);
    shown.items[2].matches = true;
    shown.matches_title = "Fits".into();
    let (mut ui, root) = craft_ui(shown);
    assert_eq!(at(&ui, root), CraftPart::Item(3));
    let over = |ui: &mut Ui, part| {
        let entity = entity(ui, root, part).unwrap();
        let (pointer, hit) = pointer_hit(ui);
        ui.world_mut().trigger(PointerOver { entity, pointer, hit });
        ui.frames(2);
    };
    over(&mut ui, CraftPart::Item(2));
    assert_eq!(at(&ui, root), CraftPart::Item(2));
    over(&mut ui, CraftPart::Slot(0));
    assert_eq!(at(&ui, root), CraftPart::Slot(0));
    ui.world_mut().get_mut::<CraftScreen>(root).unwrap().activate(CraftPart::Slot(3));
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(at(&ui, root), CraftPart::Name);
    over(&mut ui, CraftPart::Item(2));
    assert_eq!(at(&ui, root), CraftPart::Name, "one writes there");
    assert_eq!(got(&mut ui), [], "looking asks for nothing");
}

/// No amount yet: its line takes no room and no step; it comes with the amount.
#[test]
fn craft_without_an_amount_has_no_line_for_it() {
    let bare = |used| CraftScreenModel { amount: String::new(), ..model(&[1, 2], used) };
    let (mut ui, root) = craft_ui(bare(1));
    let tall = |ui: &Ui| ui.world().get::<ComputedNode>(entity(ui, root, CraftPart::Amount).unwrap()).unwrap().size().y;
    assert!(tall(&ui) <= 0.0);
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(at(&ui, root), CraftPart::Make);
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(at(&ui, root), CraftPart::Name, "past the amount");
    answer(&mut ui, root, model(&[1, 2], 2));
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(at(&ui, root), CraftPart::Amount);
    assert!(tall(&ui) > 0.0);
    answer(&mut ui, root, bare(1));
    assert_eq!(at(&ui, root), CraftPart::Make, "gone from under the focus");
}
