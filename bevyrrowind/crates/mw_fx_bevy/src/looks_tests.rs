//! The file of looks reaches the drawing, a mod's before the framework's: no window, no renderer, no Morrowind install.

use std::path::Path;

use bevy_app::TaskPoolPlugin;
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_time::TimePlugin;
use sf_skin_bevy::BodySettings;
use sf_tunables_bevy::TunablesPlugin;

use super::*;

/// The framework's folder, and over it a mod's file of this text.
fn vfs(folder: &Path, text: Option<&str>) -> Arc<Vfs> {
    let layer = |id: &str, dir: &Path| sf_vfs::DirSource::scan(id, dir).expect("the folder reads");
    let mut all = Vfs::builder().mount(layer("framework", &mw_base::GAME.dir().unwrap().join("../../superfargoth/base")));
    if let Some(text) = text {
        let file = folder.join(Looks::PATH);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        all = all.mount(layer("a mod", folder));
    }
    Arc::new(all.build())
}

const MOD: &str = r#"{"quux-fur": Hair((tone: None, along: U, roughness: 0.3, shifts: (0.0, 0.1), sharpness: 50.0, through: 0.5, uneven: 0.0))}"#;

#[test]
fn a_mods_looks_win_saved_ones_count_and_bad_ones_change_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, AssetPlugin::default(), TunablesPlugin)).init_asset::<bevy_image::Image>();
    app.add_plugins(GameLooksPlugin(vfs(tmp.path(), Some(MOD))));
    let has = |app: &App, name: &str| app.world().resource::<BodyLooks>().0.0.contains_key(name);
    assert!(has(&app, "quux-fur") && !has(&app, "skin"), "the mod's file takes the framework's place");
    assert!(!app.world().resource::<BodySettings>().enabled, "off in the game");
    let mut saved = |text: Option<&str>, file: &str, name: &str| {
        let vfs = vfs(tmp.path(), text);
        app.world_mut().write_message(DataChanged { files: vec![file.to_owned()], vfs });
        app.world_mut().run_system_cached(reload).unwrap();
        has(&app, name)
    };
    let other = MOD.replace("quux-fur", "quux-mane");
    assert!(saved(Some(&other), "textures/quux.dds", "quux-fur"), "another file");
    assert!(saved(Some(&other), Looks::PATH, "quux-mane"));
    assert!(saved(Some("{\"x\": "), Looks::PATH, "quux-mane"));
}
