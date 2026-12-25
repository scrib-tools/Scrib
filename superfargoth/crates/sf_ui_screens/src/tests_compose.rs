//! The composing screen (`compose_screen.rs`): every control by focus, values by pad, slider and mouse, a question, Back, rows
//! that come and go.

use bevy::input::keyboard::Key;
use bevy::picking::events::PointerPress;
use bevy::text::EditableText;
use bevy_ui_widgets::{Activate, SliderValue, ValueChange};

use super::tests_chargen::{key, typing_ui_with};
use super::*;
use crate::{
    ComposeIntent, ComposeOption, ComposePart, ComposeQuestion, ComposeRow, ComposeScreen, ComposeScreenEvent, ComposeScreenModel, ComposeScreenParts,
    ComposeTotal, ComposeValue,
};
use GamepadButton::{DPadDown, DPadLeft, DPadRight, DPadUp, East, South};

/// What the screen asked for, since the last look.
#[derive(Resource, Default)]
struct Got(Vec<ComposeIntent>);

const SIDE: u64 = 0; // a choice
const HEAT: u64 = 1; // 1 to 3
const TIME: u64 = 2; // 0 to 60 by tens

fn option(key: u64, marked: bool) -> ComposeOption {
    ComposeOption { key, name: format!("Sort {key}"), marked, ..ComposeOption::default() }
}

fn rows(heat: u32) -> Vec<ComposeRow> {
    let number = |key, value, min, max, step| ComposeRow { key, label: format!("Row {key}"), text: format!("{value} of it"), value: ComposeValue::Number { value, min, max, step } };
    let side = ComposeRow { key: SIDE, label: "Side".into(), text: "Left".into(), value: ComposeValue::Choice { live: true } };
    vec![side, number(HEAT, heat, 1, 3, 1), number(TIME, 30, 0, 60, 10)]
}

/// Options 7 to 9, `entries` in, `open` with every row.
pub(super) fn model(entries: usize, open: Option<usize>) -> ComposeScreenModel {
    ComposeScreenModel {
        options_title: "What there is".into(),
        options: (7..10).map(|k| option(k, k == 8 && entries > 0)).collect(),
        no_options: "Nothing to choose".into(),
        entries: (0..entries).map(|n| format!("Part {n}")).collect(),
        no_entries: "Empty".into(),
        open,
        rows: if open.is_some() { rows(2) } else { vec![] },
        remove_label: "Out".into(),
        done_label: "Done".into(),
        totals: vec![ComposeTotal { label: "Price".into(), value: "12".into() }, ComposeTotal { label: "Weight".into(), value: "3".into() }],
        name: "Stew".into(),
        note: "Say when".into(),
        make_label: "Make".into(),
        close_label: "Close".into(),
        ready: entries > 0,
        ..ComposeScreenModel::default()
    }
}

pub(super) fn asking(entries: usize) -> ComposeScreenModel {
    let question = ComposeQuestion { title: "Which one?".into(), options: vec![option(0, false), option(1, false)], cancel_label: "Never mind".into() };
    ComposeScreenModel { question: Some(question), ..model(entries, None) }
}

fn compose_ui(model: ComposeScreenModel) -> (Ui, Entity) {
    let mut ui = typing_ui_with(|app| {
        app.init_resource::<Got>()
            .add_systems(Last, |mut events: MessageReader<ComposeScreenEvent>, mut got: ResMut<Got>| got.0.extend(events.read().map(|e| e.intent.clone())));
    });
    // The demo registry has no composing screen: any menu screen's id will do.
    let root = ui.open("lockpick", ComposeScreen::new(model));
    ui.frames(2);
    got(&mut ui);
    (ui, root)
}

fn got(ui: &mut Ui) -> Vec<ComposeIntent> {
    std::mem::take(&mut ui.world_mut().resource_mut::<Got>().0)
}

fn at(ui: &Ui, root: Entity) -> ComposePart {
    let part = ui.world().get::<ComposeScreen>(root).unwrap().focus().unwrap();
    assert_eq!(ui.focus(), entity(ui, root, part), "the UI's focus is there too");
    part
}

