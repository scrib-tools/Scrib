//! The level-up screen (`level_up_screen.rs`): the right side tells of the row in focus, however it got there; what is picked is marked;
//! Confirm stays in sight; the picture is at most twice as large as it is.

use bevy::asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sf_ui_bevy::RichImages;

use super::*;
use crate::{LevelUpPart, LevelUpRow, LevelUpScreen, LevelUpScreenEvent, LevelUpScreenModel, LevelUpScreenParts, ListDetail};

fn model(count: usize) -> LevelUpScreenModel {
    let row = |i: usize| LevelUpRow {
        name: format!("Craft {i}"),
        value: format!("{i} → {}", i + 2),
        detail: ListDetail { notes: vec![format!("About craft {i}")], ..ListDetail::default() },
        pickable: i != 1,
    };
    LevelUpScreenModel { heading: "Rank 2".into(), note: "One left".into(), rows: (0..count).map(row).collect(), picks: 1, picture: None, confirm_label: "Done".into() }
}

fn parts(ui: &Ui, root: Entity) -> &LevelUpScreenParts {
    ui.world().get(root).unwrap()
}

fn entry(ui: &Ui, root: Entity, part: LevelUpPart) -> Entity {
    parts(ui, root).entry(part).unwrap()
}

/// What the right side says.
fn about(ui: &Ui, root: Entity) -> String {
    ui.text_of(parts(ui, root).detail())
}

#[test]
fn the_right_side_follows_the_mouse_and_the_keys() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", LevelUpScreen::new(model(4)));
    assert!(about(&ui, root).contains("About craft 0"), "{}", about(&ui, root));
    let row = entry(&ui, root, LevelUpPart::Row(2));
    hover(&mut ui, row);
    assert_eq!(ui.focus(), Some(row));
    let text = about(&ui, root);
    assert!(text.contains("Craft 2") && text.contains("About craft 2") && !text.contains("craft 0"), "{text}");
    assert!(ui.world().get::<LevelUpScreen>(root).unwrap().picked().is_empty(), "a look is no pick");
    ui.tap(GamepadButton::DPadDown);
    assert!(about(&ui, root).contains("About craft 3"));
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(ui.focus(), Some(entry(&ui, root, LevelUpPart::Confirm)));
    assert!(about(&ui, root).contains("About craft 3"), "on Confirm it still tells of the last row");
}

#[derive(Resource, Default)]
struct Sent(Vec<LevelUpScreenEvent>);

#[test]
fn a_picked_row_is_marked_and_confirm_sends_it() {
    let mut ui = Ui::with(|app| {
        app.init_resource::<Sent>().add_systems(Last, |mut m: MessageReader<LevelUpScreenEvent>, mut sent: ResMut<Sent>| sent.0.extend(m.read().cloned()));
    });
    let root = ui.open("lockpick", LevelUpScreen::new(model(4)));
    let marked = |ui: &Ui| -> Vec<bool> {
        (0..4)
            .map(|i| {
                let selected = ui.class_of(entry(ui, root, LevelUpPart::Row(i))).split(' ').any(|c| c == "selected");
                let mark = parts(ui, root).mark(i).unwrap();
                assert_eq!(selected, *ui.world().get::<Visibility>(mark).unwrap() == Visibility::Inherited, "{i}");
                selected
            })
            .collect()
    };
    let confirm = entry(&ui, root, LevelUpPart::Confirm);
    let off = |ui: &Ui, e: Entity| ui.world().get::<bevy_ui::InteractionDisabled>(e).is_some();
    assert_eq!(marked(&ui), [false; 4]);
    assert!(off(&ui, confirm) && off(&ui, entry(&ui, root, LevelUpPart::Row(1))));
    ui.tap(GamepadButton::South);
    assert_eq!(marked(&ui), [true, false, false, false]);
    assert!(!off(&ui, confirm));
    let third = entry(&ui, root, LevelUpPart::Row(2));
    ui.world_mut().trigger(Activate { entity: third });
    ui.frames(2);
    assert_eq!(marked(&ui), [false, false, true, false], "past the last pick a new one replaces the last");
    ui.world_mut().trigger(Activate { entity: confirm });
    ui.frames(2);
    assert_eq!(ui.world().resource::<Sent>().0, [LevelUpScreenEvent { screen: root, picks: vec![2] }]);
}

#[test]
fn confirm_stands_under_the_rows_and_stays_when_they_scroll() {
    for (count, scrolls) in [(3, false), (60, true)] {
        let mut ui = Ui::new();
        let root = ui.open("lockpick", LevelUpScreen::new(model(count)));
        ui.frames(2);
        let bounds = |ui: &Ui, e: Entity| {
            let half = ui.world().get::<ComputedNode>(e).unwrap().size().y / 2.0;
            let y = ui.world().get::<UiGlobalTransform>(e).unwrap().translation.y;
            (y - half, y + half)
        };
        let last = bounds(&ui, entry(&ui, root, LevelUpPart::Row(count - 1)));
        let confirm = bounds(&ui, entry(&ui, root, LevelUpPart::Confirm));
        assert!(confirm.1 < TARGET.as_vec2().y && confirm.1 > confirm.0, "{count}: in sight, {confirm:?}");
        assert_eq!(last.1 > confirm.0, scrolls, "{count}: {last:?}, {confirm:?}");
    }
}

#[test]
fn a_picture_is_drawn_at_most_twice_its_own_size_and_a_missing_one_takes_no_room() {
    let mut ui = Ui::new();
    if ui.world().get_resource::<RichImages>().is_none() {
        ui.world_mut().init_resource::<RichImages>();
    }
    let size = Extent3d { width: 40, height: 20, depth_or_array_layers: 1 };
    let image = Image::new_fill(size, TextureDimension::D2, &[255; 4], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::all());
    let image = ui.world_mut().resource_mut::<Assets<Image>>().add(image);
    ui.world_mut().resource_mut::<RichImages>().insert("there.png", image);
    let root = ui.open("lockpick", LevelUpScreen::new(LevelUpScreenModel { picture: Some("there.png".into()), ..model(3) }));
    ui.frames(3);
    let picture = parts(&ui, root).picture();
    let drawn = ui.world().get::<ComputedNode>(picture).unwrap().size();
    assert!((drawn - Vec2::new(80.0, 40.0)).length() < 1.0, "{drawn}");
    let mut ui = Ui::new();
    let root = ui.open("lockpick", LevelUpScreen::new(model(3)));
    assert_eq!(ui.world().get::<Node>(parts(&ui, root).picture()).unwrap().display, Display::None);
}
