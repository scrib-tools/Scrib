//! Every stock screen under the shipped sheets: no text is cut at any text and interface size a player can set (`sf_ui_screens::demo::sizes`), on a full HD
//! screen and on the smallest one. The screens hold the framework's made-up things; the sheets, the font and the theme records are the game's.

use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
use bevy::prelude::*;
use bevy::text::{FontSize, FontSource};
use bevy::time::TimeUpdateStrategy;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_tunables::SetBy;
use sf_tunables_bevy::TunablesPlugin;
use sf_ui_bevy::{SfUiPlugin, UiScreenRoot, UiSettings, UiTextPlugin};
use sf_ui_css::UiCssReport;
use sf_ui_screens::demo::DemoWorld;
use sf_ui_screens::demo::clip::{places, shown_texts};
use sf_ui_screens::demo::sizes::{self, Known, KnownResized, MENUS, SMALL, SizeCase, VIEWS, WINDOWS, Words::{Everyday, Long}};
use sf_ui_screens::{JournalUiPlugin, QuestLinePlugin, SfScreensPlugin};

use super::mod_tests::set;
use super::*;

const FULL_HD: UVec2 = UVec2::new(1920, 1080);
const SMALLEST: UVec2 = UVec2::new(1280, 720);

/// The faults left on a full HD screen, under either sheet: screen, node, the smallest text size (percent) it shows at, the words it shows in. `SIZES_LIST=1` with
/// `--nocapture` prints a list as it should stand.
const KNOWN: &[Known] = &[
    ("compose", "sf-compose-step", 75, Everyday), // a framed button is 136 px at least, the row shrinks with the text
    ("compose", "sf-compose-step", 75, Long), // a framed button is 136 px at least, the row shrinks with the text
    ("container", "sf-inventory-name", 75, Long), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("inventory count", "sf-inventory-name", 75, Long), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("inventory count", "sf-inventory-split-cancel", 75, Everyday), // four framed buttons of 136 px in a window of 280 px; smaller or wrapped ones move at 100 %
    ("inventory count", "sf-inventory-split-cancel", 75, Long), // four framed buttons of 136 px in a window of 280 px; smaller or wrapped ones move at 100 %
    ("inventory", "sf-inventory-name", 75, Long), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("journal", "sf-journal-filter", 75, Long), // as the tabs
    ("journal", "sf-journal-page-number", 150, Long), // long words on both sides; one line of 48 px on the page
    ("journal", "sf-journal-tab", 75, Long), // the art gives the panel its width, and wrapping at 100 % and below moves the tabs
    ("journal", "sf-reader-next", 150, Long), // as the page number
    ("journal", "sf-reader-prev", 150, Long), // as the page number
    ("main menu classic", "sf-main-menu-version", 75, Long), // its box is 280x50 as in OpenMW, a higher one moves the text at 100 %
    ("main menu modern", "sf-main-menu-detail", 150, Long), // six long entries with their second lines are higher than the screen; a list that scrolls did not mend it
    ("main menu modern", "sf-main-menu-entry", 150, Long), // as the line above
    ("main menu modern", "sf-main-menu-title", 125, Long), // pushed out by the entries below it
    ("sheet", "sf-sheet-detail", 125, Long), // Bevy measures a text that has a `min_height` as no higher than that, a box around it would do
];