fn entity(ui: &Ui, root: Entity, part: ComposePart) -> Option<Entity> {
    ui.world().get::<ComposeScreenParts>(root).unwrap().entry(part)
}

fn answer(ui: &mut Ui, root: Entity, model: ComposeScreenModel) {
    ui.world_mut().get_mut::<ComposeScreen>(root).unwrap().model = model;
    ui.frames(2);
}

/// Taps and what each brought: where the focus went, or what was asked.
fn taps(ui: &mut Ui, root: Entity, buttons: &[GamepadButton]) -> Vec<ComposePart> {
    let walk = |b: &GamepadButton| {
        ui.tap(*b);
        at(ui, root)
    };
    buttons.iter().map(walk).collect()
}

#[test]
fn every_control_is_reached_by_focus() {
    use ComposePart::{Cancel, Done, Entry, Less, Make, More, Name, Option, Remove, Value};
    let (mut ui, root) = compose_ui(model(2, None));
    assert_eq!(at(&ui, root), Option(7));
    assert_eq!(taps(&mut ui, root, &[DPadDown, DPadDown, DPadDown, DPadRight, DPadRight, DPadRight]), [Option(8), Option(9), Option(9), Entry(0), Make, Make]);
    assert_eq!(taps(&mut ui, root, &[DPadUp, DPadUp, DPadLeft, DPadDown, DPadUp]), [Name, Name, Entry(0), Entry(1), Entry(0)]);
    ui.tap(South);
    assert_eq!(got(&mut ui), [ComposeIntent::Open(0)]);
    answer(&mut ui, root, model(2, Some(0)));
    assert_eq!(at(&ui, root), Value(SIDE), "the values are what the player came for");
    let down = taps(&mut ui, root, &[DPadDown; 8]);
    assert_eq!(down, [Value(HEAT), Value(TIME), Done, Remove, Entry(1), Entry(1), Entry(1), Entry(1)]);
    for part in down.into_iter().chain([Name, Make, Option(7), Entry(0), Value(SIDE), Less(SIDE), More(SIDE), Less(HEAT), More(HEAT)]) {
        let node = ui.world().get::<ComputedNode>(entity(&ui, root, part).unwrap()).unwrap();
        assert!(node.size().min_element() > 0.0, "{part:?} is on the screen");
    }
    assert_eq!(taps(&mut ui, root, &[DPadLeft]), [Option(9)], "back where the list was left");
    assert_eq!(taps(&mut ui, root, &[DPadRight, DPadUp, DPadRight, DPadLeft]), [Entry(1), Remove, Name, Remove], "the middle and the right side too");
    answer(&mut ui, root, asking(2));
    assert_eq!(taps(&mut ui, root, &[DPadDown, DPadDown, DPadRight, DPadLeft]), [ComposePart::Answer(1), Cancel, Entry(0), Cancel]);
    assert_eq!(got(&mut ui), []);
}

#[test]
fn left_and_right_change_a_value_within_its_limits() {
    let step = |row, by| ComposeIntent::Step { row, by };
    let (mut ui, root) = compose_ui(model(1, Some(0)));
    assert_eq!(at(&ui, root), ComposePart::Value(SIDE));
    taps(&mut ui, root, &[DPadRight, DPadLeft, South]);
    assert_eq!(got(&mut ui), [step(SIDE, 1), step(SIDE, -1), step(SIDE, 1)], "a choice goes round; confirm too");
    ui.tap(DPadDown);
    for (heat, wanted) in [(1, vec![step(HEAT, 1)]), (2, vec![step(HEAT, -1), step(HEAT, 1)]), (3, vec![step(HEAT, -1)])] {
        answer(&mut ui, root, ComposeScreenModel { rows: rows(heat), ..model(1, Some(0)) });
        assert_eq!(taps(&mut ui, root, &[DPadLeft, DPadRight, South]), [ComposePart::Value(HEAT); 3]);
        assert_eq!(got(&mut ui), wanted, "at {heat}");
        assert!(ui.text_of(root).contains(&format!("{heat} of it")));
        let disabled = |part| ui.world().get::<bevy::ui::InteractionDisabled>(entity(&ui, root, part).unwrap()).is_some();
        assert_eq!((disabled(ComposePart::Less(HEAT)), disabled(ComposePart::More(HEAT))), (heat == 1, heat == 3));
    }
    answer(&mut ui, root, model(1, Some(0)));
    ui.set_button(DPadRight, true);
    ui.frames(60);
    ui.set_button(DPadRight, false);
    let held = got(&mut ui);
    assert!(held.len() > 3 && held.iter().all(|i| *i == step(HEAT, 1)), "held, it goes on: {held:?}");
    // A choice of one.
    let only = ComposeRow { value: ComposeValue::Choice { live: false }, ..rows(2).remove(0) };
    answer(&mut ui, root, ComposeScreenModel { rows: vec![only], ..model(1, Some(0)) });
    assert_eq!(taps(&mut ui, root, &[DPadLeft, DPadRight, South]), [ComposePart::Value(SIDE); 3]);
    assert_eq!(got(&mut ui), []);
}

