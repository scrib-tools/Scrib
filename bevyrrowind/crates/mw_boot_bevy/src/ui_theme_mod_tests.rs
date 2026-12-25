//! A made-up mod's folder with a theme and a style sheet, through the mod pipeline to the options row and the composed sheet.

use std::fs;

use bevy::prelude::*;
use mw_install::MorrowindInstall;
use mw_mods::{DEFAULT_PROFILE, Mods, MwAdapter, UserDirs, default_profile};
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin, Value};
use sf_ui::{SettingValue, SettingsStore};
use sf_ui_bevy::{UiScreenRoot, UiSettings, UiSettingsStore};
use sf_ui_css::UiCssState;
use sf_ui_screens::{OptionKind, OptionsModel, ScreenColors};

use super::*;

const KEY: &str = "ui.theme.active";

/// A default profile with a mod `id` of these files, by their paths in its folder, loaded.
pub(super) fn with_a_mod(dir: &std::path::Path, id: &str, files: &[(&str, &[u8])]) -> sf_mods::LoadedProfile {
    fs::create_dir_all(dir.join("Data Files")).unwrap();
    fs::write(dir.join("Data Files/Morrowind.esm"), "").unwrap();
    fs::write(dir.join("Morrowind.ini"), "[Game Files]\n").unwrap();
    let install = MorrowindInstall::open(dir).unwrap();
    let user = UserDirs::new(dir.join("user"));
    let root = user.mods().join(id);
    for (path, bytes) in files {
        fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        fs::write(root.join(path), bytes).unwrap();
    }
    let mut profile = default_profile(&install);
    profile.enabled.push(sf_mods::ModId::new(id).unwrap());
    profile.save(&user.profiles()).unwrap();
    let adapter = MwAdapter::new(install, vec![Arc::new(source(None))]).without_records();
    Mods::open(adapter, user, DEFAULT_PROFILE).unwrap().load(&sf_script::API_VERSION)
}

/// A default profile with the mod `dusk_pack`, loaded.
pub(super) fn with_the_mod(dir: &std::path::Path) -> sf_mods::LoadedProfile {
    let files = [
        ("assets/ui/dusk/theme.css", ":root { --mw-normal: rgb(1, 2, 3); }"),
        ("assets/ui/dusk/extra.css", ".sf-button { left: 1px; }"),
        (
            "assets/records/look.ron",
            r#"[define(kind: "ui.theme", id: "dusk", value: (name: "Dusk at sea", stylesheet: "ui/dusk/theme.css", based_on: "morrowind")),
                define(kind: "ui.theme", id: "bare", value: (name: "bare-look", stylesheet: "ui/dusk/theme.css"))]"#,
        ),
        (
            "mod.toml",
            "id = \"dusk_pack\"\nname = \"Dusk\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/look.ron\"]\n[ui]\nstyles = [\"ui/dusk/extra.css\"]\n",
        ),
    ];
    with_a_mod(dir, "dusk_pack", &files.map(|(path, text)| (path, text.as_bytes())))
}

/// The options pages of the game.
pub(super) fn options() -> UiRegistry {
    let mut options = RecordDb::new();
    sf_ui::register_kinds(&mut options).unwrap();
    let base = options.add_source("base", &[]);
    sf_records::apply_record_file(&mut options, base, &mw_base::GAME.text("ui/options.ron"), sf_records::RecordFormat::Ron).unwrap();
    UiRegistry::build(&options).0
}

pub(super) fn app(loaded: &sf_mods::LoadedProfile, stored: Option<&str>) -> App {
    let mut store = SettingsStore::new(&options());
    let mut app = App::new();
    add_source(&mut app, loaded.vfs.clone());
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), WindowPlugin::default(), ImagePlugin::default()))
        .add_plugins((bevy::image::TextureAtlasPlugin, bevy::text::TextPlugin, bevy::input::InputPlugin))
        .add_plugins((PickingPlugin, InteractionPlugin, bevy::ui::UiPlugin, TunablesPlugin))
        .init_resource::<ManualTextureViews>()
        .init_resource::<bevy::input_focus::InputFocus>()
        .init_resource::<bevy::input_focus::InputFocusVisible>()
        .init_resource::<UiRegistryRes>();
    if let Some(stored) = stored {
        store.set(KEY, SettingValue::Text(stored.into())).unwrap();
    }
    app.insert_resource(UiSettingsStore(store));
    add(&mut app, &loaded.records);
    // The game's own theme, as its `sf.tunable` record says.
    let own = loaded.records.get::<sf_tunables::presets::TunableRecord>(&KEY.into()).expect("the game names its theme").value.clone();
    set(&mut app, &own.text(), SetBy::Mod);
    if let Some(stored) = stored {
        set(&mut app, stored, SetBy::User);
    }
    app.finish();
    app.world_mut().spawn((UiScreenRoot("menu".into()), Node::default()));
    app.update();
    app.update();
    app
}

pub(super) fn set(app: &mut App, theme: &str, by: SetBy) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id(KEY).unwrap();
    tunables.set_noted(id, Value::Str(theme.into()), by, None).unwrap();
}

pub(super) fn pick(app: &mut App, theme: &str) {
    set(app, theme, SetBy::User);
    app.update();
    app.update();
}

