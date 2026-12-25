//! The window of rows (`sheet_screen.rs`): pad, keys and mouse move the focus, a row with a key can be chosen, the rows say
//! what the model says, long columns scroll.

use bevy::input::keyboard::Key;

use super::tests_chargen::key;
use super::*;
use crate::{DetailBlock, DetailLine, SheetField, SheetFieldPart, SheetTyped, SheetPart, SheetRow, SheetRowChosen, SheetScreen, SheetScreenModel, SheetScreenParts, SheetSectionView, SheetTone};

fn model() -> SheetScreenModel {
    let row = |i: usize| SheetRow { name: format!("Craft {i}"), value: i.to_string(), detail: format!("About craft {i}"), ..SheetRow::default() };
    let section = |title: &str, rows| SheetSectionView { title: title.into(), rows };
    SheetScreenModel {
        heading: "Ash".into(),
        about: "Of nowhere".into(),
        columns: vec![vec![section("Few", (0..2).map(row).collect())], vec![section("Many", (0..60).map(row).collect())]],
        ..SheetScreenModel::default()
    }
}

fn part(ui: &Ui, root: Entity, column: usize, row: usize) -> Entity {
    ui.world().get::<SheetScreenParts>(root).unwrap().row(SheetPart { column, row }).unwrap()
}

#[test]
fn the_pad_moves_the_focus_over_drawn_rows_and_the_focused_row_scrolls_into_view() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", SheetScreen::new(model()));
    let text = ui.text_of(root);
    for shown in ["Ash", "Of nowhere", "Few", "Many", "Craft 59", "About craft 0"] {
        assert!(text.contains(shown), "{shown}");
    }
    assert_eq!(ui.focus(), Some(part(&ui, root, 0, 0)));
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), Some(part(&ui, root, 0, 1)));
    ui.tap(GamepadButton::DPadRight);
    assert_eq!(ui.focus(), Some(part(&ui, root, 1, 1)));
    let last = part(&ui, root, 1, 59);
    let y = |ui: &Ui| ui.world().get::<UiGlobalTransform>(last).unwrap().translation.y;
    assert!(y(&ui) > TARGET.as_vec2().y, "sixty rows do not fit: {}", y(&ui));
    for _ in 0..58 {
        ui.tap(GamepadButton::DPadDown);
    }
    ui.frames(3);
    assert_eq!(ui.focus(), Some(last));
    assert!(y(&ui) > 0.0 && y(&ui) < TARGET.as_vec2().y, "the last row is in view: {}", y(&ui));
    assert!(ui.text_of(root).contains("About craft 59"));
}

#[test]
fn a_new_value_changes_the_row_in_place() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", SheetScreen::new(model()));
    let row = part(&ui, root, 0, 1);
    let mut next = model();
    next.columns[0][0].rows[1].value = "77".into();
    ui.world_mut().get_mut::<SheetScreen>(root).unwrap().model = next;
    ui.frames(2);
    assert_eq!(part(&ui, root, 0, 1), row, "the same entity");
    let value = ui.world().get::<SheetScreenParts>(root).unwrap().value(SheetPart { column: 0, row: 1 }).unwrap();
    assert_eq!(ui.text_of(value), "77");
}

/// [`model`] with keys on the first column's rows, the second of them quiet.
fn keyed() -> SheetScreenModel {
    let mut m = model();
    for (row, key) in m.columns[0][0].rows.iter_mut().zip(["ash", "salt"]) {
        row.key = key.into();
    }
    m.columns[0][0].rows[1].muted = true;
    m
}

/// Every choice since the last look.
#[derive(Resource, Default)]
struct Sent(Vec<SheetRowChosen>);

fn listening() -> Ui {
    Ui::with(|app| {
        app.init_resource::<Sent>().add_systems(Last, |mut m: MessageReader<SheetRowChosen>, mut sent: ResMut<Sent>| sent.0.extend(m.read().cloned()));
    })
}

fn chosen(ui: &mut Ui) -> Vec<String> {
    let sent = std::mem::take(&mut ui.world_mut().resource_mut::<Sent>().0);
    assert!(sent.iter().all(|m| m.screen.as_str() == "lockpick"));
    sent.into_iter().map(|m| m.key).collect()
}