#[test]
fn a_slider_sets_a_value_on_its_steps() {
    let (mut ui, root) = compose_ui(model(1, Some(0)));
    let slider = |ui: &Ui, key| ui.world().get::<ComposeScreenParts>(root).unwrap().slider(key);
    assert_eq!(slider(&ui, SIDE), None);
    let source = slider(&ui, TIME).unwrap();
    for (value, wanted) in [(44.0_f32, Some(40)), (26.0, None), (-5.0, Some(0)), (99.0, Some(60))] {
        ui.world_mut().trigger(ValueChange { source, value, is_final: true });
        ui.frames(2);
        let wanted: Vec<_> = wanted.map(|value| ComposeIntent::Set { row: TIME, value }).into_iter().collect();
        assert_eq!((got(&mut ui), at(&ui, root)), (wanted, ComposePart::Value(TIME)), "{value}");
    }
    let mut next = model(1, Some(0));
    next.rows[2].value = ComposeValue::Number { value: 60, min: 0, max: 60, step: 10 };
    answer(&mut ui, root, next);
    assert_eq!(slider(&ui, TIME), Some(source), "the same one, so a drag goes on");
    assert_eq!(ui.world().get::<SliderValue>(source), Some(&SliderValue(60.0)));
}

#[test]
fn back_closes_the_values_before_the_screen() {
    let (mut ui, root) = compose_ui(ComposeScreenModel { question: asking(1).question, ..model(2, Some(1)) });
    ui.tap(East);
    assert_eq!(got(&mut ui), [ComposeIntent::Cancel]);
    answer(&mut ui, root, model(2, Some(1)));
    taps(&mut ui, root, &[DPadRight, DPadUp]);
    ui.tap(East);
    assert_eq!(got(&mut ui), [ComposeIntent::Done]);
    answer(&mut ui, root, model(2, None));
    ui.tap(East);
    assert_eq!(got(&mut ui), [ComposeIntent::Close]);
    assert!(ui.world().get_entity(root).is_ok(), "the app closes it");
}

#[test]
fn rows_that_do_not_apply_are_absent() {
    let (mut ui, root) = compose_ui(model(1, Some(0)));
    taps(&mut ui, root, &[DPadDown, DPadDown]);
    // The last row goes: the focus takes the one above, not the buttons or another entry.
    let without = |key: u64| {
        let mut m = model(1, Some(0));
        m.rows.retain(|r| r.key != key);
        m
    };
    answer(&mut ui, root, without(TIME));
    assert_eq!((entity(&ui, root, ComposePart::Value(TIME)), at(&ui, root)), (None, ComposePart::Value(HEAT)));
    assert!(!ui.text_of(root).contains("Row 2"));
    // One above it comes and goes: the focus stays with its row.
    answer(&mut ui, root, without(SIDE));
    assert_eq!(at(&ui, root), ComposePart::Value(HEAT));
    answer(&mut ui, root, model(1, Some(0)));
    assert_eq!(at(&ui, root), ComposePart::Value(HEAT));
    assert_eq!(taps(&mut ui, root, &[DPadUp, DPadDown, DPadDown]), [ComposePart::Value(SIDE), ComposePart::Value(HEAT), ComposePart::Value(TIME)]);
    answer(&mut ui, root, model(1, None));
    assert_eq!((entity(&ui, root, ComposePart::Value(HEAT)), entity(&ui, root, ComposePart::Done)), (None, None));
    assert_eq!(at(&ui, root), ComposePart::Entry(0), "back on what was open");
}

