//! Headless: the composed sheet really cascades in load order through flair, CSS errors land on
//! the mod that ships them, and root attributes follow the input device.

use std::path::Path;

use bevy::asset::io::AssetSourceBuilder;
use bevy::asset::io::memory::{Dir, MemoryAssetReader};
use bevy::image::{ImagePlugin, TextureAtlasPlugin};
use bevy::input::InputPlugin;
use bevy::input_focus::{InputFocus, InputFocusVisible};
use bevy::picking::{InteractionPlugin, PickingPlugin, PickingSettings};
use bevy::prelude::*;
use bevy::render::texture::ManualTextureViews;
use bevy::text::{ComputedTextBlock, FontSize, FontSource, TextPlugin};
use bevy::ui::UiPlugin;
use sf_ui_bevy::{Device, InputMode, UiScreenRoot};

use crate::{LayerKind, UiCssPlugin, UiCssReport, UiCssSheets, UiCssSourcePlugin};

fn source(content: &Dir) -> AssetSourceBuilder {
    let dir = content.clone();
    AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: dir.clone() }))
}

pub(crate) fn app(content: &Dir) -> App {
    app_from(source(content), AssetPlugin::default())
}

fn app_from(source: AssetSourceBuilder, assets: AssetPlugin) -> App {
    let mut app = unfinished(source, assets);
    app.add_plugins((sf_ui_bevy::HudLayoutPlugin, sf_ui_bevy::text_size::TextSizePlugin));
    app.finish();
    app
}

/// Before `finish`, for a test that brings more plugins.
fn unfinished(source: AssetSourceBuilder, assets: AssetPlugin) -> App {
    let mut app = App::new();
    app.add_plugins(UiCssSourcePlugin::new(source))
    .insert_resource(PickingSettings {
        is_enabled: false,
        ..default()
    })
    .add_plugins((
        TaskPoolPlugin {
            task_pool_options: TaskPoolOptions::with_num_threads(1),
        },
        bevy::time::TimePlugin,
        assets,
        WindowPlugin::default(),
        ImagePlugin::default(),
        TextureAtlasPlugin,
        TextPlugin,
        (InputPlugin, PickingPlugin, InteractionPlugin, UiPlugin),
        UiCssPlugin,
    ))
    .init_resource::<ManualTextureViews>()
    .init_resource::<InputFocus>()
    .init_resource::<InputFocusVisible>();
    app
}

pub(crate) fn spawn_screen(app: &mut App) -> Entity {
    app.world_mut()
        .spawn((
            UiScreenRoot("menu".into()),
            Node::default(),
            children![(Name::new("target"), Node::default())],
        ))
        .id()
}

pub(crate) fn target_left(app: &mut App) -> Val {
    let mut q = app.world_mut().query::<(&Name, &Node)>();
    q.iter(app.world())
        .find(|(n, _)| n.as_str() == "target")
        .map_or(Val::Auto, |(_, node)| node.left)
}

/// Updates until `done` or a generous frame budget (loads run on the IO pool).
pub(crate) fn run_until(app: &mut App, mut done: impl FnMut(&mut App) -> bool) -> bool {
    for _ in 0..400 {
        app.update();
        if done(app) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    false
}

pub(crate) fn mods(list: &[(&str, &str)]) -> UiCssSheets {
    UiCssSheets {
        mods: list
            .iter()
            .map(|(id, path)| ((*id).to_owned(), (*path).to_owned()))
            .collect(),
        ..default()
    }
}

#[test]
fn later_mod_wins_and_reordering_restyles() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("ui/a/style.css"), "#target { left: 10px; }");
    // Higher specificity in an earlier layer still loses to a later layer (Cascade 5).
    content.insert_asset_text(Path::new("ui/b/style.css"), "* > #target { left: 20px; }");
    let mut app = app(&content);
    app.insert_resource(mods(&[("b", "ui/b/style.css"), ("a", "ui/a/style.css")]));
    spawn_screen(&mut app);
    assert!(
        run_until(&mut app, |app| target_left(app) == Val::Px(10.0)),
        "got {:?}",
        target_left(&mut app)
    );

    // New load order: `b` last, so its rule wins after the live recomposition.
    app.insert_resource(mods(&[("a", "ui/a/style.css"), ("b", "ui/b/style.css")]));
    assert!(
        run_until(&mut app, |app| target_left(app) == Val::Px(20.0)),
        "got {:?}",
        target_left(&mut app)
    );
}