fn css(app: &App) -> String {
    app.world().resource::<UiCssState>().composed().unwrap().css.clone()
}

/// The choices of the row `key`: id and text.
pub(super) fn choices(app: &App, key: &str) -> Vec<(String, String)> {
    let model = OptionsModel::from_settings(&options(), Some(&app.world().resource::<UiSettingsStore>().0), None);
    let row = model.pages.iter().flat_map(|p| &p.rows).find(|r| r.key == key).expect("the row");
    let OptionKind::Choice(options) = &row.kind else { panic!("{:?}", row.kind) };
    options.clone()
}

/// A mod's frame set is a folder and a record: in the list, the default as it asks to be, and the player's pick changes the sheet at once.
#[test]
fn a_mods_frame_set_is_offered_and_picked() {
    let dir = tempfile::tempdir().unwrap();
    let toml = "id = \"drift\"\nname = \"Drift\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/look.ron\"]\n";
    let row = r#"[define(kind: "ui.frames", id: "driftwood", value: (name: "Driftwood", folder: "ui/drift", prefer: 1))]"#;
    let mut loaded = with_a_mod(dir.path(), "drift", &[("mod.toml", toml.as_bytes()), ("assets/records/look.ron", row.as_bytes())]);
    loaded.vfs = Arc::new(crate::ui_frames::mount(loaded.vfs.with_top_layer(Arc::new(MemSource::new("none"))), &crate::ui_frames::sets(&loaded.records)));
    let mut app = app(&loaded, Some("golden"));
    let key = "ui.frames.active";
    let ids: Vec<_> = choices(&app, key).into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, ["default", "original", "closest", "grey", "driftwood"]);
    assert!(css(&app).contains("golden/frames/driftwood.css"), "{}", css(&app));
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id(key).unwrap();
    tunables.set_noted(id, Value::Str("original".into()), SetBy::User, None).unwrap();
    app.update();
    app.update();
    assert!(css(&app).contains("golden/frames/original.css") && !css(&app).contains("driftwood"), "{}", css(&app));
}

#[test]
fn a_mods_theme_is_offered_picked_and_left_again() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = with_the_mod(dir.path());
    let mut app = app(&loaded, Some("morrowind"));
    let ids: Vec<_> = choices(&app, KEY);
    let pair = |id: &str, label: &str| (id.to_owned(), label.to_owned());
    assert_eq!(ids, [pair("morrowind", "Theme morrowind"), pair("quiet", "Theme quiet"), pair("golden", "Theme golden"), pair("dusk", "Dusk at sea"), pair("bare", "Bare look")]);

    // The old look: one theme sheet, no ring of the framework's.
    let own = "@import url(\"sf_ui_content://ui/themes/morrowind/theme.css\") layer(theme);\n";
    let dusk = "@import url(\"sf_ui_content://ui/dusk/theme.css\") layer(theme);\n";
    let before = css(&app);
    assert!(before.ends_with(&format!("@layer sf, preset, theme, user;\n{own}")), "{before}");
    assert!(app.world().resource::<ScreenColors>().theme_shows_focus);

    pick(&mut app, "dusk");
    assert!(css(&app).ends_with(&format!("{own}{dusk}")), "{}", css(&app));
    let classes = |app: &App| app.world().resource::<UiCssState>().root_classes().to_vec();
    assert!(classes(&app).contains(&"theme-dusk".to_owned()), "{:?}", classes(&app));
    assert!(app.world().resource::<ScreenColors>().theme_shows_focus, "as its base");
    pick(&mut app, "bare");
    assert!(css(&app).ends_with(&format!("user;\n{dusk}")));
    assert!(!app.world().resource::<ScreenColors>().theme_shows_focus, "the ring is back");
    pick(&mut app, "morrowind");
    assert_eq!(css(&app), before);

    // The mod's plain sheet, as `mods::load` keeps it for the game.
    app.world_mut().resource_mut::<UiCssSheets>().mods = sf_ui_css::mods_from_profile(&loaded);
    app.update();
    assert!(css(&app).ends_with("@import url(\"sf_ui_content://ui/dusk/extra.css\") layer(mods-1-dusk_pack);\n"), "{}", css(&app));
}

#[test]
fn a_theme_that_is_gone_shows_the_games_own_and_stays_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(&with_the_mod(dir.path()), Some("gone"));
    assert_eq!(app.world().resource::<UiSettings>().theme.as_str(), "golden");
    let store = &app.world().resource::<UiSettingsStore>().0;
    assert_eq!(store.get(KEY), Some(&SettingValue::Text("gone".into())));
    assert_eq!(choices(&app, KEY).last().unwrap(), &("gone".to_owned(), "gone (not installed)".to_owned()));
}

/// What the base's record files hold, a game that starts can read too: a kind registered for the base alone is lost in play, with only a line in the log.
#[test]
fn a_loaded_game_knows_every_kind_of_the_base() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = with_the_mod(dir.path());
    let base = mw_mods::base_record_db();
    let known = loaded.records.kind_names();
    let lost: Vec<_> = base.kind_names().into_iter().filter(|kind| !known.contains(kind)).collect();
    assert!(lost.is_empty(), "{lost:?}");
}