#[test]
fn a_question_takes_the_options_place() {
    let (mut ui, root) = compose_ui(model(0, None));
    assert!(ui.text_of(root).contains("Empty"));
    taps(&mut ui, root, &[DPadDown, South]);
    assert_eq!(got(&mut ui), [ComposeIntent::Add(8)]);
    answer(&mut ui, root, asking(0));
    assert_eq!((at(&ui, root), entity(&ui, root, ComposePart::Option(8))), (ComposePart::Answer(0), None));
    let text = ui.text_of(root);
    assert!(text.contains("Which one?") && !text.contains("What there is"), "{text}");
    taps(&mut ui, root, &[DPadDown, South, DPadDown, South]);
    assert_eq!(got(&mut ui), [ComposeIntent::Answer(1), ComposeIntent::Cancel]);
    answer(&mut ui, root, model(0, None));
    assert_eq!(at(&ui, root), ComposePart::Option(8), "called off: where it was asked");
    answer(&mut ui, root, asking(0));
    answer(&mut ui, root, model(1, Some(0)));
    assert_eq!(at(&ui, root), ComposePart::Value(SIDE), "answered: the new entry's values");
}

#[test]
fn an_entry_taken_out_leaves_the_focus_beside_it() {
    let (mut ui, root) = compose_ui(model(3, Some(1)));
    taps(&mut ui, root, &[DPadDown, DPadDown, DPadDown, DPadRight]);
    assert_eq!(at(&ui, root), ComposePart::Remove);
    ui.tap(South);
    assert_eq!(got(&mut ui), [ComposeIntent::Remove(1)]);
    answer(&mut ui, root, model(2, None));
    assert_eq!(at(&ui, root), ComposePart::Entry(1), "the one now at its place");
    ui.tap(South);
    answer(&mut ui, root, model(2, Some(1)));
    answer(&mut ui, root, model(1, None));
    assert_eq!(at(&ui, root), ComposePart::Entry(0), "the last one");
    answer(&mut ui, root, model(0, None));
    assert_eq!(at(&ui, root), ComposePart::Option(7));
}

#[test]
fn compose_with_the_mouse() {
    let (mut ui, root) = compose_ui(model(2, Some(0)));
    let name = entity(&ui, root, ComposePart::Name).unwrap();
    let (pointer, hit) = pointer_hit(&mut ui);
    ui.world_mut().trigger(PointerPress { entity: name, pointer, hit, button: PointerButton::Primary, count: 1 });
    ui.frames(2);
    assert_eq!(at(&ui, root), ComposePart::Name, "a click on the name stays there");
    let step = |row, by| Some(ComposeIntent::Step { row, by });
    let same = |part, intent| (part, intent, part);
    for (part, intent, focus) in [
        (ComposePart::More(HEAT), step(HEAT, 1), ComposePart::Value(HEAT)),
        (ComposePart::Less(HEAT), step(HEAT, -1), ComposePart::Value(HEAT)),
        (ComposePart::Less(SIDE), step(SIDE, -1), ComposePart::Value(SIDE)),
        same(ComposePart::Option(9), Some(ComposeIntent::Add(9))),
        same(ComposePart::Entry(1), Some(ComposeIntent::Open(1))),
        same(ComposePart::Entry(0), Some(ComposeIntent::Done)),
        same(ComposePart::Done, Some(ComposeIntent::Done)),
        same(ComposePart::Remove, Some(ComposeIntent::Remove(0))),
        same(ComposePart::Value(TIME), None),
        same(ComposePart::Make, Some(ComposeIntent::Make)),
    ] {
        let entity = entity(&ui, root, part).unwrap();
        ui.world_mut().trigger(Activate { entity });
        ui.frames(2);
        assert_eq!((got(&mut ui), at(&ui, root)), (intent.into_iter().collect(), focus), "{part:?}");
    }
}