#[test]
fn css_errors_are_attributed_to_the_mod() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("ui/good/style.css"), "#target { left: 10px; }");
    // One broken rule; its valid rule still applies (the root imports leniently).
    content.insert_asset_text(
        Path::new("ui/broken/style.css"),
        "#target { top: 5px; }\n#target { left: banana; }",
    );
    let mut app = app(&content);
    app.insert_resource(mods(&[
        ("good", "ui/good/style.css"),
        ("broken", "ui/broken/style.css"),
    ]));
    spawn_screen(&mut app);
    let reported = run_until(&mut app, |app| {
        !app.world().resource::<UiCssReport>().issues.is_empty()
    });
    let report = app.world().resource::<UiCssReport>().clone();
    assert!(reported, "no issue reported");
    assert_eq!(report.issues.len(), 1, "{report:?}");
    let issue = &report.issues[0];
    assert_eq!(
        (issue.kind, issue.mod_id.as_deref(), issue.path.as_str()),
        (LayerKind::Mod, Some("broken"), "ui/broken/style.css")
    );
    assert!(issue.message.contains("banana"), "{}", issue.message);
    assert_eq!(report.for_mod("good").count(), 0);
    assert!(run_until(&mut app, |app| {
        let mut q = app.world_mut().query::<(&Name, &Node)>();
        q.iter(app.world()).any(|(n, node)| {
            n.as_str() == "target" && node.top == Val::Px(5.0) && node.left == Val::Px(10.0)
        })
    }));
}

#[test]
fn input_attribute_follows_the_device() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(
        Path::new("ui/a/style.css"),
        "#target { left: 1px; }\n[input=gamepad] #target { left: 2px; }\n.preset-pc #target { top: 3px; }",
    );
    let mut app = app(&content);
    let mut db = sf_records::RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    app.insert_resource(sf_ui_bevy::UiRegistryRes(sf_ui::UiRegistry::build(&db).0));
    app.insert_resource(mods(&[("a", "ui/a/style.css")]));
    spawn_screen(&mut app);
    assert!(
        run_until(&mut app, |app| target_left(app) == Val::Px(1.0)),
        "got {:?}",
        target_left(&mut app)
    );
    app.insert_resource(InputMode(Device::Gamepad));
    assert!(
        run_until(&mut app, |app| target_left(app) == Val::Px(2.0)),
        "got {:?}",
        target_left(&mut app)
    );
    let mut q = app.world_mut().query::<(&Name, &Node)>();
    let top = q
        .iter(app.world())
        .find(|(n, _)| n.as_str() == "target")
        .map(|(_, node)| node.top);
    assert_eq!(
        top,
        Some(Val::Px(3.0)),
        "root class from the built-in pc_dense preset"
    );
}

/// What the Wear view's slot mark relies on (inventory.md): `var()` works in a per-side border width and in `border-color`,
/// so a token changes the mark's width and colour, and the rule alone (which sides have a width) is its kind.
#[test]
fn a_token_sets_the_width_and_colour_of_a_per_side_border_and_the_rule_picks_the_sides() {
    let sides = |node: &Node| [node.border.left, node.border.right, node.border.top, node.border.bottom];
    let none = Val::Px(0.0);
    let kinds = [
        ("bar", "border-left-width: var(--w);", [Val::Px(5.0), none, none, none]),
        ("box", "border-width: var(--w);", [Val::Px(5.0); 4]),
        ("underline", "border-bottom-width: var(--w);", [none, none, none, Val::Px(5.0)]),
    ];
    for (kind, rule, want) in kinds {
        let content = Dir::new(Path::new("").to_path_buf());
        content.insert_asset_text(
            Path::new("ui/a/style.css"),
            &format!(":root {{ --c: rgb(10, 20, 30); --w: 5px; }}\n#target {{ border-color: var(--c); {rule} }}"),
        );
        let mut app = app(&content);
        app.insert_resource(mods(&[("a", "ui/a/style.css")]));
        spawn_screen(&mut app);
        let seen = |app: &mut App| {
            let mut q = app.world_mut().query::<(&Name, &Node, &BorderColor)>();
            q.iter(app.world()).find(|(n, ..)| n.as_str() == "target").map(|(_, n, c)| (sides(n), c.top))
        };
        assert!(run_until(&mut app, |app| seen(app).is_some_and(|(s, _)| s == want)), "{kind}: got {:?}", seen(&mut app));
        assert_eq!(seen(&mut app).unwrap().1, Color::srgb_u8(10, 20, 30), "{kind}: colour");
    }
}