#[test]
fn choosing_a_row_sends_its_key_and_a_row_without_one_sends_nothing() {
    let mut ui = listening();
    let root = ui.open("lockpick", SheetScreen::new(keyed()));
    ui.tap(GamepadButton::South);
    assert_eq!(chosen(&mut ui), ["ash"], "the pad's confirm");
    ui.tap(GamepadButton::DPadDown);
    tap_key(&mut ui, KeyCode::Enter);
    assert_eq!(chosen(&mut ui), ["salt"], "the keyboard's, on a quiet row: the app says why not");
    let first = part(&ui, root, 0, 0);
    ui.world_mut().trigger(Activate { entity: first });
    ui.frames(2);
    assert_eq!(chosen(&mut ui), ["ash"], "a click");
    assert_eq!(ui.focus(), Some(first));
    let plain = part(&ui, root, 1, 3);
    ui.world_mut().trigger(Activate { entity: plain });
    ui.frames(2);
    assert_eq!(chosen(&mut ui), [""; 0], "no key, nothing to choose");
    assert_eq!(ui.focus(), Some(plain), "it still takes the focus");
}

#[test]
fn hovering_a_row_focuses_it_and_shows_its_detail() {
    let mut ui = listening();
    let root = ui.open("lockpick", SheetScreen::new(keyed()));
    let row = part(&ui, root, 1, 2);
    hover(&mut ui, row);
    assert_eq!(ui.focus(), Some(row));
    assert!(ui.text_of(root).contains("About craft 2"));
    assert_eq!(chosen(&mut ui), [""; 0], "a look is no choice");
}

#[test]
fn a_row_that_scrolls_under_a_mouse_at_rest_does_not_take_the_focus() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", SheetScreen::new(keyed()));
    let at = pointer_hit(&mut ui).0;
    let mut mice = ui.world_mut().query::<(Entity, &bevy::picking::pointer::PointerId)>();
    let mouse = mice.iter(ui.world()).find(|(_, id)| id.is_mouse()).map(|(e, _)| e);
    let mouse = mouse.unwrap_or_else(|| ui.world_mut().spawn(bevy::picking::pointer::PointerId::Mouse).id());
    let place = |position| bevy::picking::pointer::PointerLocation::new(bevy::picking::pointer::Location { target: at.target.clone(), position });
    ui.world_mut().entity_mut(mouse).insert(place(at.position));
    ui.tap(GamepadButton::DPadDown);
    let (second, other) = (part(&ui, root, 0, 1), part(&ui, root, 1, 2));
    hover(&mut ui, other);
    assert_eq!(ui.focus(), Some(second), "the mouse has not moved since the press");
    ui.world_mut().entity_mut(mouse).insert(place(at.position + Vec2::X));
    ui.tap(GamepadButton::DPadUp);
    hover(&mut ui, other);
    assert_eq!(ui.focus(), Some(other), "it has now");
}

#[test]
fn the_chosen_row_is_marked_and_the_mark_moves_in_place() {
    let mut ui = Ui::new();
    let mut m = keyed();
    m.columns[0][0].rows[1].chosen = true;
    let mut screen = SheetScreen::new(m);
    screen.focus_key("nobody");
    assert_eq!(screen.focus(), SheetPart::default());
    screen.focus_key("salt");
    let root = ui.open("lockpick", screen);
    let rows = [part(&ui, root, 0, 0), part(&ui, root, 0, 1)];
    assert_eq!(ui.focus(), Some(rows[1]), "it opens on the chosen row");
    let marked = |ui: &Ui| {
        [0, 1].map(|row| {
            let mark = ui.world().get::<SheetScreenParts>(root).unwrap().mark(SheetPart { column: 0, row }).unwrap();
            let class = ui.class_of(rows[row]).split(' ').any(|c| c == "chosen");
            assert_eq!(class, *ui.world().get::<Visibility>(mark).unwrap() == Visibility::Inherited);
            class
        })
    };
    assert_eq!(marked(&ui), [false, true]);
    assert!(ui.class_of(rows[1]).contains("muted") && !ui.class_of(rows[0]).contains("muted"));
    let mut next = keyed();
    next.columns[0][0].rows[0].chosen = true;
    ui.world_mut().get_mut::<SheetScreen>(root).unwrap().model = next;
    ui.frames(2);
    assert_eq!(marked(&ui), [true, false]);
    assert_eq!([part(&ui, root, 0, 0), part(&ui, root, 0, 1)], rows, "the same entities");
    assert_eq!(ui.focus(), Some(rows[1]), "the focus stays");
}

