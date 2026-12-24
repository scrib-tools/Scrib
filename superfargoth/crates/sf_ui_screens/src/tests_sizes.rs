//! No text is cut, spilled or off the screen at any text and interface size a player can set, on every screen of this crate (`demo::sizes`), under a made-up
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
use bevy::window::PrimaryWindow;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_tunables_bevy::{SetBy, Tunables, Value};
use sf_ui_bevy::{SfUiPlugin, UiPart, UiRegistryRes, UiScreenRoot, UiTextPlugin};
use sf_ui_css::{UiCssPlugin, UiCssSheets, UiCssSourcePlugin};

use crate::demo::DemoWorld;
use crate::demo::clip::{ClipKind, clip_faults, places};
use crate::demo::sizes::{self, Known, KnownResized, MENUS, SMALL, SizeCase, VIEWS, WINDOWS, Words::{Everyday, Long}};
use crate::*;

const SCREEN: UVec2 = UVec2::new(1920, 1080);
/// The smallest screen a window has to fit on.
const SMALLEST: UVec2 = UVec2::new(1280, 720);
const SHEET: &str = ":root { font-size: 20px; }";

/// The faults left: screen, node, the smallest text size (percent) it shows at, the words it shows in. A name in a cell of the item windows is a tag: the tooltip has it
/// whole. `SIZES_LIST=1` with `--nocapture` prints the list as it should stand.
const KNOWN: &[Known] = &[
    ("inventory count", "sf-inventory-name", 100, Everyday), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("inventory count", "sf-inventory-name", 75, Long), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("inventory", "sf-inventory-name", 100, Everyday), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("inventory", "sf-inventory-name", 75, Long), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("journal", "sf-journal-filter", 75, Long), // as the tabs
    ("journal", "sf-journal-tab", 75, Long), // the art gives the panel its width, and wrapping at 100 % and below moves the tabs
    ("sheet", "sf-sheet-detail", 100, Long), // Bevy measures a text that has a `min_height` as no higher than that, a box around it would do
];

/// The faults left on the smallest screen.
const KNOWN_SMALLEST: &[Known] = &[
    ("carry", "sf-carry-tab-word", 150, Everyday), // the tab is 4.6 % of the screen high, the sheet's 20 px are not
    ("carry", "sf-carry-tab-word", 150, Long), // the tab is 4.6 % of the screen high, the sheet's 20 px are not
    ("craft", "sf-craft-amount", 150, Long), // the right column is fuller than the window is high
    ("craft", "sf-craft-step", 150, Long), // the right column is fuller than the window is high
    ("craft", "sf-craft-text", 150, Long), // the right column is fuller than the window is high
    ("inventory count", "sf-inventory-name", 100, Everyday), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("inventory count", "sf-inventory-name", 75, Long), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("inventory", "sf-inventory-name", 100, Everyday), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("inventory", "sf-inventory-name", 75, Long), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("journal", "sf-journal-filter", 75, Long), // as the tabs
    ("journal", "sf-journal-row", 150, Long), // the wrapped tabs leave the list no room
    ("journal", "sf-journal-tab", 75, Long), // the art gives the panel its width, and wrapping at 100 % and below moves the tabs
    ("level up", "sf-level-up-confirm", 150, Long), // as the row
    ("level up", "sf-level-up-row", 150, Long), // the note leaves the list less than a line
    ("sheet", "sf-sheet-detail", 75, Long), // Bevy measures a text that has a `min_height` as no higher than that, a box around it would do
    ("wear", "sf-carry-money", 125, Everyday), // the footer is one line; wrapping it moves the Wear view at 100 %
    ("wear", "sf-carry-money", 125, Long), // the footer is one line; wrapping it moves the Wear view at 100 %
    ("wear", "sf-carry-weight", 150, Everyday), // as the money
    ("wear", "sf-carry-weight", 150, Long), // as the money
];