/// BG-427 through the sheet: a theme's own font (here Bevy's, ASCII only) has no "·"; every font file of the framework's
/// fallback folder is asked for it, with nothing said in the theme.
#[test]
fn a_themes_font_borrows_missing_signs_from_the_fallback_folder() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(
        Path::new("ui/a/style.css"),
        "@font-face { font-family: \"Plain\"; src: url(\"sf_ui_content://ui/a/plain.ttf\"); }\n\
         #label { font-family: \"Plain\"; font-size: 20px; }",
    );
    content.insert_asset(Path::new("ui/a/plain.ttf"), bevy::text::DEFAULT_FONT_DATA.to_vec());
    let shipped = concat!(env!("CARGO_MANIFEST_DIR"), "/../../base/", "framework/ui/fonts/fallback");
    for file in std::fs::read_dir(shipped).unwrap() {
        let file = file.unwrap();
        let to = Path::new(crate::FALLBACK_FONT_DIR).join(file.file_name());
        content.insert_asset(&to, std::fs::read(file.path()).unwrap());
    }
    let mut app = app(&content);
    app.insert_resource(mods(&[("a", "ui/a/style.css")]));
    let label = app.world_mut().spawn((Name::new("label"), Text::new("1 p.m. · Played"), Node::default())).id();
    app.world_mut().spawn((UiScreenRoot("menu".into()), Node::default())).add_child(label);
    // (fonts used, boxes) of the label; a box is glyph 0.
    let drawn = |app: &App| {
        let block = app.world().get::<ComputedTextBlock>(label).unwrap();
        let runs: Vec<_> = block.buffer().lines().flat_map(|l| l.runs().collect::<Vec<_>>()).collect();
        let fonts: std::collections::HashSet<u64> = runs.iter().map(|r| r.font().data.id()).collect();
        let boxes = runs.iter().flat_map(|r| r.clusters().flat_map(|c| c.glyphs().map(|g| g.id).collect::<Vec<_>>()).collect::<Vec<_>>());
        (fonts.len(), boxes.filter(|id| *id == 0).count())
    };
    let styled = |app: &App| {
        let font = &app.world().get::<TextFont>(label).unwrap().font;
        *font != FontSource::default()
    };
    assert!(run_until(&mut app, |app| styled(app) && drawn(app) == (2, 0)), "{:?}", drawn(&app));
    assert_eq!(app.world().resource::<sf_ui_bevy::FallbackFonts>().0.len(), 1);
}

/// Notices and subtitles stand under no screen: the sheet's font and size reach them all the same.
#[test]
fn a_notice_is_in_the_sheets_font() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(
        Path::new("ui/a/style.css"),
        "@font-face { font-family: \"Plain\"; src: url(\"sf_ui_content://ui/a/plain.ttf\"); }\n\
         :root { font-family: \"Plain\"; font-size: 23px; }",
    );
    content.insert_asset(Path::new("ui/a/plain.ttf"), bevy::text::DEFAULT_FONT_DATA.to_vec());
    let mut app = unfinished(source(&content), AssetPlugin::default());
    app.add_plugins(sf_ui_bevy::UiTextPlugin);
    app.finish();
    app.insert_resource(mods(&[("a", "ui/a/style.css")]));
    app.world_mut().resource_mut::<sf_ui_bevy::Toasts>().push("The bell rings");
    let styled = |app: &mut App| {
        let mut texts = app.world_mut().query::<(&Text, &TextFont)>();
        texts.iter(app.world()).any(|(t, f)| t.0 == "The bell rings" && f.font != FontSource::default() && f.font_size == bevy::text::FontSize::Px(23.0))
    };
    assert!(run_until(&mut app, styled), "the notice keeps the engine's own font");
}

/// A page ends inside a paragraph: the sheet's ink is on the words of the page and not on the unseen ones after them.
#[test]
fn a_sheets_colour_leaves_the_next_pages_words_unseen() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("ui/a/style.css"), "#page { color: #ff0000; }\n[input=gamepad] #page { color: #00ff00; }");
    let mut app = unfinished(source(&content), AssetPlugin::default());
    app.add_plugins(sf_ui_bevy::UiTextPlugin);
    app.finish();
    app.insert_resource(mods(&[("a", "ui/a/style.css")]));
    let world = app.world_mut();
    let read = world.spawn(TextSpan::new("The road was ")).id();
    let unseen = world.spawn((TextSpan::new("longer"), TextColor(Color::NONE), sf_ui_bevy::ReaderTail)).id();
    let words = world.spawn(Text::default()).add_children(&[read, unseen]).id();
    let page = world.spawn((Name::new("page"), Node::default())).add_child(words).id();
    world.spawn((UiScreenRoot("book".into()), Node::default())).add_child(page);
    for (device, ink) in [(Device::Kbm, Color::srgb(1.0, 0.0, 0.0)), (Device::Gamepad, Color::srgb(0.0, 1.0, 0.0))] {
        app.insert_resource(InputMode(device));
        let color = |app: &App, e| app.world().get::<TextColor>(e).unwrap().0;
        assert!(run_until(&mut app, |app| color(app, read) == ink), "the sheet gives the page its ink: {:?}", color(&app, read));
        for _ in 0..3 {
            assert_eq!(color(&app, unseen), Color::NONE);
            app.update();
        }
    }
}

