//! The making screen (`craft_screen.rs`): every control by focus, a pad alone, typing in the name, the mouse, a notebook's
//! pages, no name row.

use bevy::input::keyboard::Key;
use bevy::picking::events::PointerPress;
use bevy::text::EditableText;
use bevy_ui_widgets::Activate;
use sf_ui_bevy::{UiAction, UiPart};

use super::tests_chargen::{key, typing_ui_with};
use super::*;
use crate::{CraftIntent, CraftItemView, CraftPageView, CraftPart, CraftScreen, CraftScreenEvent, CraftScreenModel, CraftScreenParts, CraftSlotView};

/// What the screen asked for, since the last look.
#[derive(Resource, Default)]
struct Got(Vec<CraftIntent>);

/// `items` carried, `used` of four places filled.
pub(super) fn model(items: &[u64], used: usize) -> CraftScreenModel {
    CraftScreenModel {
        items: items.iter().map(|k| CraftItemView { key: *k, name: format!("Thing {k}"), text: "Warm, ?".into(), matches: *k == 2, taste: false }).collect(),
        no_items: "Nothing left".into(),
        slots: (0..4).map(|n| CraftSlotView { text: format!("Place {n}"), filled: n < used }).collect(),
        result: vec!["Warm, 5 points".into()],
        name_label: "Name".into(),
        name: "Stew".into(),
        amount: "1 of 3".into(),
        more: true,
        note: "Say when".into(),
        make_label: "Make".into(),
        close_label: "Close".into(),
        ready: used > 1,
        ..CraftScreenModel::default()
    }
}

/// With pages under the items: the key, and whether everything on it is at hand.
fn with_pages(model: CraftScreenModel, pages: &[(u64, bool)]) -> CraftScreenModel {
    let page = |(key, ready): &(u64, bool)| CraftPageView { key: *key, name: format!("Page {key}"), text: "Thing 1, Thing 2".into(), ready: *ready };
    CraftScreenModel { pages_title: "Notebook".into(), pages: pages.iter().map(page).collect(), ..model }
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
    use CraftPart::{Amount, Close, Item, Less, Make, More, Name, Slot};
    let (mut ui, root) = craft_ui(model(&[7, 8], 2));
    let mut seen = vec![at(&ui, root)];
    let walk = [GamepadButton::DPadDown, GamepadButton::DPadRight, GamepadButton::DPadRight, GamepadButton::DPadLeft];
    for button in walk.into_iter().chain([GamepadButton::DPadUp; 6]) {
        ui.tap(button);
        seen.push(at(&ui, root));
    }
    assert_eq!(seen, [Item(7), Item(8), Make, Close, Make, Amount, Name, Slot(3), Slot(2), Slot(1), Slot(0)]);
    for part in [Item(7), Item(8), Slot(0), Slot(3), Name, Less, Amount, More, Make, Close] {
        let node = ui.world().get::<ComputedNode>(entity(&ui, root, part).unwrap()).unwrap();
        assert!(node.size().min_element() > 0.0, "{part:?} is on the screen");
    }
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(at(&ui, root), Item(8), "back where the list was left");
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
        (CraftPart::Close, Some(CraftIntent::Close), CraftPart::Close),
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
    let y = |part| ui.world().get::<UiGlobalTransform>(entity(&ui, root, part).unwrap()).unwrap().translation.y;
    assert!(y(CraftPart::Item(59)) > 0.0 && y(CraftPart::Item(59)) < y(CraftPart::Close), "{}", y(CraftPart::Item(59)));
    assert!(y(CraftPart::Close) < TARGET.as_vec2().y);
}

fn size(ui: &Ui, entity: Entity) -> Vec2 {
    ui.world().get::<ComputedNode>(entity).unwrap().size()
}

/// The scrolled box around an entry of the left column.
fn box_of(ui: &Ui, root: Entity, part: CraftPart) -> Entity {
    let up = |e| ui.world().get::<ChildOf>(e).unwrap().parent();
    // An item stands in a line of its own.
    let entry = entity(ui, root, part).unwrap();
    up(up(if matches!(part, CraftPart::Item(_)) { up(entry) } else { entry }))
}

/// The upper and the lower edge on the screen.
fn edges(ui: &Ui, entity: Entity) -> (f32, f32) {
    let (y, half) = (ui.world().get::<UiGlobalTransform>(entity).unwrap().translation.y, size(ui, entity).y / 2.0);
    (y - half, y + half)
}

fn part_named(ui: &mut Ui, name: &str) -> Vec<Entity> {
    let world = ui.world_mut();
    world.query::<(Entity, &UiPart)>().iter(world).filter(|(_, p)| p.0 == name).map(|(e, _)| e).collect()
}