/// The faults left only at another interface size: screen, node, interface size, the smallest text size with it, words.
const RESIZED: &[KnownResized] = &[
    ("carry", "sf-carry-tab-word", 150, 150, Everyday), // vh screen: the tab is a share of the screen, its word is not
    ("carry", "sf-carry-tab-word", 150, 150, Long), // vh screen: the tab is a share of the screen, its word is not
    ("craft", "sf-craft-amount", 150, 150, Long), // the right column is fuller than the window is high
    ("craft", "sf-craft-step", 150, 150, Long), // the right column is fuller than the window is high
    ("craft", "sf-craft-text", 150, 150, Long), // the right column is fuller than the window is high
    ("journal", "sf-journal-block", 150, 150, Long), // the book beside its long tabs is larger than the screen
    ("journal", "sf-journal-row", 150, 150, Long), // the wrapped tabs leave the list no room
    ("journal", "sf-reader-prev", 150, 150, Long), // the panel is art of a fixed size
    ("level up", "sf-level-up-confirm", 150, 150, Long), // as the row
    ("level up", "sf-level-up-row", 150, 150, Long), // the note leaves the list less than a line
    ("wear", "sf-carry-money", 150, 150, Everyday), // vh screen: the footer is one line; wrapping it moves the Wear view at 100 %
    ("wear", "sf-carry-money", 150, 150, Long), // vh screen: the footer is one line; wrapping it moves the Wear view at 100 %
    ("wear", "sf-carry-weight", 150, 150, Everyday), // as the money
    ("wear", "sf-carry-weight", 150, 150, Long), // as the money
];

/// As above, on the smallest screen. A larger interface is 107 % at most there.
const RESIZED_SMALLEST: &[KnownResized] = &[
    ("compose", "sf-compose-title", 150, 150, Long), // a word of 30 letters, 4 px
    ("compose question", "sf-compose-title", 150, 150, Long), // a word of 30 letters, 4 px
    ("craft", "sf-craft-input", 150, 150, Long), // the right column is fuller than the window is high
    ("craft", "sf-craft-label", 150, 150, Long), // the right column is fuller than the window is high
    ("journal", "sf-journal-block", 150, 150, Long), // the book beside its long tabs is larger than the screen
    ("journal", "sf-reader-prev", 150, 150, Long), // the panel is art of a fixed size
    ("level up", "sf-level-up-note", 150, 100, Long), // the note leaves the list less than a line
    ("options", "sf-options-pane-description", 150, 100, Long), // the pane is lower on 675 px
];

/// An app with every screen of the crate on a `screen` of that size, the sheet read.
fn app(screen: UVec2) -> App {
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
        .insert_resource(crate::LegendShown(true))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: screen, scale_factor: 1.0 }), ..default() },
            viewport: Some(Viewport { physical_size: screen, ..default() }),
            ..default()
        },
    ));
    app.world_mut().spawn((Window { resolution: screen.into(), ..default() }, PrimaryWindow));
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
    check_on(SCREEN, (KNOWN, RESIZED), cases);
}

