//! The layouts of the talk screen: records, switched while one talks.

use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_ui::talk_layout::{TalkPart, talk_layouts};

use super::*;
use crate::talk_layout::{TalkBoxNode, TalkLayouts};

const FRAMEWORK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../base/framework/records/talk_layouts.ron");

/// The engine's layouts and `more`.
fn records(more: &str) -> RecordDb {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    for text in [std::fs::read_to_string(FRAMEWORK).unwrap(), format!("[{more}]")] {
        let outcome = apply_record_file(&mut db, source, &text, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    db
}

fn rect(ui: &Ui, e: Entity) -> Rect {
    let (node, at) = (ui.world().get::<ComputedNode>(e).unwrap(), ui.world().get::<UiGlobalTransform>(e).unwrap());
    Rect::from_center_size(at.translation, node.size())
}

fn boxes(ui: &mut Ui) -> Vec<Entity> {
    let world = ui.world_mut();
    world.query_filtered::<Entity, With<TalkBoxNode>>().iter(world).collect()
}

#[test]
fn the_engines_layouts_are_usable() {
    let (layouts, issues) = talk_layouts(&records(""));
    assert!(issues.is_empty(), "{issues:?}");
    assert!(layouts.contains_key(sf_rpg_ui::LAYOUT.default_value()), "the default is there");
}

/// The column: name, words, topics and goodbye below each other in one box, away from the person, all with room.
#[test]
fn the_column_leaves_the_person_free() {
    column_fits(Ui::new(), "the test's screen");
}

/// The same on the smallest and a 4K screen, up to the largest text and interface a player can set.
#[test]
fn the_column_fits_every_screen_and_text_size() {
    for size in [UVec2::new(1280, 720), UVec2::new(3840, 2160)] {
        for sizes in demo::sizes::SIZES {
            let mut ui = Ui::sized(size, |_| {});
            sizes.choose(&mut ui.app);
            column_fits(ui, &format!("{size}, {sizes:?}"));
        }
    }
}

fn column_fits(mut ui: Ui, on: &str) {
    ui.world_mut().resource_mut::<TalkLayouts>().set_records(&records(""));
    let root = open_dialogue(&mut ui);
    ui.frames(3);
    let [column] = boxes(&mut ui)[..] else { panic!("one box") };
    let (column, screen) = (rect(&ui, column), rect(&ui, root));
    assert!(column.min.x > screen.min.x + 0.5 * screen.width() && column.max.x < screen.max.x && column.max.y < screen.max.y, "{on}: {column:?} of {screen:?}");
    let mut below = column.min.y;
    for part in TalkPart::ALL {
        let at = rect(&ui, dialogue(&ui, root).1.placed(part));
        assert!(at.min.y >= below - 0.5 && at.height() > 20.0 && at.max.y <= column.max.y + 0.5, "{on}: {part:?}: {at:?} in {column:?}");
        assert!(at.min.x >= column.min.x && at.max.x <= column.max.x + 0.5, "{on}: {part:?}: {at:?} in {column:?}");
        below = at.max.y;
    }
}

/// A made-up layout from a file alone, picked while one talks: the same parts in its boxes, the focus where it was.
#[test]
fn one_more_layout_is_a_file_and_switches_an_open_talk() {
    let harbour = r#"define(kind: "ui.talk_layout", id: "harbour", value: (label: "At the quay", order: 90, person: 75, boxes: [
        (left: 0, top: 70, width: 60, height: 30, ground: Bare, parts: [Words]),
        (left: 5, top: 5, width: 30, height: 60, parts: [Goodbye, Name, Answers]),
    ])),"#;
    let mut ui = Ui::new();
    ui.world_mut().resource_mut::<TalkLayouts>().set_records(&records(harbour));
    let root = open_dialogue(&mut ui);
    ui.tap(GamepadButton::DPadDown);
    let parts = |ui: &Ui| TalkPart::ALL.map(|p| dialogue(ui, root).1.placed(p));
    let (before, focus) = (parts(&ui), ui.focus());
    assert!(ui.world().resource::<TalkLayouts>().person() < 0.0, "the person at the left");
    let mut tunables = ui.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
    let id = tunables.id("ui.dialogue.layout").expect("the screens register it");
    tunables.set_text(id, "harbour").unwrap();
    ui.frames(4);
    assert_eq!((parts(&ui), ui.focus()), (before, focus));
    assert!((ui.world().resource::<TalkLayouts>().person() - 0.5).abs() < 1e-6);
    assert_eq!(boxes(&mut ui).len(), 2, "the old box is gone");
    let [name, words, answers, goodbye] = before.map(|e| rect(&ui, e));
    assert!(goodbye.max.y <= name.min.y && name.max.y <= answers.min.y && answers.max.y <= words.min.y, "{goodbye:?} {name:?} {answers:?} {words:?}");
}