#[test]
fn craft_the_pad_walks_items_then_pages_then_the_right_side() {
    use CraftPart::{Amount, Item, Make, Name, Page};
    use GamepadButton::{DPadDown as Down, DPadLeft as Left, DPadRight as Right, DPadUp as Up};
    // A page may have the key of an item.
    let (mut ui, root) = craft_ui(with_pages(model(&[7, 8], 2), &[(8, true), (9, false)]));
    let mut seen = vec![at(&ui, root)];
    for button in [Down, Down, Down, Down, Left, Right, Up, Up, Left, Up, Up, Right, Left, Up] {
        ui.tap(button);
        seen.push(at(&ui, root));
    }
    assert_eq!(seen, [Item(7), Item(8), Page(8), Page(9), Page(9), Page(9), Make, Amount, Name, Page(9), Page(8), Item(8), Name, Item(8), Item(7)]);
    for part in [Item(7), Item(8), Page(8), Page(9)] {
        assert!(size(&ui, entity(&ui, root, part).unwrap()).min_element() > 0.0, "{part:?} is on the screen");
    }
    let text = ui.text_of(root);
    assert!(text.contains("Notebook") && text.contains("Page 9\nThing 1, Thing 2"), "{text}");
    assert_eq!(got(&mut ui), []);
}

/// With a taste for the items `tasted`.
fn with_tastes(model: CraftScreenModel, tasted: &[u64]) -> CraftScreenModel {
    let items = model.items.iter().map(|i| CraftItemView { taste: tasted.contains(&i.key), ..i.clone() }).collect();
    CraftScreenModel { taste_label: "Taste".into(), items, ..model }
}

#[test]
fn craft_a_taste_is_reached_by_pad_keys_and_mouse() {
    use CraftPart::{Item, Make, Page, Taste};
    use GamepadButton::{DPadDown as Down, DPadLeft as Left, DPadRight as Right, DPadUp as Up};
    let (mut ui, root) = craft_ui(with_pages(with_tastes(model(&[1, 2, 3, 4], 2), &[1, 2, 4]), &[(1, true)]));
    let mut seen = Vec::new();
    for button in [Right, Down, Down, Down, Right, Up, Right, Right, Left, Down, Down] {
        ui.tap(button);
        seen.push(at(&ui, root));
    }
    assert_eq!(seen, [Taste(1), Taste(2), Item(3), Item(4), Taste(4), Item(3), Make, CraftPart::Close, Make, CraftPart::Close, CraftPart::Close]);
    ui.tap(Left);
    ui.tap(Left);
    assert_eq!(at(&ui, root), Item(3), "back where the list was left");
    ui.tap(Up);
    ui.tap(Right);
    assert_eq!((at(&ui, root), got(&mut ui)), (Taste(2), vec![]));
    ui.tap(GamepadButton::South);
    key(&mut ui, KeyCode::Enter, Key::Enter);
    assert_eq!(got(&mut ui), [CraftIntent::Taste(2), CraftIntent::Taste(2)]);
    // Its button beside the item: a click there is no click on the item.
    let (item, taste) = (entity(&ui, root, Item(1)).unwrap(), entity(&ui, root, Taste(1)).unwrap());
    let x = |e| ui.world().get::<UiGlobalTransform>(e).unwrap().translation.x;
    assert!(size(&ui, taste).min_element() > 0.0 && x(item) + size(&ui, item).x / 2.0 <= x(taste) - size(&ui, taste).x / 2.0);
    ui.world_mut().trigger(Activate { entity: taste });
    ui.frames(2);
    assert_eq!((got(&mut ui), at(&ui, root)), (vec![CraftIntent::Taste(1)], Taste(1)));
    // Down from the last one there is a page.
    for button in [Down, Down, Down, Right, Down] {
        ui.tap(button);
    }
    assert_eq!(at(&ui, root), Page(1));
}

#[test]
fn craft_the_focus_follows_a_taste_that_goes() {
    use CraftPart::{Item, Taste};
    let (mut ui, root) = craft_ui(with_tastes(model(&[1, 2], 0), &[1, 2]));
    ui.tap(GamepadButton::DPadRight);
    let button = entity(&ui, root, Taste(1)).unwrap();
    answer(&mut ui, root, with_tastes(CraftScreenModel { note: "Warm".into(), ..model(&[1, 2], 0) }, &[1, 2]));
    assert_eq!((at(&ui, root), entity(&ui, root, Taste(1))), (Taste(1), Some(button)), "there is more to learn");
    answer(&mut ui, root, with_tastes(model(&[1, 2], 0), &[2]));
    assert_eq!((at(&ui, root), entity(&ui, root, Taste(1))), (Item(1), None));
    assert!(ui.world().get_entity(button).is_err());
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(at(&ui, root), Taste(2));
    answer(&mut ui, root, with_tastes(model(&[1], 0), &[]));
    assert_eq!(at(&ui, root), Item(1), "the last piece went");
    assert_eq!(part_named(&mut ui, "sf-craft-taste"), []);
    assert_eq!(got(&mut ui), []);
}