/// The faults left on the smallest screen.
const KNOWN_SMALLEST: &[Known] = &[
    ("compose", "sf-compose-step", 75, Everyday), // a framed button is 136 px at least, the row shrinks with the text
    ("compose", "sf-compose-step", 75, Long), // a framed button is 136 px at least, the row shrinks with the text
    ("container", "sf-inventory-name", 75, Long), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("inventory count", "sf-inventory-name", 75, Long), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("inventory count", "sf-inventory-split-cancel", 75, Everyday), // four framed buttons of 136 px in a window of 280 px; smaller or wrapped ones move at 100 %
    ("inventory count", "sf-inventory-split-cancel", 75, Long), // four framed buttons of 136 px in a window of 280 px; smaller or wrapped ones move at 100 %
    ("inventory", "sf-inventory-name", 75, Long), // a name in a cell is a tag, the tooltip has it whole; a larger cell is another picture at 100 %
    ("journal", "sf-journal-filter", 75, Long), // as the tabs
    ("journal", "sf-journal-page-number", 150, Long), // long words on both sides; one line of 48 px on the page
    ("journal", "sf-journal-tab", 75, Long), // the art gives the panel its width, and wrapping at 100 % and below moves the tabs
    ("journal", "sf-reader-next", 150, Long), // as the page number
    ("journal", "sf-reader-prev", 150, Long), // as the page number
    ("main menu classic", "sf-main-menu-title", 150, Long), // pushed out by the entries below it
    ("main menu classic", "sf-main-menu-version", 75, Long), // its box is 280x50 as in OpenMW, a higher one moves the text at 100 %
    ("main menu modern", "sf-main-menu-detail", 150, Long), // six long entries with their second lines are higher than the screen; a list that scrolls did not mend it
    ("main menu modern", "sf-main-menu-entry", 150, Long), // as the line above
    ("main menu modern", "sf-main-menu-title", 125, Long), // pushed out by the entries below it
    ("sheet", "sf-sheet-detail", 100, Long), // Bevy measures a text that has a `min_height` as no higher than that, a box around it would do
];

/// The faults left only at another interface size: screen, node, interface size, the smallest text size with it, words.
const RESIZED: &[KnownResized] = &[
    ("carry", "sf-carry-facts", 150, 150, Everyday), // vh screen: its box is a share of the screen, the words are not
    ("carry", "sf-carry-facts", 150, 150, Long), // vh screen: its box is a share of the screen, the words are not
    ("carry", "sf-carry-tab-word", 150, 150, Everyday), // vh screen: the tab is a share of the screen, its word is not
    ("carry", "sf-carry-tab-word", 150, 150, Long), // vh screen: the tab is a share of the screen, its word is not
    ("journal", "sf-journal-block", 150, 150, Everyday), // the page is art of a fixed size
    ("journal", "sf-journal-block", 150, 150, Long), // the page is art of a fixed size
    ("main menu classic", "sf-main-menu-title", 150, 150, Long), // pushed out by the entries below it
    ("main menu modern", "sf-main-menu-detail", 150, 100, Long), // vh screen: six long entries are higher than the screen
    ("main menu modern", "sf-main-menu-entry", 150, 100, Long), // as the line above
    ("main menu modern", "sf-main-menu-title", 150, 100, Long), // pushed out by the entries below it
    ("sheet", "sf-sheet-detail", 150, 100, Long), // Bevy measures a text that has a `min_height` as no higher than that
    ("wear", "sf-carry-money", 150, 150, Everyday), // vh screen: the footer is one line; wrapping it moves the Wear view at 100 %
    ("wear", "sf-carry-money", 150, 150, Long), // vh screen: the footer is one line; wrapping it moves the Wear view at 100 %
    ("wear", "sf-carry-weight", 150, 150, Everyday), // as the money
    ("wear", "sf-carry-weight", 150, 150, Long), // as the money
];

/// As above, on the smallest screen. A larger interface is 107 % at most there.
const RESIZED_SMALLEST: &[KnownResized] = &[
    ("craft", "sf-craft-text", 150, 150, Long), // the right column is fuller than the window is high
    ("hud edit", "sf-hud-edit-button", 150, 100, Everyday), // the buttons take a second line on 1200 px; whole at 100 %
    ("hud edit", "sf-hud-edit-button", 150, 100, Long), // the buttons take a second line on 1200 px; whole at 100 %
    ("main menu classic", "sf-main-menu-entry", 150, 150, Long), // long entries on 1200x675 px; whole at 100 %
    ("options", "sf-options-more", 150, 100, Everyday), // the arrow after a value hangs out of its row; whole at 100 %
    ("options", "sf-options-more", 150, 100, Long), // the arrow after a value hangs out of its row; whole at 100 %
];

static RECORDS: LazyLock<RecordDb> = LazyLock::new(mw_mods::base_record_db);

/// The game's own files as the game mounts them, without an install.
static FILES: LazyLock<Arc<Vfs>> = LazyLock::new(|| {
    let base = sf_vfs::DirSource::scan("game", mw_base::GAME.dir().expect("the game's base folder")).expect("the base folder is read");
    Arc::new(Vfs::builder().mount(source(None)).mount(base).build())
});

