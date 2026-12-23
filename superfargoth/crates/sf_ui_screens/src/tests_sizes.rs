//! No text is cut, spilled or off the screen at any text size a player can set, on every screen of this crate (`demo::sizes`), under a made-up
//! sheet of 20 px (the framework names no game's sheet). What is still wrong stands in [`KNOWN`], so the list shows the work left.

use std::path::Path;
use std::time::Duration;

use bevy::asset::io::AssetSourceBuilder;
use bevy::asset::io::memory::{Dir, MemoryAssetReader};
use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
use bevy::input::InputPlugin;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::text::{FontSize, TextPlugin};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::UiPlugin;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_ui_bevy::{SfUiPlugin, UiRegistryRes, UiScreenRoot, UiTextPlugin};
use sf_ui_css::{UiCssPlugin, UiCssSheets, UiCssSourcePlugin};

use crate::demo::DemoWorld;
use crate::demo::clip::{ClipKind, clip_faults, places};
use crate::demo::sizes::{self, Known, MENUS, SMALL, SizeCase, VIEWS, WINDOWS};
use crate::*;

const SCREEN: UVec2 = UVec2::new(1920, 1080);
const SHEET: &str = ":root { font-size: 20px; }";

/// The faults left: screen, node, the smallest text size (percent) it shows at.
const KNOWN: &[Known] = &[
    ("container", "sf-inventory-count", 75),
    ("container", "sf-inventory-name", 75),
    ("creation options", "sf-chargen-option", 75),
    ("creation text", "sf-chargen-input", 75),
    ("dialogue", "sf-dialogue-action", 75),
    ("hud edit", "sf-toast", 75),
    ("hud", "sf-toast", 75),
    ("inventory count", "sf-inventory-count", 75),
    ("inventory count", "sf-inventory-name", 75),
    ("inventory count", "sf-inventory-tab", 125),
    ("inventory", "sf-inventory-count", 75),
    ("inventory", "sf-inventory-name", 75),
    ("inventory", "sf-inventory-tab", 125),
    ("journal", "sf-journal-block", 125),
    ("journal", "sf-journal-filter", 75),
    ("journal", "sf-journal-row", 100),
    ("journal", "sf-journal-tab", 75),
    ("level up", "sf-level-up-confirm", 125),
    ("level up", "sf-level-up-note", 150),
    ("level up", "sf-level-up-row", 100),
    ("load", "sf-saveload-reason", 125),
    ("options", "sf-options-more", 125),
    ("options", "sf-options-pane-default", 100),
    ("options", "sf-options-pane-description", 125),
    ("rest", "sf-rest-entry", 125),
    ("rest", "sf-rest-hours", 150),
    ("rest", "sf-rest-note", 150),
    ("save", "sf-saveload-reason", 125),
    ("service list", "sf-service-price", 125),
    ("service list", "sf-service-reason", 150),
    ("sheet", "sf-sheet-detail", 100),
    ("trade", "sf-trade-header-count", 125),
    ("trade", "sf-trade-header-name", 125),
    ("trade", "sf-trade-header-price", 100),
    ("trade", "sf-trade-pane-title", 100),
    ("trade", "sf-trade-row-count", 125),
    ("trade", "sf-trade-row-name", 125),
    ("trade", "sf-trade-row-price", 100),
];

