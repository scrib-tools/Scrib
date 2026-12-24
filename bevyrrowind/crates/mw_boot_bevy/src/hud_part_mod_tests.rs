//! A made-up mod's folder with a part of the HUD and a layout, through the mod pipeline to the HUD's nodes and the options row.

use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
use bevy::input::InputPlugin;
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::prelude::*;
use bevy_enhanced_input::prelude::EnhancedInputPlugin;
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin, Value};
use sf_ui::SettingsStore;
use sf_ui_bevy::{HudLayout, SfUiPlugin, UiPart, UiSettingsStore, UiTextPlugin};
use sf_ui_screens::hud::HudParts;
use sf_ui_screens::{HudMarks, HudScreen, SfScreensPlugin};

use super::mod_tests::{choices, options, with_a_mod};
use super::*;

const KEY: &str = "ui.hud.layout";
const MANIFEST: &str = "id = \"quiet_harbour\"\nname = \"Harbour\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/hud.ron\"]\n";
const LAYOUT: &str = r#"define(kind: "ui.hud_layout", id: "quiet_harbour", value: (label: "At the quay", parts: { "hud.tide": (anchor: Left) })),"#;
const PARTS: &str = r#"
    define(kind: "ui.hud_part", id: "hud.tide", value: (label: "The tide", shows: Mark("tide"), place: (anchor: TopRight, offset: (0, 60)))),
    define(kind: "ui.hud_part", id: "hud.crest", value: (shows: Image("ui/harbour/crest.png"), place: (anchor: Bottom))),"#;

/// Two pixels.
pub(super) const CREST: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0, 244, 34,
    127, 138, 0, 0, 0, 14, 73, 68, 65, 84, 120, 156, 99, 16, 80, 48, 248, 15, 194, 0, 9, 131, 2, 191, 207, 163,
    78, 72, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// The profile with the mod, whose record file is `rows`: as at the start, and as after it was saved.
fn load(dir: &std::path::Path, rows: &str) -> sf_mods::LoadedProfile {
    let rows = format!("[{rows}]");
    with_a_mod(dir, "quiet_harbour", &[("mod.toml", MANIFEST.as_bytes()), ("assets/records/hud.ron", rows.as_bytes()), ("assets/ui/harbour/crest.png", CREST)])
}

fn app(loaded: &sf_mods::LoadedProfile) -> App {
    let mut app = App::new();
    add_source(&mut app, loaded.vfs.clone());
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((bevy::text::TextPlugin, bevy::ui::UiPlugin, InputPlugin, PickingPlugin, InteractionPlugin, EnhancedInputPlugin))
        .add_plugins((TunablesPlugin, SfUiPlugin, UiTextPlugin, SfScreensPlugin))
        .insert_resource(UiSettingsStore(SettingsStore::new(&options())))
        .insert_resource(HudMarks([("tide".to_owned(), "High water".to_owned())].into()));
    // The renderer brings the loader of pictures.
    app.register_asset_loader(bevy::image::ImageLoader::new(bevy::image::CompressedImageFormats::NONE));
    let size = UVec2::new(1920, 1080);
    let computed = ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: size, scale_factor: 1.0 }), ..default() };
    app.world_mut().spawn((Camera2d, Camera { computed, viewport: Some(Viewport { physical_size: size, ..default() }), ..default() }));
    app.world_mut().resource_mut::<HudLayout>().set_records(&loaded.records);
    app.world_mut().spawn(HudScreen);
    app.finish();
    frames(&mut app);
    app
}

fn frames(app: &mut App) {
    (0..3).for_each(|_| app.update());
}

/// The node of the part `id` and what it holds.
fn part(app: &mut App, id: &str) -> Option<(Node, Entity)> {
    let node = app.world_mut().query::<&HudParts>().single(app.world()).unwrap().shown_part(id)?;
    Some((app.world().get::<Node>(node).unwrap().clone(), app.world().get::<Children>(node).unwrap()[0]))
}

/// How many marks stand in the common column.
fn in_the_column(app: &mut App) -> usize {
    let mut columns = app.world_mut().query::<(&UiPart, Option<&Children>)>();
    columns.iter(app.world()).filter(|(part, _)| part.0 == "sf-hud-marks").map(|(_, marks)| marks.map_or(0, Children::len)).sum()
}

#[test]
fn a_mods_part_reaches_the_hud_and_its_layout_the_options() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = load(dir.path(), &format!("{PARTS}{LAYOUT}"));
    let mut app = app(&loaded);
    let (node, mark) = part(&mut app, "hud.tide").expect("the part");
    assert_eq!(app.world().get::<Text>(mark).unwrap().0, "High water");
    assert_eq!((node.right, node.top), (px(27), px(87)));
    assert_eq!(in_the_column(&mut app), 0, "not twice");

    // Its picture comes from the mod's folder.
    let (_, picture) = part(&mut app, "hud.crest").expect("the picture");
    let image = app.world().get::<ImageNode>(picture).unwrap().image.clone();
    for _ in 0..1000 {
        app.update();
        if app.world().resource::<Assets<Image>>().contains(&image) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(app.world().resource::<Assets<Image>>().get(&image).unwrap_or_else(|| panic!("{:?}", app.world().resource::<AssetServer>().load_state(&image))).size(), UVec2::new(2, 1));

    // The layout is offered, and places the part like any other.
    assert!(choices(&app, KEY).contains(&("quiet_harbour".to_owned(), "At the quay".to_owned())), "{:?}", choices(&app, KEY));
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id(KEY).unwrap();
    tunables.set_noted(id, Value::Str("quiet_harbour".into()), SetBy::User, None).unwrap();
    frames(&mut app);
    let (node, _) = part(&mut app, "hud.tide").expect("the part");
    assert_eq!((node.left, node.top), (px(27), percent(50)));

    // The file saved without the parts, then with them again.
    for (rows, there) in [(LAYOUT.to_owned(), false), (format!("{PARTS}{LAYOUT}"), true)] {
        let records = load(dir.path(), &rows).records;
        app.world_mut().resource_mut::<HudLayout>().set_records(&records);
        frames(&mut app);
        assert_eq!((part(&mut app, "hud.tide").is_some(), part(&mut app, "hud.crest").is_some()), (there, there));
        assert_eq!(in_the_column(&mut app), usize::from(!there));
    }
}

/// Every part of the game has its name in the player's language.
#[test]
fn the_games_parts_have_names() {
    let dir = tempfile::tempdir().unwrap();
    let words = mw_base::GAME.text("l10n/en/bevyrrowind.ftl");
    let parts = sf_ui::hud_layout::hud_parts(&load(dir.path(), "").records);
    assert!(parts.len() >= 10);
    for (id, part) in parts {
        assert!(words.lines().any(|line| line.starts_with(&format!("{} = ", part.label))), "{id}: {}", part.label);
    }
}