/// An app with every stock screen under `theme`, its sheet and its font read.
fn app(theme: &str, screen: UVec2) -> App {
    let mut app = App::new();
    add_source(&mut app, FILES.clone());
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }, bevy::text::TextPlugin))
        .add_plugins((bevy::input::InputPlugin, PickingPlugin, InteractionPlugin, bevy::ui::UiPlugin))
        .init_resource::<ManualTextureViews>()
        .add_plugins((EnhancedInputPlugin, TunablesPlugin, SfUiPlugin, UiTextPlugin, SfScreensPlugin))
        .add_plugins((JournalUiPlugin::<DemoWorld>::default(), QuestLinePlugin))
        .insert_resource(UiRegistryRes(sizes::registry()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
    add(&mut app, &RECORDS);
    set(&mut app, theme, SetBy::Mod);
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: screen, scale_factor: 1.0 }), ..default() },
            viewport: Some(Viewport { physical_size: screen, ..default() }),
            ..default()
        },
    ));
    app.world_mut().spawn((Window { resolution: screen.into(), ..default() }, bevy::window::PrimaryWindow));
    app.finish();
    // The same words in the sheet's letters and in the engine's: as wide as each other until the font is read.
    let words = || Text::new("The hive stands where the morning sun finds it");
    let probe = app.world_mut().spawn((UiScreenRoot("probe".into()), Node { position_type: PositionType::Absolute, ..default() }, children![words()])).id();
    let plain = app.world_mut().spawn((words(), TextFont::from_font_size(20.0), Node { position_type: PositionType::Absolute, ..default() })).id();
    for _ in 0..2000 {
        app.update();
        let world = app.world();
        let text = world.get::<Children>(probe).unwrap()[0];
        let font = world.get::<TextFont>(text).unwrap();
        let width = |e| world.get::<ComputedNode>(e).unwrap().size().x;
        let drawn = width(text) > 0.0 && (width(text) - width(plain)).abs() > 1.0;
        if drawn && font.font_size == FontSize::Px(20.0) && font.font != FontSource::default() && world.get::<TextColor>(text).unwrap().0 == normal(theme) {
            app.world_mut().despawn(probe);
            app.world_mut().despawn(plain);
            return app;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the sheet of {theme} was never read: {:?}", app.world().resource::<UiCssReport>().issues);
}

/// `--mw-normal` of a sheet: which of the two is on.
fn normal(theme: &str) -> Color {
    let sheet = if theme == "quiet" { mw_base::GAME.text("ui/themes/quiet/theme.css") } else { tokens(None) };
    let line = sheet.lines().find_map(|l| l.trim_start().strip_prefix("--mw-normal: rgb(")).expect("the token");
    let rgb: Vec<u8> = line.trim_end_matches(");").split(',').map(|n| n.trim().parse().expect("a number")).collect();
    Color::srgb_u8(rgb[0], rgb[1], rgb[2])
}

fn check(theme: &str, screen: UVec2, cases: &[SizeCase]) {
    let (known, resized) = if screen == FULL_HD { (KNOWN, RESIZED) } else { (KNOWN_SMALLEST, RESIZED_SMALLEST) };
    let wrong = sizes::check(cases, screen.as_vec2(), known, resized, || app(theme, screen));
    assert!(wrong.is_empty(), "{theme} on {screen}: {} faults:\n{}", wrong.len(), wrong.join("\n"));
}

/// One test per sheet, screen and table, so they run side by side.
macro_rules! whole_at_every_text_size {
    ($($name:ident: $theme:literal, $screen:ident, $cases:ident;)*) => {
        $(#[test]
        fn $name() {
            check($theme, $screen, $cases);
        })*
    };
}

whole_at_every_text_size! {
    morrowind_windows: "morrowind", FULL_HD, WINDOWS;
    morrowind_views: "morrowind", FULL_HD, VIEWS;
    morrowind_menus: "morrowind", FULL_HD, MENUS;
    morrowind_small: "morrowind", FULL_HD, SMALL;
    quiet_windows: "quiet", FULL_HD, WINDOWS;
    quiet_views: "quiet", FULL_HD, VIEWS;
    quiet_menus: "quiet", FULL_HD, MENUS;
    quiet_small: "quiet", FULL_HD, SMALL;
    morrowind_windows_on_the_smallest: "morrowind", SMALLEST, WINDOWS;
    morrowind_views_on_the_smallest: "morrowind", SMALLEST, VIEWS;
    morrowind_menus_on_the_smallest: "morrowind", SMALLEST, MENUS;
    morrowind_small_on_the_smallest: "morrowind", SMALLEST, SMALL;
    quiet_windows_on_the_smallest: "quiet", SMALLEST, WINDOWS;
    quiet_views_on_the_smallest: "quiet", SMALLEST, VIEWS;
    quiet_menus_on_the_smallest: "quiet", SMALLEST, MENUS;
    quiet_small_on_the_smallest: "quiet", SMALLEST, SMALL;
}

/// The check's app is the shipped look: every text of a stock screen is in the sheet's font, the theme is the one asked for, and the player's
/// size reaches the drawn letters.
#[test]
fn the_screens_of_the_check_wear_the_shipped_sheet() {
    for theme in ["morrowind", "quiet"] {
        let mut app = app(theme, FULL_HD);
        let journal = WINDOWS.iter().find(|c| c.name == "journal").unwrap();
        journal.show(&mut app, false);
        assert_eq!(app.world().resource::<UiSettings>().theme.as_str(), theme);
        app.world_mut().resource_mut::<UiSettings>().text_scale = 1.5;
        (0..8).for_each(|_| app.update());
        assert!(app.world().resource::<UiSettings>().text_scale > 1.4, "nothing takes the size back");
        let mut texts = app.world_mut().query_filtered::<&TextFont, With<Text>>();
        let fonts: Vec<&TextFont> = texts.iter(app.world()).collect();
        assert!(fonts.len() > 10, "{}", fonts.len());
        assert!(fonts.iter().all(|f| f.font != FontSource::default() && f.font_size == FontSize::Px(30.0)), "{theme}");
        let issues = &app.world().resource::<UiCssReport>().issues;
        assert!(issues.is_empty(), "{issues:?}");
    }
}

/// The Classic menu's entries keep each word on one line at every size; the check above does not see a word that is broken inside.
#[test]
fn a_classic_menu_entry_breaks_no_word() {
    for theme in ["morrowind", "quiet"] {
        let mut app = app(theme, SMALLEST);
        MENUS.iter().find(|c| c.name == "main menu classic").unwrap().show(&mut app, false);
        for size in sizes::SIZES {
            size.choose(&mut app);
            let shown = shown_texts(app.world_mut());
            let texts: Vec<_> = shown.iter().filter_map(|e| Some((app.world().get::<Text>(*e)?, app.world().get::<bevy::text::ComputedTextBlock>(*e)?))).collect();
            assert!(texts.iter().any(|(text, _)| text.0 == "Continue"));
            for (text, block) in texts {
                let ends: Vec<usize> = block.buffer().lines().map(|l| l.text_range().end).filter(|end| *end < text.0.len()).collect();
                assert!(ends.iter().all(|end| text.0[..*end].ends_with(char::is_whitespace)), "{theme}, {:?}: {:?} broken at {ends:?}", size, text.0);
            }
        }
    }
}

/// Writes every node's place and size at 100 % into the folder `SIZES_PLACES`, one file per sheet, screen and words.
#[test]
#[ignore = "measurement: the screens at 100 % under the shipped sheets, to compare before and after a change of their boxes"]
fn the_places_at_full_size() {
    let folder = std::env::var("SIZES_PLACES").expect("SIZES_PLACES: the folder to write");
    for theme in ["morrowind", "quiet"] {
        for case in [WINDOWS, VIEWS, MENUS, SMALL].into_iter().flatten() {
            for (long, words) in [(false, "everyday"), (true, "long")] {
                let mut app = app(theme, FULL_HD);
                case.show(&mut app, long);
                (0..8).for_each(|_| app.update());
                std::fs::write(Path::new(&folder).join(format!("{theme} {} {words}.txt", case.name)), places(app.world_mut())).unwrap();
            }
        }
    }
}