/// A theme on top of another changes what it says, is on the root by its class, and leaves nothing behind when it goes.
#[test]
fn a_theme_over_its_base_restyles_live_and_leaves_nothing() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("plain.css"), "#target { left: 10px; }");
    content.insert_asset_text(Path::new("warm.css"), ".theme-warm #target { left: 20px; top: 5px; }");
    let mut app = app(&content);
    let mut db = sf_records::RecordDb::new();
    sf_ui::register_look_kinds(&mut db).unwrap();
    let source = db.add_source("zoo", &[]);
    let rows = r#"[define(kind: "ui.theme", id: "plain", value: (name: "a", stylesheet: "plain.css")),
        define(kind: "ui.theme", id: "warm", value: (name: "b", stylesheet: "warm.css", based_on: "plain"))]"#;
    sf_records::apply_record_file(&mut db, source, rows, sf_records::RecordFormat::Ron).unwrap();
    app.insert_resource(sf_ui_bevy::UiRegistryRes(sf_ui::UiRegistry::build(&db).0));
    spawn_screen(&mut app);
    for (theme, want) in [("plain", (Val::Px(10.0), Val::Auto)), ("warm", (Val::Px(20.0), Val::Px(5.0))), ("plain", (Val::Px(10.0), Val::Auto))] {
        app.world_mut().resource_mut::<sf_ui_bevy::UiSettings>().theme = theme.into();
        let seen = |app: &mut App| {
            let mut q = app.world_mut().query::<(&Name, &Node)>();
            q.iter(app.world()).find(|(n, _)| n.as_str() == "target").map(|(_, n)| (n.left, n.top))
        };
        assert!(run_until(&mut app, |app| seen(app) == Some(want)), "{theme}: {:?}", seen(&mut app));
    }
}

/// A theme's sheet for the frame set in use follows the set live, and without a set there is none.
#[test]
fn the_sheet_of_the_frame_set_follows_the_pick() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("plain.css"), "#target { left: 10px; }");
    content.insert_asset_text(Path::new("frames/bark.css"), "#target { left: 20px; }");
    content.insert_asset_text(Path::new("frames/reed.css"), "#target { left: 30px; }");
    let mut app = app(&content);
    let mut db = sf_records::RecordDb::new();
    sf_ui::register_look_kinds(&mut db).unwrap();
    let source = db.add_source("zoo", &[]);
    let row = r#"[define(kind: "ui.theme", id: "plain", value: (name: "a", stylesheet: "plain.css", sheets: ["frames/{frames}.css"]))]"#;
    sf_records::apply_record_file(&mut db, source, row, sf_records::RecordFormat::Ron).unwrap();
    app.insert_resource(sf_ui_bevy::UiRegistryRes(sf_ui::UiRegistry::build(&db).0));
    app.world_mut().resource_mut::<sf_ui_bevy::UiSettings>().theme = "plain".into();
    spawn_screen(&mut app);
    for (frames, want) in [("", 10.0), ("bark", 20.0), ("reed", 30.0), ("", 10.0)] {
        frames.clone_into(&mut app.world_mut().resource_mut::<sf_ui_bevy::UiSettings>().frames);
        let left = |app: &mut App| {
            let mut q = app.world_mut().query::<(&Name, &Node)>();
            q.iter(app.world()).find(|(n, _)| n.as_str() == "target").map(|(_, n)| n.left)
        };
        assert!(run_until(&mut app, |app| left(app) == Some(Val::Px(want))), "{frames:?}: {:?}", left(&mut app));
    }
    assert!(app.world().resource::<UiCssReport>().issues.is_empty());
}

