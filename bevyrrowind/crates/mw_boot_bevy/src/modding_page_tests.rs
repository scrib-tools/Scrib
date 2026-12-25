//! The page for people who write mods, `docs/wiki/engine/modding-the-interface.md`: every example is read from the page's own text,
//! written as the mod it says, loaded through the mod pipeline, and does in the interface what the page promises.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
use bevy::input::InputPlugin;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy::text::FontSource;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin, Value};
use sf_ui::SettingsStore;
use sf_ui::backdrop::{BackdropFile, BackdropMode, pick_backdrop, picture_size};
use sf_ui_bevy::{HudLayout, SfUiPlugin, UiScreenRoot, UiSettings, UiSettingsStore, UiTextPlugin};
use sf_ui_css::{UiCssReport, UiCssState};
use sf_ui_screens::hud::HudParts;
use sf_ui_screens::{HudScreen, PauseMenuScreen, SfScreensPlugin};
use sf_vfs::VfsPath;

use super::hud_part_mod_tests::CREST;
use super::mod_tests::{choices, options, pick, with_a_mod};
use super::*;

const PAGE: &str = "../../../docs/wiki/engine/modding-the-interface.md";
/// How the names of fonts and of pictures end.
const FONTS: &str = ".ttf";
const PICTURES: &str = ".png";
/// How an address in a sheet starts.
const SOURCE: &str = "sf_ui_content://";

/// The fenced blocks of `page` by the file the line before each names, `` `mods/lantern/mod.toml`: ``. A block without such a line, or a
/// file named twice, fails: nobody would test it.
fn blocks(page: &str) -> BTreeMap<String, String> {
    let mut blocks = BTreeMap::new();
    let (mut before, mut lines) = ("", page.lines());
    while let Some(line) = lines.next() {
        if line.starts_with("```") {
            let file = before.strip_prefix("`mods/").and_then(|l| l.strip_suffix("`:")).unwrap_or_else(|| panic!("a block under {before:?}, which names no file"));
            let text = lines.by_ref().take_while(|l| !l.starts_with("```")).fold(String::new(), |text, l| text + l + "\n");
            assert!(blocks.insert(file.to_owned(), text).is_none(), "{file} twice");
        }
        before = line;
    }
    blocks
}

/// The fonts and pictures `text` names, by their paths in the mod's assets.
fn media(text: &str) -> impl Iterator<Item = &str> {
    text.split('"').map(|word| word.strip_prefix(SOURCE).unwrap_or(word)).filter(|word| [FONTS, PICTURES].iter().any(|end| word.ends_with(end)))
}

/// The page's mod, loaded. The page says which fonts and pictures it wants, not what is in them: a real font, and pictures whose header
/// says 2560x1440.
fn loaded(dir: &Path, blocks: &BTreeMap<String, String>) -> sf_mods::LoadedProfile {
    let font = std::fs::read(sf_base::FRAMEWORK.dir().unwrap().join("framework/ui/fonts/fallback/DejaVuSans.ttf")).unwrap();
    let mut picture = CREST.to_vec();
    picture[16..20].copy_from_slice(&2560u32.to_be_bytes());
    picture[20..24].copy_from_slice(&1440u32.to_be_bytes());
    let mut files: BTreeMap<String, &[u8]> = BTreeMap::new();
    for (path, text) in blocks {
        let path = path.strip_prefix("lantern/").unwrap_or_else(|| panic!("{path}: another mod"));
        files.insert(path.to_owned(), text.as_bytes());
        for name in media(text) {
            files.insert(format!("assets/{name}"), if name.ends_with(FONTS) { &font } else { &picture });
        }
    }
    let files: Vec<(&str, &[u8])> = files.iter().map(|(path, bytes)| (path.as_str(), *bytes)).collect();
    with_a_mod(dir, "lantern", &files)
}

/// The stock screens, the HUD and the pause menu under the game's theme with the mod in the profile, as the game puts them together.
fn app(loaded: &sf_mods::LoadedProfile) -> App {
    let mut app = App::new();
    add_source(&mut app, loaded.vfs.clone());
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), WindowPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((bevy::text::TextPlugin, bevy::ui::UiPlugin, InputPlugin, PickingPlugin, InteractionPlugin, EnhancedInputPlugin))
        .add_plugins((TunablesPlugin, SfUiPlugin, UiTextPlugin, SfScreensPlugin))
        .init_resource::<ManualTextureViews>()
        .insert_resource(UiSettingsStore(SettingsStore::new(&options())));
    add(&mut app, &loaded.records);
    app.world_mut().resource_mut::<UiCssSheets>().mods = sf_ui_css::mods_from_profile(loaded);
    let values = sf_tunables_bevy::presets::mod_values(&loaded.records);
    let values = values.iter().map(|(name, value, owner)| (name.as_str(), value, owner));
    let refused = sf_tunables::presets::apply_mod_values(&mut app.world_mut().resource_mut::<Tunables>(), values);
    assert!(refused.iter().all(|r| !r.contains("(mod lantern)")), "{refused:?}");
    let size = UVec2::new(1920, 1080);
    let computed = ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: size, scale_factor: 1.0 }), ..default() };
    app.world_mut().spawn((Camera2d, Camera { computed, viewport: Some(Viewport { physical_size: size, ..default() }), ..default() }));
    app.world_mut().resource_mut::<HudLayout>().set_records(&loaded.records);
    app.world_mut().spawn(HudScreen);
    app.world_mut().spawn((UiScreenRoot("pause".into()), PauseMenuScreen::default()));
    app.finish();
    app
}