#[test]
fn the_right_side_tells_of_the_focused_row_alone_and_a_changed_value_has_its_class() {
    let mut ui = Ui::new();
    let mut m = model();
    let rows = &mut m.columns[0][0].rows;
    rows[0].over = "Few".into();
    rows[0].detail = "First line\nSecond line".into();
    rows[0].blocks = vec![DetailBlock { title: "Parts".into(), lines: vec![DetailLine { name: "Without salt".into(), value: "31".into(), ..DetailLine::default() }] }];
    rows[1].tone = SheetTone::Worse;
    let root = ui.open("lockpick", SheetScreen::new(m));
    let parts = |ui: &Ui| ui.world().get::<SheetScreenParts>(root).unwrap().detail();
    let detail = parts(&ui);
    let text = ui.text_of(detail);
    for shown in ["Few", "Craft 0", "First line", "Second line", "Parts", "Without salt", "31"] {
        assert!(text.contains(shown), "{shown}: {text}");
    }
    let class = |ui: &Ui, row| ui.class_of(ui.world().get::<SheetScreenParts>(root).unwrap().value(SheetPart { column: 0, row }).unwrap());
    assert!(class(&ui, 1).split(' ').any(|c| c == "worse") && !class(&ui, 0).contains("worse"));
    ui.tap(GamepadButton::DPadDown);
    let text = ui.text_of(detail);
    assert!(text.contains("About craft 1") && !text.contains("Without salt"), "{text}");
}

#[derive(Resource, Default)]
struct Typed(Vec<String>);

fn type_in(ui: &mut Ui, text: &str) {
    for c in text.chars() {
        key(ui, KeyCode::F24, Key::Character(c.to_string().into()));
    }
}

#[test]
fn down_from_the_last_row_goes_to_the_field_and_enter_sends_what_it_says() {
    let mut ui = Ui::with(|app| {
        app.world_mut().spawn((Window::default(), bevy::window::PrimaryWindow));
        app.init_resource::<Typed>().add_systems(Last, |mut m: MessageReader<SheetTyped>, mut all: ResMut<Typed>| all.0.extend(m.read().map(|t| t.text.clone())));
    });
    let field = |value: &str| Some(SheetField { label: "Name of the ash".into(), button: "Sift".into(), value: value.into() });
    let root = ui.open("lockpick", SheetScreen::new(SheetScreenModel { field: field(""), ..keyed() }));
    assert!(ui.text_of(root).contains("Name of the ash") && ui.text_of(root).contains("Sift"));
    let [text, button] = [SheetFieldPart::Text, SheetFieldPart::Button].map(|p| ui.world().get::<SheetScreenParts>(root).unwrap().field(p));
    tap_key(&mut ui, KeyCode::ArrowDown);
    assert_eq!(ui.focus(), Some(part(&ui, root, 0, 1)));
    tap_key(&mut ui, KeyCode::ArrowDown);
    assert_eq!(ui.focus(), Some(text));
    tap_key(&mut ui, KeyCode::Enter);
    assert!(ui.world().resource::<Typed>().0.is_empty(), "nothing typed, nothing sent");
    type_in(&mut ui, "grey ");
    tap_key(&mut ui, KeyCode::Enter);
    ui.world_mut().trigger(Activate { entity: button });
    ui.frames(2);
    assert_eq!(ui.world().resource::<Typed>().0, ["grey", "grey"]);

    // The rows change under it: what is typed stays, until the app wants another text there.
    ui.world_mut().get_mut::<SheetScreen>(root).unwrap().model = SheetScreenModel { field: field(""), ..model() };
    ui.frames(2);
    type_in(&mut ui, "er");
    ui.world_mut().get_mut::<SheetScreen>(root).unwrap().model.field = field("white");
    ui.frames(2);
    tap_key(&mut ui, KeyCode::Enter);
    assert_eq!(ui.world().resource::<Typed>().0.last().unwrap(), "white");
    tap_key(&mut ui, KeyCode::ArrowUp);
    assert_eq!(ui.focus(), Some(part(&ui, root, 0, 1)));

    ui.world_mut().get_mut::<SheetScreen>(root).unwrap().model = SheetScreenModel { field: field("white"), ..SheetScreenModel::default() };
    ui.frames(2);
    assert_eq!(ui.focus(), Some(text), "without a row it begins there");
}