#[test]
fn compose_the_name_takes_the_keys_and_make_waits_until_it_is_ready() {
    let (mut ui, root) = compose_ui(model(0, None));
    assert_eq!(taps(&mut ui, root, &[DPadRight, South, DPadUp]), [ComposePart::Make, ComposePart::Make, ComposePart::Name]);
    assert_eq!(got(&mut ui), [], "not ready");
    key(&mut ui, KeyCode::KeyE, Key::Character("e".into()));
    let typed = got(&mut ui);
    assert!(matches!(typed.last(), Some(ComposeIntent::Name(n)) if n.contains('e') && n.len() == 5), "{typed:?}");
    answer(&mut ui, root, ComposeScreenModel { name: "Broth".into(), ..model(1, None) });
    let field = entity(&ui, root, ComposePart::Name).unwrap();
    assert_eq!(ui.world().get::<EditableText>(field).unwrap().value().to_string(), "Broth");
    assert_eq!(got(&mut ui), [], "the app's name is not the player's");
    key(&mut ui, KeyCode::Enter, Key::Enter);
    assert_eq!(at(&ui, root), ComposePart::Make);
    key(&mut ui, KeyCode::Enter, Key::Enter);
    assert_eq!(got(&mut ui), [ComposeIntent::Make]);
}

/// Eight entries, the last one open, and thirty options: the focused one is in view, the buttons too.
#[test]
fn compose_long_lists_stay_inside_the_window() {
    let mut long = model(8, Some(7));
    long.options = (0..30).map(|k| option(k, false)).collect();
    let (mut ui, root) = compose_ui(long);
    let y = |ui: &Ui, part| ui.world().get::<UiGlobalTransform>(entity(ui, root, part).unwrap()).unwrap().translation.y;
    taps(&mut ui, root, &[DPadDown, DPadDown]);
    ui.frames(4);
    assert!(y(&ui, ComposePart::Value(TIME)) > 0.0 && y(&ui, ComposePart::Value(TIME)) < TARGET.as_vec2().y);
    taps(&mut ui, root, &[DPadDown, DPadLeft]);
    assert_eq!(at(&ui, root), ComposePart::Option(0));
    for _ in 0..29 {
        ui.world_mut().get_mut::<ComposeScreen>(root).unwrap().navigate(bevy::math::CompassOctant::South);
    }
    ui.frames(4);
    assert!(y(&ui, ComposePart::Option(29)) > 0.0 && y(&ui, ComposePart::Option(29)) < TARGET.as_vec2().y);
    assert!(y(&ui, ComposePart::Make) > 0.0 && y(&ui, ComposePart::Make) < TARGET.as_vec2().y);
}

/// Options under their headings; one that does not go in now stays in reach, says why, and asks for nothing.
#[test]
fn a_refused_option_says_why_and_is_not_added() {
    let sorted = |key, group: &str, refused: &str| ComposeOption { group: group.into(), refused: refused.into(), ..option(key, false) };
    let options = vec![sorted(7, "First", ""), sorted(8, "Second", "Not before the first"), sorted(9, "Second", "")];
    let (mut ui, root) = compose_ui(ComposeScreenModel { options, ..model(0, None) });
    let said = ui.text_of(root);
    assert_eq!((said.matches("First").count(), said.matches("Second").count()), (1, 1), "{said}");
    assert!(said.contains("Say when") && !said.contains("Not before"));
    assert_eq!(taps(&mut ui, root, &[DPadDown, South]), [ComposePart::Option(8); 2]);
    assert_eq!(got(&mut ui), []);
    ui.frames(1);
    let said = ui.text_of(root);
    assert!(said.contains("Not before the first") && !said.contains("Say when"), "{said}");
    taps(&mut ui, root, &[DPadDown, South]);
    assert_eq!(got(&mut ui), [ComposeIntent::Add(9)]);
    ui.frames(1);
    assert!(ui.text_of(root).contains("Say when"));
}