/// Updates until `done`, for the sheets load off the frame.
fn until(app: &mut App, what: &str, done: impl Fn(&mut App) -> bool) {
    for _ in 0..1000 {
        app.update();
        if done(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never: {what}; {:?}", app.world().resource::<UiCssReport>().issues);
}

fn pause(app: &mut App) -> Entity {
    app.world_mut().query_filtered::<Entity, With<PauseMenuScreen>>().single(app.world()).unwrap()
}

/// The pause menu's column, which holds its title and its entries.
fn column(app: &mut App) -> Entity {
    let pause = pause(app);
    let world = app.world();
    world.get::<Children>(pause).unwrap().iter().find(|e| world.get::<Name>(*e).is_some_and(|n| n.as_str() == "sf-pause-column")).unwrap()
}

/// The colour behind the pause menu, the windows' own.
fn panel(app: &mut App) -> Color {
    let pause = pause(app);
    app.world().get::<BackgroundColor>(pause).unwrap().0
}

/// The title of the pause menu: its font and its colour.
fn title(app: &mut App) -> (FontSource, Color) {
    let column = column(app);
    let world = app.world();
    let title = world.get::<Children>(column).unwrap().iter().find(|e| world.get::<Text>(*e).is_some()).unwrap();
    (world.get::<TextFont>(title).unwrap().font.clone(), world.get::<TextColor>(title).unwrap().0)
}

/// The node of the HUD's part `id` that a record made.
fn hud_part(app: &mut App, id: &str) -> Node {
    let node = app.world_mut().query::<&HudParts>().single(app.world()).unwrap().shown_part(id).expect("the part");
    app.world().get::<Node>(node).unwrap().clone()
}

/// A colour, a font, a screen's layout: sheets over whatever theme is on.
fn the_sheets(app: &mut App) {
    until(app, "the colour", |app| title(app).1 == Color::srgb_u8(240, 196, 120));
    until(app, "the font", |app| format!("{:?}", title(app).0).contains("LanternHand.ttf"));
    let (pause, column) = (pause(app), column(app));
    let node = |e: Entity| app.world().get::<Node>(e).unwrap();
    assert_eq!((node(pause).align_items, node(column).width), (AlignItems::FlexEnd, px(360)));
    let css = app.world().resource::<UiCssState>().composed().unwrap().css.clone();
    for sheet in ["colours", "font", "pause"] {
        assert!(css.contains(&format!("@import url(\"{SOURCE}ui/lantern/{sheet}.css\") layer(mods-1-lantern);\n")), "{css}");
    }
}

/// The theme is on from the start (`values.ron`), is one of the choices, and goes when another is picked; the sheets stay.
fn the_theme(app: &mut App) {
    const NIGHT: Color = Color::srgb_u8(24, 28, 44);
    assert_eq!(app.world().resource::<UiSettings>().theme.as_str(), "paper_moon");
    assert!(choices(app, "ui.theme.active").contains(&("paper_moon".to_owned(), "Paper moon".to_owned())), "{:?}", choices(app, "ui.theme.active"));
    until(app, "the theme's panel", |app| panel(app) == NIGHT);
    pick(app, "morrowind");
    until(app, "the game's panel", |app| panel(app) != NIGHT);
    assert_eq!(title(app).1, Color::srgb_u8(240, 196, 120), "the sheets lie over every theme");
}

/// The part stands at the new distance from the edges (`values.ron`: 4 % of 1080), with its picture in the mod; the layout is one of the
/// choices, moves it and the game's own parts.
fn the_hud(app: &mut App, loaded: &sf_mods::LoadedProfile) {
    use sf_ui::hud_layout::{Anchor9, HudShown, hud_layouts, hud_parts, place_of};
    let near = |v: Val, to: f32| matches!(v, Val::Px(v) if (v - to).abs() < 0.51);
    let node = hud_part(app, "hud.lantern");
    assert!(near(node.right, 43.2) && near(node.top, 103.2), "{:?} {:?}", node.right, node.top);
    let parts = hud_parts(&loaded.records);
    let Some(sf_ui::HudShows::Image(picture)) = &parts["hud.lantern"].shows else { panic!("no picture") };
    assert!(loaded.vfs.contains(&VfsPath::new(picture).unwrap()), "{picture}");

    assert!(choices(app, "ui.hud.layout").contains(&("by_lamplight".to_owned(), "By lamplight".to_owned())), "{:?}", choices(app, "ui.hud.layout"));
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id("ui.hud.layout").unwrap();
    tunables.set_noted(id, Value::Str("by_lamplight".into()), SetBy::User, None).unwrap();
    (0..3).for_each(|_| app.update());
    let node = hud_part(app, "hud.lantern");
    assert!(near(node.right, 43.2) && near(node.bottom, 43.2), "{:?} {:?}", node.right, node.bottom);
    let layout = &hud_layouts(&loaded.records)["by_lamplight"];
    assert!(layout.parts.keys().all(|id| parts.contains_key(id)), "a part the game does not have");
    let place = |id: &str| place_of(id, &parts[id], [layout]);
    assert_eq!((place("hud.compass").anchor, place("hud.compass").opacity), (Some(Anchor9::Top), Some(0.6)));
    assert_eq!((place("hud.lantern").scale, place("hud.quest").shown), (Some(1.5), Some(HudShown::Never)));
}

/// The background is the one both looks of the main menu take: there, wide enough, before the game's own.
fn the_background(loaded: &sf_mods::LoadedProfile) {
    let rows = sf_ui::backdrops(&loaded.records, &BTreeMap::new());
    let files: Vec<BackdropFile> = rows
        .iter()
        .map(|row| match loaded.vfs.open(&VfsPath::new(&row.path).unwrap()) {
            Ok(file) => picture_size(file).map(|(w, h)| BackdropFile::Size(w, h)).unwrap(),
            // The game's own come with an install: as if they were all there, and large.
            Err(_) => BackdropFile::Size(3840, 2160),
        })
        .collect();
    let sharp = u32::try_from(sf_ui::backdrop::SHARP_PX.default_value()).unwrap();
    for mode in [BackdropMode::Automatic, BackdropMode::FirstFound] {
        let row = &rows[pick_backdrop(mode, &rows, &files, sharp).expect("a background")];
        assert_eq!(row.path, "ui/lantern/street.png", "{mode:?}");
        assert!(loaded.vfs.contains(&VfsPath::new(&row.path).unwrap()));
    }
    let own = rows.iter().filter(|r| r.path != "ui/lantern/street.png").map(|r| r.order).min();
    assert_eq!(own, Some(10), "the page names the game's lowest order");
}

#[test]
fn every_example_of_the_modding_page_does_what_it_says() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join(PAGE);
    let blocks = blocks(&std::fs::read_to_string(&page).unwrap_or_else(|e| panic!("{}: {e}", page.display())));
    // Each of these is tested below, and the page holds no other: a new example gets its test, then its line here.
    let tested = [
        "lantern/assets/records/hud.ron",
        "lantern/assets/records/layout.ron",
        "lantern/assets/records/menu.ron",
        "lantern/assets/records/theme.ron",
        "lantern/assets/records/values.ron",
        "lantern/assets/ui/lantern/colours.css",
        "lantern/assets/ui/lantern/font.css",
        "lantern/assets/ui/lantern/paper_moon.css",
        "lantern/assets/ui/lantern/pause.css",
        "lantern/mod.toml",
    ];
    assert_eq!(blocks.keys().map(String::as_str).collect::<Vec<_>>(), tested);

    let dir = tempfile::tempdir().unwrap();
    let loaded = loaded(dir.path(), &blocks);
    // That a mod changes a value of the game's is listed as a conflict, and is what it wants here.
    let own = |i: &&sf_mods::ModIssue| i.mod_id.as_ref().is_some_and(|id| id.as_str() == "lantern") && !matches!(i.kind, sf_mods::IssueKind::RecordConflict { .. });
    let faults: Vec<_> = loaded.report.issues.iter().filter(own).collect();
    assert!(faults.is_empty(), "{faults:?}");
    let mut app = app(&loaded);
    the_sheets(&mut app);
    the_theme(&mut app);
    the_hud(&mut app, &loaded);
    the_background(&loaded);
    let issues = &app.world().resource::<UiCssReport>().issues;
    assert!(issues.is_empty(), "{issues:?}");
}

/// The page reads the same with the line ends of Windows, and a block that names no file is not passed over.
#[test]
fn the_examples_are_found_in_the_text() {
    let page = "Words.\n\n`mods/kite/a.css`:\n```css\na {\n}\n```\n\n`mods/kite/b.ron`:\n```ron\n[]\n```\n";
    let found = blocks(page);
    assert_eq!(found, [("kite/a.css".to_owned(), "a {\n}\n".to_owned()), ("kite/b.ron".to_owned(), "[]\n".to_owned())].into());
    assert_eq!(blocks(&page.replace('\n', "\r\n")), found);
    assert!(std::panic::catch_unwind(|| blocks("Words:\n```css\na {}\n```\n")).is_err());
    assert_eq!(media("src: url(\"sf_ui_content://ui/a.ttf\"); Image(\"ui/b.png\"), \"ui/c.css\"").collect::<Vec<_>>(), ["ui/a.ttf", "ui/b.png"]);
}
