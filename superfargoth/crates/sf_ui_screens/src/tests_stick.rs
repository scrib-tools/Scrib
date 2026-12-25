//! The right stick in menus: lists and texts scroll, the map pans, focus stays (`sf_ui_bevy::scroll`, `stick_scroll.rs`).

use std::sync::Arc;

use bevy::input::gamepad::GamepadAxis;
use bevy::ui::ScrollPosition;
use sf_map::{MapLayer, MapLayerId, MapParams, Rect2};
use sf_ui_bevy::{RichReader, UiScrollSpeed};

use super::*;
use crate::{MapScreen, SheetRow, SheetScreen, SheetScreenModel, SheetScreenParts, SheetSectionView, SheetPart};

/// Holds the right stick (up and right are positive) for `n` frames.
fn hold(ui: &mut Ui, stick: Vec2, n: usize) {
    let pad = ui.pad;
    let mut pad = ui.world_mut().get_mut::<Gamepad>(pad).unwrap();
    pad.analog_mut().set(GamepadAxis::RightStickX, stick.x);
    pad.analog_mut().set(GamepadAxis::RightStickY, stick.y);
    ui.frames(n);
}

/// Tilts it for `n` frames and lets go.
fn tilt(ui: &mut Ui, stick: Vec2, n: usize) {
    hold(ui, stick, n);
    hold(ui, Vec2::ZERO, 2);
}

fn long_sheet(ui: &mut Ui) -> (Entity, Entity) {
    let row = |i: usize| SheetRow { name: format!("Craft {i}"), ..SheetRow::default() };
    let columns = vec![vec![SheetSectionView { title: "Many".into(), rows: (0..80).map(row).collect() }]];
    let root = ui.open("lockpick", SheetScreen::new(SheetScreenModel { heading: "Ash".into(), about: String::new(), columns, ..SheetScreenModel::default() }));
    let mut at = ui.world().get::<SheetScreenParts>(root).unwrap().row(SheetPart { column: 0, row: 0 }).unwrap();
    while ui.world().get::<Node>(at).unwrap().overflow.y != OverflowAxis::Scroll {
        at = ui.world().get::<ChildOf>(at).unwrap().parent();
    }
    (root, at)
}

