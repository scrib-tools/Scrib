//! The list and what is chosen in it (`list_screen.rs`): pad, keys and mouse move the focus, the right side follows it, a row with a key
//! can be chosen, a long list scrolls, nothing moves under the mouse.

use super::*;
use crate::{DetailBlock, DetailLine, ListDetail, ListGroup, ListRow, ListRowChosen, ListScreen, ListScreenModel, ListScreenParts};

pub(super) fn model(counts: &[usize]) -> ListScreenModel {
    let line = |i: usize| DetailLine { name: format!("Part of craft {i}"), value: "3".into(), about: "in the hands".into(), fraction: Some(0.5), ..DetailLine::default() };
    let detail = |i: usize| ListDetail { over: "Craft".into(), notes: vec![format!("Note {i}")], blocks: vec![DetailBlock { title: "Parts".into(), lines: vec![line(i)] }], ..ListDetail::default() };
    let mut next = 0;
    let mut row = || {
        next += 1;
        let i = next - 1;
        ListRow { key: if i == 1 { String::new() } else { format!("k{i}") }, name: format!("Craft {i}"), value: i.to_string(), detail: detail(i), ..ListRow::default() }
    };
    let groups = counts.iter().enumerate().map(|(i, n)| ListGroup { title: format!("Group {i}"), value_title: "Cost".into(), rows: (0..*n).map(|_| row()).collect() }).collect();
    ListScreenModel { title: "Ash".into(), groups, empty: "No craft at all".into(), ..ListScreenModel::default() }
}

#[derive(Resource, Default)]
struct Sent(Vec<ListRowChosen>);

fn listening() -> Ui {
    Ui::with(|app| {
        app.init_resource::<Sent>().add_systems(Last, |mut m: MessageReader<ListRowChosen>, mut sent: ResMut<Sent>| sent.0.extend(m.read().cloned()));
    })
}

fn chosen(ui: &mut Ui) -> Vec<String> {
    std::mem::take(&mut ui.world_mut().resource_mut::<Sent>().0).into_iter().map(|m| m.key).collect()
}

fn row(ui: &Ui, root: Entity, at: usize) -> Entity {
    ui.world().get::<ListScreenParts>(root).unwrap().row(at).unwrap()
}

fn detail(ui: &Ui, root: Entity) -> String {
    ui.text_of(ui.world().get::<ListScreenParts>(root).unwrap().detail())
}

#[test]
fn the_right_side_follows_the_focus_from_row_to_row_and_group_to_group() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", ListScreen::new(model(&[2, 0, 3])));
    assert_eq!(ui.focus(), Some(row(&ui, root, 0)));
    assert!(!ui.text_of(root).contains("Group 1"), "an empty group is not there");
    ui.tap(GamepadButton::DPadDown);
    ui.frames(1);
    let words = detail(&ui, root);
    assert!(["Craft 1", "Note 1", "Part of craft 1", "in the hands"].iter().all(|w| words.contains(w)) && !words.contains("Note 0"), "{words}");
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(ui.focus(), Some(row(&ui, root, 2)), "the next group");
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(ui.focus(), Some(row(&ui, root, 2)), "to its start");
    ui.tap(GamepadButton::DPadLeft);
    assert_eq!(ui.focus(), Some(row(&ui, root, 0)));
}

#[test]
fn a_row_with_a_remark_shows_it_at_the_right() {
    let mut ui = Ui::new();
    let mut model = model(&[2]);
    model.groups[0].rows[1].detail.aside = "Nothing comes of it.".into();
    let root = ui.open("lockpick", ListScreen::new(model));
    ui.tap(GamepadButton::DPadDown);
    ui.frames(1);
    assert!(detail(&ui, root).contains("Nothing comes of it."), "{}", detail(&ui, root));
}

#[test]
fn the_last_of_fifty_scrolls_into_view() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", ListScreen::new(model(&[5, 45])));
    let last = row(&ui, root, 49);
    let y = |ui: &Ui| ui.world().get::<UiGlobalTransform>(last).unwrap().translation.y;
    assert!(y(&ui) > TARGET.as_vec2().y);
    (0..49).for_each(|_| ui.tap(GamepadButton::DPadDown));
    ui.frames(3);
    assert_eq!(ui.focus(), Some(last));
    assert!(y(&ui) > 0.0 && y(&ui) < TARGET.as_vec2().y, "{}", y(&ui));
    assert!(detail(&ui, root).contains("Note 49"));
}

#[test]
fn choosing_sends_the_key_and_the_answer_changes_the_row_in_place() {
    let mut ui = listening();
    let root = ui.open("lockpick", ListScreen::new(model(&[3])));
    ui.tap(GamepadButton::South);
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::South);
    assert_eq!(chosen(&mut ui), ["k0"], "the second has no key");
    let button = row(&ui, root, 0);
    let mut next = model(&[3]);
    next.groups[0].rows[0].chosen = true;
    next.groups[0].rows[0].value = "77".into();
    ui.world_mut().get_mut::<ListScreen>(root).unwrap().model = next;
    ui.frames(2);
    assert_eq!(row(&ui, root, 0), button, "the same entity");
    assert!(ui.world().get::<sf_ui_css::UiClass>(button).unwrap().0.contains("selected"));
    assert!(ui.text_of(button).contains("77"));
}

#[test]
fn an_empty_list_says_so_and_back_closes_it() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", ListScreen::new(model(&[])));
    assert!(ui.text_of(root).contains("No craft at all"));
    assert_eq!(ui.focus(), None);
    // The first row that comes takes the focus, the last one that goes leaves it.
    ui.world_mut().get_mut::<ListScreen>(root).unwrap().model = model(&[1]);
    ui.frames(2);
    assert_eq!(ui.focus(), Some(row(&ui, root, 0)));
    assert!(!ui.text_of(root).contains("No craft at all"));
    ui.world_mut().get_mut::<ListScreen>(root).unwrap().model = model(&[]);
    ui.frames(2);
    assert_eq!(ui.focus(), None);
    ui.tap(GamepadButton::East);
    ui.frames(2);
    assert!(ui.world().get_entity(root).is_err());
}

#[test]
fn a_row_that_leaves_gives_its_place_to_the_next_and_its_words_at_the_right_too() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", ListScreen::new(model(&[3])));
    let mut next = model(&[3]);
    next.groups[0].rows.remove(0);
    ui.world_mut().get_mut::<ListScreen>(root).unwrap().model = next;
    ui.frames(2);
    assert_eq!(ui.focus(), Some(row(&ui, root, 0)));
    assert!(detail(&ui, root).contains("Note 1"));
}

#[test]
fn the_mouse_over_a_row_chooses_nothing_and_moves_nothing_and_a_click_does() {
    let mut ui = listening();
    let root = ui.open("lockpick", ListScreen::new(model(&[5])));
    let places = |ui: &Ui| (0..5).map(|i| { let e = row(ui, root, i); (ui.world().get::<UiGlobalTransform>(e).unwrap().translation, ui.world().get::<ComputedNode>(e).unwrap().size()) }).collect::<Vec<_>>();
    let before = places(&ui);
    let third = row(&ui, root, 2);
    hover(&mut ui, third);
    ui.frames(3);
    assert_eq!((ui.focus(), places(&ui)), (Some(third), before));
    assert!(detail(&ui, root).contains("Note 2") && chosen(&mut ui).is_empty());
    ui.world_mut().trigger(Activate { entity: third });
    ui.frames(2);
    assert_eq!(chosen(&mut ui), ["k2"]);
}