fn check_on(screen: UVec2, (known, resized): (&[Known], &[KnownResized]), cases: &[SizeCase]) {
    let wrong = sizes::check(cases, screen.as_vec2(), known, resized, || app(screen));
    assert!(wrong.is_empty(), "{} faults on {screen}:\n{}", wrong.len(), wrong.join("\n"));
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

#[test]
fn the_windows_show_their_words_whole_on_the_smallest_screen() {
    check_on(SMALLEST, (KNOWN_SMALLEST, RESIZED_SMALLEST), WINDOWS);
}

#[test]
fn the_full_views_show_their_words_whole_on_the_smallest_screen() {
    check_on(SMALLEST, (KNOWN_SMALLEST, RESIZED_SMALLEST), VIEWS);
}

#[test]
fn the_menus_show_their_words_whole_on_the_smallest_screen() {
    check_on(SMALLEST, (KNOWN_SMALLEST, RESIZED_SMALLEST), MENUS);
}

#[test]
fn the_small_windows_and_the_hud_show_their_words_whole_on_the_smallest_screen() {
    check_on(SMALLEST, (KNOWN_SMALLEST, RESIZED_SMALLEST), SMALL);
}

/// The controls of a row go below its label before the label has no room left: no name of an option stands letter under letter.
#[test]
fn an_option_keeps_its_name_whole_on_the_smallest_screen() {
    let case = MENUS.iter().find(|c| c.name == "options").unwrap();
    let mut app = app(SMALLEST);
    case.show(&mut app, false);
    let mut names = 0;
    for size in sizes::SIZES {
        size.choose(&mut app);
        (0..8).for_each(|_| app.update());
        let world = app.world_mut();
        let rows: Vec<Entity> = world.query::<(Entity, &UiPart)>().iter(world).filter(|(_, p)| p.0 == "sf-options-row").map(|(e, _)| e).collect();
        for row in rows {
            let text = world.get::<Children>(row).unwrap()[0];
            let words = world.get::<Text>(text).unwrap().0.split_whitespace().count();
            let lines = world.get::<bevy::text::ComputedTextBlock>(text).unwrap().buffer().lines().count();
            assert!(lines <= words, "{:?} takes {lines} lines", world.get::<Text>(text).unwrap().0);
            names += 1;
        }
    }
    assert!(names > 0);
}

/// The player's setting reaches Bevy's scale, as far as the window has room by its two limits, whatever its pixels per inch; it follows the window.
#[test]
fn the_interface_size_reaches_the_screen_as_far_as_the_window_has_room() {
    let mut app = app(SCREEN);
    let set = |app: &mut App, name: &str, value: f64| {
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id(name).unwrap();
        tunables.set_noted(id, Value::Float(value), SetBy::User, None).unwrap();
        app.update();
    };
    let window = |app: &mut App, size: UVec2, dpi: f32| {
        let mut windows = app.world_mut().query::<&mut Window>();
        let mut window = windows.single_mut(app.world_mut()).unwrap();
        window.resolution.set_scale_factor(dpi);
        window.resolution.set_physical_resolution(size.x, size.y);
        app.update();
    };
    let drawn = |app: &App, want: f32| {
        let is = app.world().resource::<UiScale>().0;
        assert!((is - want).abs() < 1e-6, "{is}, not {want}");
    };
    drawn(&app, 1.0);
    let written = app.world().resource_ref::<UiScale>().last_changed();
    (0..3).for_each(|_| app.update());
    assert_eq!(app.world().resource_ref::<UiScale>().last_changed(), written, "not written again");
    set(&mut app, "ui.size.interface", 1.5);
    drawn(&app, 1.5);
    window(&mut app, SMALLEST, 1.0);
    drawn(&app, 1280.0 / 1200.0);
    set(&mut app, "ui.size.min_width_px", 1000.0);
    drawn(&app, 720.0 / 640.0);
    set(&mut app, "ui.size.min_height_px", 600.0);
    drawn(&app, 1.2);
    window(&mut app, SCREEN, 1.0);
    drawn(&app, 1.5);
    // A larger window draws it larger, by its own pixels: a high density has done that already.
    set(&mut app, "ui.size.interface", 1.0);
    window(&mut app, UVec2::new(2560, 1440), 1.0);
    drawn(&app, 4.0 / 3.0);
    window(&mut app, UVec2::new(2560, 1440), 4.0 / 3.0);
    drawn(&app, 1.0);
    window(&mut app, SCREEN, 1.0);
    set(&mut app, "ui.size.interface", 1.5);
    window(&mut app, SMALLEST * 2, 2.0);
    drawn(&app, 1.2);
    // Minimised, then a window too small for the size of today.
    window(&mut app, UVec2::ZERO, 1.0);
    drawn(&app, 1.2);
    window(&mut app, UVec2::new(640, 480), 1.0);
    drawn(&app, 1.0);
    set(&mut app, "ui.size.interface", 0.75);
    drawn(&app, 0.75);
}

/// The check itself: it sees a text cut by a box of 40 px, one hanging out of it, one in a box too narrow and one off the screen, and leaves
/// alone what is whole, what is hidden and what one can scroll to.
#[test]
fn the_check_reports_a_box_too_small_for_its_words() {
    let mut app = app(SCREEN);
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
            let mut app = app(SCREEN);
            case.show(&mut app, long);
            (0..8).for_each(|_| app.update());
            let words = if long { "long" } else { "everyday" };
            std::fs::write(Path::new(&folder).join(format!("{} {words}.txt", case.name)), places(app.world_mut())).unwrap();
        }
    }
}

/// A row's name that fits stands on one line beside its value.
#[test]
fn the_words_of_a_row_take_the_room_there_is() {
    let mut app = app(SCREEN);
    let column = app.world_mut().spawn(Node { width: Val::Px(600.0), flex_direction: FlexDirection::Column, ..default() }).id();
    let colors = crate::widgets::ScreenColors::default();
    let made = crate::kit::row(&mut app.world_mut().commands(), column, "sf-row-test", "The chosen row", "12", &colors);
    app.world_mut().flush();
    (0..4).for_each(|_| app.update());
    let size = app.world().get::<ComputedNode>(made.label).unwrap().size();
    assert!(size.x > 400.0 && size.y < 40.0, "{size}");
}