fn scroll_of(ui: &Ui, area: Entity) -> f32 {
    ui.world().get::<ScrollPosition>(area).unwrap().y
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn the_right_stick_scrolls_a_long_list() {
    let mut ui = Ui::new();
    let (_, list) = long_sheet(&mut ui);
    let focus = ui.focus();
    assert!(focus.is_some() && near(scroll_of(&ui, list), 0.0));
    tilt(&mut ui, Vec2::NEG_Y, 20);
    let down = scroll_of(&ui, list);
    assert!(down > 0.0, "down shows what is below");
    assert_eq!(ui.focus(), focus, "focus stays");
    ui.frames(20);
    assert!(near(scroll_of(&ui, list), down), "let go, it rests");
    tilt(&mut ui, Vec2::Y * 0.5, 10);
    let half = down - scroll_of(&ui, list);
    assert!(half > 0.0 && half < down * 0.4, "a light tilt is slower: {half} of {down}");
    tilt(&mut ui, Vec2::Y, 60);
    assert!(near(scroll_of(&ui, list), 0.0), "it stops at the top");
    tilt(&mut ui, Vec2::NEG_Y, 2000);
    let end = scroll_of(&ui, list);
    tilt(&mut ui, Vec2::Y, 10);
    assert!(scroll_of(&ui, list) < end, "and at the end: the way back starts at once");
    // The next step brings the list back to the focus.
    tilt(&mut ui, Vec2::NEG_Y, 200);
    ui.tap(GamepadButton::DPadDown);
    ui.frames(3);
    assert!(scroll_of(&ui, list) < 100.0);
}

#[test]
fn it_scrolls_while_the_game_is_paused() {
    let mut ui = Ui::new();
    let (_, list) = long_sheet(&mut ui);
    ui.world_mut().resource_mut::<Time<Virtual>>().pause();
    tilt(&mut ui, Vec2::NEG_Y, 20);
    assert!(scroll_of(&ui, list) > 0.0);
}

#[test]
fn the_stick_speed_is_the_games() {
    let moved = |speed: f32| {
        let mut ui = Ui::new();
        ui.world_mut().insert_resource(UiScrollSpeed(speed));
        let (_, list) = long_sheet(&mut ui);
        hold(&mut ui, Vec2::NEG_Y, 10);
        scroll_of(&ui, list)
    };
    let (slow, fast) = (moved(0.5), moved(1.5));
    assert!((fast / slow - 3.0).abs() < 0.05, "{slow} {fast}");
}

/// Held, the list glides, slower than a pixel a frame too; let go, it goes on to the next whole row.
#[test]
fn a_list_glides_while_the_stick_is_held_and_rests_at_a_row() {
    let mut ui = Ui::new();
    ui.world_mut().insert_resource(UiScrollSpeed(0.03));
    let (root, list) = long_sheet(&mut ui);
    let mut reached = 0.0;
    for _ in 0..90 {
        hold(&mut ui, Vec2::NEG_Y, 1);
        let at = scroll_of(&ui, list);
        assert!(at >= reached && at - reached < 1.0, "no hop: {reached} {at}");
        reached = at;
    }
    assert!(reached > 30.0, "into the heading, past the room above it: {reached}");
    hold(&mut ui, Vec2::ZERO, 6);
    let top = |e: Entity| ui.world().get::<UiGlobalTransform>(e).unwrap().translation.y - ui.world().get::<ComputedNode>(e).unwrap().size().y / 2.0;
    let edge = top(list);
    let row = |ui: &Ui, i: usize| ui.world().get::<SheetScreenParts>(root).unwrap().row(SheetPart { column: 0, row: i }).unwrap();
    assert!(scroll_of(&ui, list) > reached && (0..80).any(|i| (top(row(&ui, i)) - edge).abs() < 1.5), "{reached} {}", scroll_of(&ui, list));
}

#[test]
fn a_screen_under_a_dialog_does_not_scroll() {
    let mut ui = Ui::with(|app| {
        app.insert_resource(UiRegistryRes(registry_with_modal()));
    });
    let (_, list) = long_sheet(&mut ui);
    ui.open("confirm", Node::default());
    tilt(&mut ui, Vec2::NEG_Y, 20);
    assert!(near(scroll_of(&ui, list), 0.0));
}

/// The dialogue's text takes no focus, so it is what the stick moves, whatever list has the focus.
#[test]
fn the_dialogue_text_scrolls_with_the_topics_focused() {
    let mut ui = Ui::new();
    let root = open_dialogue(&mut ui);
    let log = dialogue(&ui, root).1.log();
    // Long enough to overflow: one topic, asked again and again.
    let harbor = dialogue(&ui, root).1.topic(&"harbor".into()).unwrap();
    for _ in 0..24 {
        ui.world_mut().trigger(Activate { entity: harbor });
        ui.frames(2);
    }
    ui.frames(4);
    let laid_out = ui.world().get::<ComputedNode>(log).unwrap();
    assert!(laid_out.content_size().y > laid_out.size().y, "a long talk: {} of {}", laid_out.content_size().y, laid_out.size().y);
    let end = scroll_of(&ui, log);
    tilt(&mut ui, Vec2::Y, 15);
    assert!(scroll_of(&ui, log) < end, "back up from {end}");
}

#[test]
fn a_letter_scrolls_by_stick() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", Node { width: Val::Px(500.0), height: Val::Px(300.0), ..default() });
    let mut doc = sf_ui::RichDoc::default();
    for i in 0..60 {
        let mut line = sf_ui::Paragraph::new(sf_ui::Align::Start);
        line.push_text(&format!("Line {i} of a long letter."), &sf_ui::RunStyle::default());
        doc.push(sf_ui::Block::Paragraph(line));
    }
    ui.world_mut().spawn((RichReader::scroll(Arc::new(doc)), ChildOf(root)));
    ui.frames(6);
    let mut found = ui.world_mut().query::<(Entity, &Node)>();
    let viewport = found.iter(ui.world()).find(|(_, n)| n.overflow.y == OverflowAxis::Scroll).unwrap().0;
    assert!(near(scroll_of(&ui, viewport), 0.0));
    tilt(&mut ui, Vec2::NEG_Y, 20);
    assert!(scroll_of(&ui, viewport) > 0.0);
}

#[test]
fn the_bag_scrolls_and_the_map_pans() {
    let mut ui = Ui::new();
    let bag = open_carry(&mut ui, 1000);
    tilt(&mut ui, Vec2::NEG_Y, 20);
    let screen = ui.world().get::<InventoryScreen>(bag).unwrap();
    assert!(screen.grid.scroll() > 0.0);
    ui.tap(GamepadButton::East);

    let id = MapLayerId::new("land");
    let bounds_m = Rect2::new(Vec2::splat(-2048.0), Vec2::splat(2048.0));
    let layer = MapLayer { id, bounds_m, reveal_cell_m: None, m_per_px: 1.0, style: sf_records::RecordId::new("plain") };
    let map = ui.open("lockpick", MapScreen::new(layer, MapParams::default()));
    let centre = |ui: &Ui| ui.world().get::<MapScreen>(map).unwrap().view().centre;
    // The map's metres: x east, y north or south as its marks say; compare with a step of the pad's cross.
    let start = centre(&ui);
    ui.tap(GamepadButton::DPadRight);
    let east = centre(&ui) - start;
    ui.tap(GamepadButton::DPadLeft);
    ui.tap(GamepadButton::DPadUp);
    let north = centre(&ui) - start;
    ui.tap(GamepadButton::DPadDown);
    let from = centre(&ui);
    tilt(&mut ui, Vec2::ONE, 1);
    let one = centre(&ui) - from;
    assert!(one.dot(east) > 0.0 && one.dot(north) > 0.0, "up and right looks north east: {one}");
    assert!(one.length() < east.length() * 0.5, "a frame is a small part of a step");
}