/// The theme's file is saved while the player has moved a part: the part takes the theme's new size and stays where they put it,
/// and it stands where the theme now says once they reset it.
#[test]
fn a_part_the_player_moved_stays_there_when_the_theme_is_saved() {
    use bevy::asset::io::{AssetSourceEvent, AssetWatcher};
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
    use sf_ui::hud_layout::{Anchor9, HudPlace};
    use sf_ui_bevy::{HudLayout, HudPart};
    struct Watched;
    impl AssetWatcher for Watched {}

    let sheet = |left: u32, width: u32| format!("#target {{ position: absolute; left: {left}px; top: 10px; width: {width}px; height: 20px; }}");
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("theme.css"), &sheet(10, 40));
    let (give, saved) = std::sync::mpsc::channel();
    let watched = source(&content).with_watcher(move |events| {
        give.send(events).unwrap();
        Some(Box::new(Watched))
    });
    let mut app = app_from(watched, AssetPlugin { watch_for_changes_override: Some(true), ..default() });
    app.insert_resource(mods(&[("zoo", "theme.css")]));
    let physical_size = UVec2::new(1280, 720);
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size, scale_factor: 1.0 }), ..default() },
            viewport: Some(Viewport { physical_size, ..default() }),
            ..default()
        },
    ));
    let mut db = sf_records::RecordDb::new();
    sf_ui::register_hud_kinds(&mut db).unwrap();
    let base = db.add_source("zoo", &[]);
    let row = r#"[define(kind: "ui.hud_part", id: "hud.tide", value: ())]"#;
    assert!(sf_records::apply_record_file(&mut db, base, row, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
    app.world_mut().resource_mut::<HudLayout>().set_records(&db);
    let screen = spawn_screen(&mut app);
    let part = app.world().get::<Children>(screen).unwrap()[0];
    app.world_mut().entity_mut(part).insert(HudPart::new("hud.tide"));
    let node = |app: &App| app.world().get::<Node>(part).unwrap().clone();
    assert!(run_until(&mut app, |app| node(app).left == Val::Px(10.0)), "{:?}", node(&app));

    let place = HudPlace { anchor: Some(Anchor9::TopLeft), offset: Some((200.0, 100.0)), ..default() };
    app.world_mut().resource_mut::<HudLayout>().set_player(sf_ui::HudLayoutDef { parts: [("hud.tide".to_owned(), place)].into(), ..default() });
    (0..5).for_each(|_| app.update());
    let moved = node(&app);
    assert!(matches!(moved.left, Val::Px(x) if x > 100.0), "{moved:?}");

    content.insert_asset_text(Path::new("theme.css"), &sheet(30, 60));
    for events in saved.try_iter() {
        events.try_send(AssetSourceEvent::ModifiedAsset("theme.css".into())).unwrap();
    }
    assert!(run_until(&mut app, |app| node(app).width == Val::Px(60.0)), "never read again: {:?}", node(&app));
    (0..5).for_each(|_| app.update());
    let now = node(&app);
    assert_eq!((now.left, now.top), (moved.left, moved.top));

    app.world_mut().resource_mut::<HudLayout>().set_player(sf_ui::HudLayoutDef::default());
    (0..5).for_each(|_| app.update());
    let own = node(&app);
    assert_eq!((own.left, own.top), (Val::Px(30.0), Val::Px(10.0)));
}

/// The player's text size goes over what a sheet writes, inherited sizes and later rules too, and the sheet's own size is back
/// every frame, so nothing is enlarged twice.
#[test]
fn the_text_size_goes_over_the_sheets_sizes() {
    let content = Dir::new(Path::new("").to_path_buf());
    content.insert_asset_text(Path::new("ui/a/style.css"), ":root { font-size: 20px; }\n[input=gamepad] #word { font-size: 5vh; }");
    let mut app = app_from(source(&content), AssetPlugin::default());
    app.insert_resource(mods(&[("a", "ui/a/style.css")]));
    let word = app.world_mut().spawn((Name::new("word"), Text::new("word"))).id();
    app.world_mut().spawn((UiScreenRoot("menu".into()), Node::default())).add_child(word);
    let size = |app: &App| app.world().get::<TextFont>(word).unwrap().font_size;
    app.world_mut().resource_mut::<sf_ui_bevy::UiSettings>().text_scale = 1.5;
    assert!(run_until(&mut app, |app| size(app) == FontSize::Px(30.0)), "{:?}", size(&app));
    app.insert_resource(InputMode(Device::Gamepad));
    assert!(run_until(&mut app, |app| size(app) == FontSize::Vh(7.5)), "{:?}", size(&app));
    for _ in 0..3 {
        app.update();
        assert_eq!(size(&app), FontSize::Vh(7.5));
    }
    app.world_mut().resource_mut::<sf_ui_bevy::UiSettings>().text_scale = 1.0;
    app.update();
    assert_eq!(size(&app), FontSize::Vh(5.0));
}