#[test]
fn craft_a_page_asks_for_what_is_on_it_once_it_is_ready() {
    let (mut ui, root) = craft_ui(with_pages(model(&[1], 0), &[(5, true), (6, false)]));
    let confirms = |ui: &Ui| {
        let words = ui.world().get::<CraftScreen>(root).unwrap().legend(&ScreenLabels::default(), &LegendLabels::default());
        words.iter().any(|(action, _)| *action == UiAction::Confirm)
    };
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    assert_eq!((got(&mut ui), at(&ui, root)), (vec![CraftIntent::Page(5)], CraftPart::Page(5)));
    assert!(confirms(&ui));
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    let unready = entity(&ui, root, CraftPart::Page(6)).unwrap();
    ui.world_mut().trigger(Activate { entity: unready });
    ui.frames(2);
    assert_eq!((got(&mut ui), at(&ui, root)), (vec![], CraftPart::Page(6)), "not everything is at hand");
    assert!(!confirms(&ui), "the legend says so too");
    let disabled = |ui: &Ui, key| ui.world().get::<bevy::ui::InteractionDisabled>(entity(ui, root, CraftPart::Page(key)).unwrap()).is_some();
    assert_eq!((disabled(&ui, 5), disabled(&ui, 6)), (false, true));
    // The mouse: a press takes the focus, a click asks.
    let page = entity(&ui, root, CraftPart::Page(5)).unwrap();
    let (pointer, hit) = pointer_hit(&mut ui);
    ui.world_mut().trigger(PointerPress { entity: page, pointer, hit, button: PointerButton::Primary, count: 1 });
    ui.frames(2);
    assert_eq!((got(&mut ui), at(&ui, root)), (vec![], CraftPart::Page(5)));
    ui.world_mut().trigger(Activate { entity: page });
    ui.frames(2);
    assert_eq!(got(&mut ui), [CraftIntent::Page(5)]);
    answer(&mut ui, root, with_pages(model(&[1], 0), &[(5, false), (6, true)]));
    assert_eq!((disabled(&ui, 5), disabled(&ui, 6)), (true, false));
    key(&mut ui, KeyCode::ArrowDown, Key::ArrowDown);
    key(&mut ui, KeyCode::Enter, Key::Enter);
    assert_eq!((got(&mut ui), at(&ui, root)), (vec![CraftIntent::Page(6)], CraftPart::Page(6)), "the keyboard");
}

#[test]
fn craft_the_focus_settles_when_a_page_or_an_item_goes() {
    use CraftPart::{Item, Make, Page};
    let (mut ui, root) = craft_ui(with_pages(model(&[1, 2], 2), &[(5, true), (6, true), (7, true)]));
    let after = |ui: &mut Ui, items: &[u64], pages: &[(u64, bool)]| {
        answer(ui, root, with_pages(model(items, 2), pages));
        at(ui, root)
    };
    (0..3).for_each(|_| ui.tap(GamepadButton::DPadDown));
    assert_eq!(at(&ui, root), Page(6));
    assert_eq!(after(&mut ui, &[2], &[(5, true), (6, false), (7, true)]), Page(6), "an item went, the page stays");
    assert_eq!(after(&mut ui, &[2], &[(5, true), (7, true)]), Page(7), "the one now in its place");
    assert_eq!(after(&mut ui, &[2], &[(5, true)]), Page(5), "the last one");
    assert_eq!(after(&mut ui, &[1, 2], &[]), Item(2), "no page left: the item above");
    assert_eq!(after(&mut ui, &[1], &[(5, true)]), Item(1), "a gone item's neighbour is an item");
    assert_eq!(after(&mut ui, &[], &[(5, true), (6, true)]), Page(5), "no item left: the first page");
    // Left while the focus is on the right side.
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(after(&mut ui, &[1, 2, 3], &[(5, true), (8, true)]), Make);
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(at(&ui, root), Page(8), "the page now in its place, more items or not");
    assert_eq!(after(&mut ui, &[], &[]), Make);
}