/// An app with every screen of the crate, the sheet read.
fn app() -> App {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("ui/plain/style.css"), SHEET);
    let mut app = App::new();
    app.add_plugins(UiCssSourcePlugin::new(AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: content.clone() }))))
        .add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }, TextPlugin))
        .add_plugins((InputPlugin, PickingPlugin, InteractionPlugin, UiPlugin, EnhancedInputPlugin))
        .init_resource::<ManualTextureViews>()
        .add_plugins((SfUiPlugin, UiTextPlugin, SfScreensPlugin, JournalUiPlugin::<DemoWorld>::default(), QuestLinePlugin, UiCssPlugin))
        .insert_resource(UiCssSheets { mods: vec![("plain".into(), "ui/plain/style.css".into())], ..default() })
        .insert_resource(UiRegistryRes(sizes::registry()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: SCREEN, scale_factor: 1.0 }), ..default() },
            viewport: Some(Viewport { physical_size: SCREEN, ..default() }),
            ..default()
        },
    ));
    app.finish();
    let probe = app.world_mut().spawn((UiScreenRoot("probe".into()), Node::default(), children![Text::new("probe")])).id();
    for _ in 0..1000 {
        app.update();
        let text = app.world().get::<Children>(probe).unwrap()[0];
        if app.world().get::<TextFont>(text).unwrap().font_size == FontSize::Px(20.0) {
            app.world_mut().despawn(probe);
            return app;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the sheet was never read");
}

fn check(cases: &[SizeCase]) {
    let wrong = sizes::check(cases, SCREEN.as_vec2(), KNOWN, app);
    assert!(wrong.is_empty(), "{} faults:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn the_windows_show_their_words_whole_at_every_text_size() {
    check(WINDOWS);
}

#[test]
fn the_full_views_show_their_words_whole_at_every_text_size() {
    check(VIEWS);
}

#[test]
fn the_menus_show_their_words_whole_at_every_text_size() {
    check(MENUS);
}

#[test]
fn the_small_windows_and_the_hud_show_their_words_whole_at_every_text_size() {
    check(SMALL);
}

/// The check itself: it sees a text cut by a box of 40 px, one hanging out of it, one in a box too narrow and one off the screen, and leaves
/// alone what is whole, what is hidden and what one can scroll to.
#[test]
fn the_check_reports_a_box_too_small_for_its_words() {
    let mut app = app();
    let case = |app: &mut App, name: &'static str, node: Node, text: Node| {
        app.world_mut().spawn((UiScreenRoot("made-up".into()), Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), align_items: AlignItems::Start, ..default() }))
            .with_child((Name::new(name), node, children![(Text::new("Two lines of words\nin a box of one"), text)]));
    };
    let low = || Node { height: px(40), flex_direction: FlexDirection::Row, align_items: AlignItems::Start, ..default() };
    case(&mut app, "cut", Node { overflow: Overflow::clip(), ..low() }, Node::default());
    case(&mut app, "hanging", low(), Node::default());
    case(&mut app, "narrow", Node { height: px(400), ..low() }, Node { width: px(20), ..default() });
    case(&mut app, "away", Node { position_type: PositionType::Absolute, left: px(1800), ..default() }, Node { width: px(200), ..default() });
    case(&mut app, "whole", Node { height: px(60), ..low() }, Node::default());
    case(&mut app, "scrolled", Node { overflow: Overflow::scroll(), ..low() }, Node::default());
    case(&mut app, "hidden", Node { display: Display::None, ..low() }, Node::default());
    (0..3).for_each(|_| app.update());
    let mut found: Vec<(String, ClipKind)> = clip_faults(app.world_mut(), SCREEN.as_vec2()).into_iter().map(|f| (f.node, f.kind)).collect();
    found.sort();
    let expected = [("away", ClipKind::OffScreen), ("cut", ClipKind::Clipped), ("hanging", ClipKind::Spilled), ("narrow", ClipKind::Squeezed)];
    assert_eq!(found, expected.map(|(n, k)| (n.to_owned(), k)));
}

/// Writes every node's place and size at 100 % into the folder `SIZES_PLACES`, one file per screen.
#[test]
#[ignore = "measurement: the screens at 100 %, to compare before and after a change of their boxes"]
fn the_places_at_full_size() {
    let folder = std::env::var("SIZES_PLACES").expect("SIZES_PLACES: the folder to write");
    for case in [WINDOWS, VIEWS, MENUS, SMALL].into_iter().flatten() {
        for long in [false, true] {
            let mut app = app();
            case.show(&mut app, long);
            (0..8).for_each(|_| app.update());
            let words = if long { "long" } else { "everyday" };
            std::fs::write(Path::new(&folder).join(format!("{} {words}.txt", case.name)), places(app.world_mut())).unwrap();
        }
    }
}
