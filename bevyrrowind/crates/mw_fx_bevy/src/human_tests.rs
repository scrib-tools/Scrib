//! The look file reaches the library, a mod's before the framework's: no window, no renderer, no Morrowind install.

use bevy_app::TaskPoolPlugin;
use bevy_time::TimePlugin;
use sf_human_bevy::HumanSettings;
use sf_tunables_bevy::TunablesPlugin;

use super::*;

/// The framework's folder, and over it a mod's `human.ron` of this text.
fn vfs(folder: &Path, text: Option<&str>) -> Arc<Vfs> {
    let layer = |id: &str, dir: &Path| sf_vfs::DirSource::scan(id, dir).expect("the folder reads");
    let mut all = Vfs::builder().mount(layer("framework", framework()));
    if let Some(text) = text {
        let file = folder.join(HumanLook::PATH);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        all = all.mount(layer("a mod", folder));
    }
    Arc::new(all.build())
}

/// The framework's base folder, beside the game's.
fn framework() -> &'static Path {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| mw_base::GAME.dir().unwrap().join("../../superfargoth/base"))
}

const MOD: &str = r#"(live: ["quux_grin"], surfaces: [], other: (color: (0.1, 0.2, 0.3), roughness: 0.4))"#;

fn live(app: &App) -> Vec<String> {
    app.world().resource::<HumanLibrary>().look().live.clone()
}

#[test]
fn a_mods_look_wins_a_saved_one_counts_and_a_bad_one_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, TunablesPlugin, GameHumanPlugin(vfs(tmp.path(), Some(MOD)), None)));
    app.update();
    assert_eq!(live(&app), ["quux_grin"]);
    assert!(!app.world().resource::<HumanSettings>().enabled, "off in the game");
    let mut saved = |text: Option<&str>, file: &str| {
        let vfs = vfs(tmp.path(), text);
        app.world_mut().write_message(DataChanged { files: vec![file.to_owned()], vfs });
        app.update();
        live(&app)
    };
    let other = MOD.replace("quux_grin", "quux_frown");
    assert_eq!(saved(Some(&other), "textures/quux.dds"), ["quux_grin"], "another file");
    assert_eq!(saved(Some(&other), HumanLook::PATH), ["quux_frown"]);
    assert_eq!(saved(Some("(live: ["), HumanLook::PATH), ["quux_frown"]);
    assert_eq!(saved(None, HumanLook::PATH), ["mouth_open"], "the mod's is gone: the framework's own");
}

/// A mod's garment is in the wardrobe, while the game runs too.
#[test]
fn a_mods_wardrobe_is_the_one_that_is_worn_from() {
    let tmp = tempfile::tempdir().unwrap();
    let text = mw_base::GAME.dir().unwrap().join("../../superfargoth/base").join(Wardrobe::PATH);
    let text = std::fs::read_to_string(text).unwrap().replace("\"shirt\"", "\"quux_vest\"");
    let app = &mut App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, TunablesPlugin, GameHumanPlugin(vfs(tmp.path(), None), None)));
    let has = |app: &App, name: &str| app.world().resource::<HumanLibrary>().wardrobe().garments.iter().any(|g| g.name == name);
    assert!(has(app, "shirt"));
    let file = tmp.path().join(Wardrobe::PATH);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    let all = Vfs::builder().mount(sf_vfs::DirSource::scan("framework", framework()).unwrap()).mount(sf_vfs::DirSource::scan("a mod", tmp.path()).unwrap());
    app.world_mut().write_message(DataChanged { files: vec![Wardrobe::PATH.to_owned()], vfs: Arc::new(all.build()) });
    app.update();
    assert!(has(app, "quux_vest") && !has(app, "shirt"));
}

/// A mod's map of joints takes the place of the framework's, while the game runs too.
#[test]
fn a_mods_joints_are_the_ones_people_are_moved_by() {
    let tmp = tempfile::tempdir().unwrap();
    let app = &mut App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, TunablesPlugin, GameHumanPlugin(vfs(tmp.path(), None), None)));
    let has = |app: &App, name: &str| app.world().resource::<HumanLibrary>().joints().bones.iter().any(|(joint, _)| joint == name);
    assert!(has(app, "left_knee") && !has(app, "quux_knee"));
    let text = std::fs::read_to_string(framework().join(JointMap::PATH)).unwrap().replace("\"left_knee\"", "\"quux_knee\"");
    let file = tmp.path().join(JointMap::PATH);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    let all = Vfs::builder().mount(sf_vfs::DirSource::scan("framework", framework()).unwrap()).mount(sf_vfs::DirSource::scan("a mod", tmp.path()).unwrap());
    app.world_mut().write_message(DataChanged { files: vec![JointMap::PATH.to_owned()], vfs: Arc::new(all.build()) });
    app.update();
    assert!(has(app, "quux_knee") && !has(app, "left_knee"));
}