#[test]
fn craft_without_pages_there_is_no_title_and_no_box() {
    let (mut ui, root) = craft_ui(CraftScreenModel { pages_title: "Notebook".into(), ..model(&[1], 0) });
    let (box_, titles) = (part_named(&mut ui, "sf-craft-pages")[0], part_named(&mut ui, "sf-craft-title"));
    let shown = |ui: &Ui| (size(ui, box_).y > 0.0, titles.iter().filter(|t| ui.world().get::<Text>(**t).unwrap().0 == "Notebook" && size(ui, **t).y > 0.0).count());
    let items = size(&ui, box_of(&ui, root, CraftPart::Item(1))).y;
    assert_eq!(shown(&ui), (false, 0));
    answer(&mut ui, root, with_pages(model(&[1], 0), &[(5, true)]));
    assert_eq!(shown(&ui), (true, 1));
    assert!(size(&ui, box_of(&ui, root, CraftPart::Item(1))).y < items);
    answer(&mut ui, root, with_pages(model(&[1], 0), &[]));
    assert_eq!(shown(&ui), (false, 0));
    assert!((size(&ui, box_of(&ui, root, CraftPart::Item(1))).y - items).abs() < 0.5, "the items have it all again");
}

#[test]
fn craft_without_a_name_label_there_is_no_name() {
    use CraftPart::{Amount, Item, Make, Name, Slot};
    let nameless = |used| CraftScreenModel { name_label: String::new(), ..model(&[1], used) };
    let (mut ui, root) = craft_ui(nameless(2));
    let field = entity(&ui, root, Name).unwrap();
    let row = ui.world().get::<ChildOf>(field).unwrap().parent();
    assert_eq!((size(&ui, field), size(&ui, row)), (Vec2::ZERO, Vec2::ZERO));
    let mut seen = Vec::new();
    for button in [GamepadButton::DPadRight, GamepadButton::DPadUp, GamepadButton::DPadUp, GamepadButton::DPadDown] {
        ui.tap(button);
        seen.push(at(&ui, root));
    }
    assert_eq!(seen, [Make, Amount, Slot(3), Amount]);
    let (pointer, hit) = pointer_hit(&mut ui);
    ui.world_mut().trigger(PointerPress { entity: field, pointer, hit, button: PointerButton::Primary, count: 1 });
    ui.world_mut().trigger(Activate { entity: field });
    ui.frames(2);
    assert_eq!(at(&ui, root), Amount, "it takes no focus");
    ui.world_mut().get_mut::<EditableText>(field).unwrap().editor_mut().set_text("Broth");
    key(&mut ui, KeyCode::KeyE, Key::Character("e".into()));
    assert_eq!(got(&mut ui), []);
    // With a label it is there, and without again the focus leaves it, also the one kept for coming back.
    answer(&mut ui, root, model(&[1], 2));
    assert!(size(&ui, field).min_element() > 0.0);
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(at(&ui, root), Name);
    answer(&mut ui, root, nameless(2));
    assert_eq!(at(&ui, root), Make);
    answer(&mut ui, root, model(&[1], 2));
    for button in [GamepadButton::DPadUp, GamepadButton::DPadUp, GamepadButton::DPadLeft] {
        ui.tap(button);
    }
    assert_eq!(at(&ui, root), Item(1));
    answer(&mut ui, root, nameless(2));
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(at(&ui, root), Make);
    assert_eq!(got(&mut ui), []);
}

#[test]
fn craft_long_items_and_pages_both_stay_inside_the_window() {
    use bevy::math::CompassOctant::{North, South};
    let (items, pages): (Vec<u64>, Vec<(u64, bool)>) = ((0..60).collect(), (0..60).map(|k| (k, k % 2 == 0)).collect());
    let (mut ui, root) = craft_ui(with_pages(model(&items, 2), &pages));
    let walk = |ui: &mut Ui, direction, steps| {
        (0..steps).for_each(|_| _ = ui.world_mut().get_mut::<CraftScreen>(root).unwrap().navigate(direction));
        ui.frames(4);
        let part = at(ui, root);
        let (entry, around) = (edges(ui, entity(ui, root, part).unwrap()), edges(ui, box_of(ui, root, part)));
        assert!(entry.0 >= around.0 - 1.0 && entry.1 <= around.1 + 1.0, "{part:?} {entry:?} in its box {around:?}");
        part
    };
    assert_eq!(walk(&mut ui, South, 59), CraftPart::Item(59));
    assert_eq!(walk(&mut ui, South, 60), CraftPart::Page(59));
    let (items, pages) = (edges(&ui, box_of(&ui, root, CraftPart::Item(0))), edges(&ui, box_of(&ui, root, CraftPart::Page(0))));
    let close = edges(&ui, entity(&ui, root, CraftPart::Close).unwrap());
    assert!(0.0 < items.0 && items.1 < pages.0 && pages.1 < close.0 && close.1 < TARGET.as_vec2().y, "{items:?} {pages:?} {close:?}");
    assert_eq!(walk(&mut ui, North, 59), CraftPart::Page(0));
    assert_eq!(walk(&mut ui, North, 60), CraftPart::Item(0));
}
