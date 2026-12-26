//! The files reach the library and the library the pool: no window, no renderer, no Morrowind install.

use std::fs;
use std::path::{Path, PathBuf};

use bevy_app::TaskPoolPlugin;
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_camera::Camera3d;
use bevy_image::{CompressedImageFormats, Image, ImageLoader};
use bevy_mesh::Mesh;
use bevy_shader::Shader;
use bevy_time::TimePlugin;
use mw_install::MorrowindInstall;
use mw_mods::{DEFAULT_PROFILE, Mods, MwAdapter, UserDirs, base_record_db, default_profile};
use sf_coords::WorldPos;
use sf_fx_bevy::sf_fx::{EffectDef, KIND};
use sf_fx_bevy::{FxKey, FxPlace, FxRequest, FxSettings, FxStats, PlayFx};
use sf_mods::ModId;
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_render_order_bevy::EyeMedium;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::big_space::prelude::*;
use sf_world_bevy::{WorldspaceId, WorldspaceRoot, to_grid, world_grid};

use super::*;

const EYE: WorldPos = WorldPos::ORIGIN;

/// The folder the pictures of effects are named in (`framework/fx/...`).
fn pictures() -> PathBuf {
    mw_base::GAME.dir().unwrap().join("../../superfargoth/base")
}

/// The game's plugin over `db`, with an eye in a world. The pictures are read: an effect whose picture failed does not start again.
fn game(db: Option<Arc<RecordDb>>) -> App {
    let mut app = App::new();
    let files = AssetPlugin { file_path: pictures().to_string_lossy().into_owned(), ..Default::default() };
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, files, sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins, TunablesPlugin))
        .init_asset::<Image>()
        .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
        .init_asset::<Mesh>()
        .init_asset::<Shader>()
        .add_plugins(GameFxPlugin(db));
    let world = app.world_mut();
    let root = world.spawn((BigSpaceRootBundle { grid: world_grid(), ..Default::default() }, WorldspaceRoot { id: WorldspaceId::new("here"), layer: 1 })).id();
    world.spawn((FloatingOrigin, Camera3d::default(), to_grid(EYE), ChildOf(root)));
    app
}

fn tune(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
    app.update();
}

/// How many emitters run once `id` was asked for, under a key of its own.
fn play(app: &mut App, id: &str) -> usize {
    app.world_mut().write_message(FxRequest::Play(PlayFx { key: Some(FxKey(1)), ..PlayFx::new(RecordId::new(id), FxPlace::World(EYE)) }));
    app.update();
    app.world().resource::<FxStats>().running
}

fn effect(life: &str) -> String {
    format!("[define(kind: \"{KIND}\", id: \"made_up_puff\", value: (emitters: [(spawn: Rate(10.0), life_s: ({life}), size_m: [(0.0, 0.1)], color: [(0.0, (1.0, 1.0, 1.0, 1.0))])]))]")
}

/// Another reload, as `mw_boot_bevy::hot_reload` announces it.
fn reloaded(app: &mut App, db: RecordDb, errors: Vec<String>) {
    app.insert_resource(LiveRecords(Arc::new(db)));
    app.world_mut().write_message(RecordsChanged { files: Vec::new(), errors });
    app.update();
}

fn life(app: &App) -> Option<f32> {
    app.world().resource::<FxLibrary>().0.get(&RecordId::new("made_up_puff")).map(|e| e.emitters[0].life_s.0)
}

fn with(text: &str) -> RecordDb {
    let mut db = base_record_db();
    let source = db.add_source("other", &[]);
    let applied = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    db
}

#[test]
fn every_shipped_file_is_a_playable_effect() {
    let mut app = game(None);
    tune(&mut app, "fx.enabled", "true");
    let files = mw_base::GAME.files("records/fx/", "ron");
    assert!(files.len() >= 2, "{files:?}");
    for file in files {
        let mut db = RecordDb::new();
        sf_fx_bevy::sf_fx::register_kinds(&mut db).unwrap();
        let source = db.add_source("file", &[]);
        let applied = apply_record_file(&mut db, source, &mw_base::GAME.text(&file), RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{file}: {:?}", applied.errors);
        let effects: Vec<(RecordId, usize, bool)> = db.iter::<EffectDef>().map(|(id, def)| {
            assert_eq!(def.check(), Ok(()), "{file}: {}", id.as_str());
            for picture in def.emitters.iter().filter_map(|e| e.texture.as_ref()) {
                assert!(pictures().join(picture).is_file(), "{file}: there is no picture {picture}");
            }
            (id.clone(), def.emitters.len(), def.below())
        }).collect();
        assert!(!effects.is_empty(), "{file} holds no effect");
        for (id, emitters, below) in effects {
            // What lives under water starts only while the eye is in it.
            if below {
                assert_eq!(play(&mut app, id.as_str()), 0, "{file}: {} waits for an eye under water", id.as_str());
                app.insert_resource(EyeMedium::default());
            }
            assert_eq!(play(&mut app, id.as_str()), emitters, "{file}: {} starts", id.as_str());
            app.world_mut().remove_resource::<EyeMedium>();
            tune(&mut app, "fx.enabled", "false");
            tune(&mut app, "fx.enabled", "true");
        }
    }
}

/// An install that is only a name: the plugin file is not read before its records are, and an empty one is an issue, not a stop.
fn install(dir: &Path) -> MorrowindInstall {
    fs::create_dir_all(dir.join("Data Files")).unwrap();
    fs::write(dir.join("Data Files/Morrowind.esm"), "").unwrap();
    MorrowindInstall::open(dir).unwrap()
}

/// Through the real loader: a folder in the player's mods, its `records/`, a name no code knows.
#[test]
fn a_mods_new_file_is_a_playable_effect() {
    let dir = tempfile::tempdir().unwrap();
    let (install, user) = (install(dir.path()), UserDirs::new(dir.path().join("user")));
    let root = user.mods().join("my_mod");
    fs::create_dir_all(root.join("assets/records/fx")).unwrap();
    fs::write(root.join("assets/records/fx/anything.ron"), effect("1.0, 2.0")).unwrap();
    let manifest = "id = \"my_mod\"\nname = \"Mine\"\nversion = \"1.0.0\"\ndescription = \"test\"\n[content]\nassets = [\"assets\"]\nrecords = [\"records/\"]\n";
    fs::write(root.join("mod.toml"), manifest).unwrap();
    let mut profile = default_profile(&install);
    profile.enabled.push(ModId::new("my_mod").unwrap());
    profile.save(&user.profiles()).unwrap();
    let loaded = Mods::open(MwAdapter::new(install, Vec::new()), user, DEFAULT_PROFILE).unwrap().load(&semver::Version::new(0, 1, 0));

    let mut app = game(Some(Arc::new(loaded.records)));
    tune(&mut app, "fx.enabled", "true");
    assert_eq!((life(&app), play(&mut app, "made_up_puff"), play(&mut app, "no_such_effect")), (Some(1.0), 1, 1));
    assert!(app.world().resource::<FxLibrary>().0.len() > 2, "beside the shipped ones");
}

#[test]
fn a_bad_file_leaves_the_last_good_one() {
    let mut app = game(Some(Arc::new(with(&effect("1.0, 2.0")))));
    reloaded(&mut app, with(&effect("3.0, 4.0")), Vec::new());
    assert_eq!(life(&app), Some(3.0), "a good file is taken");
    reloaded(&mut app, with(&effect("5.0, -1.0")), Vec::new());
    assert_eq!(life(&app), Some(3.0), "it parses and is refused");
    reloaded(&mut app, base_record_db(), vec!["records/fx/anything.ron: 1:7 expected ...".to_owned()]);
    assert_eq!(life(&app), Some(3.0), "it does not parse: its record is missing");
    app.world_mut().clear_trackers();
    reloaded(&mut app, with(&effect("3.0, 4.0")), Vec::new());
    assert!(!app.world().is_resource_changed::<FxLibrary>(), "the same again is no change");
    reloaded(&mut app, base_record_db(), Vec::new());
    assert_eq!(life(&app), None, "taken out of the file, it is gone");
}

#[test]
fn on_in_the_game_and_the_tunable_stops_it() {
    let mut app = game(Some(Arc::new(with(&effect("1.0, 2.0")))));
    app.update();
    assert!(app.world().resource::<FxSettings>().enabled);
    tune(&mut app, "fx.enabled", "false");
    assert_eq!(play(&mut app, "made_up_puff"), 0);
    tune(&mut app, "fx.enabled", "true");
    assert_eq!(app.world().resource::<FxStats>().running, 0, "what was asked for while it was off does not start later");
    assert_eq!(play(&mut app, "made_up_puff"), 1);
    tune(&mut app, "fx.enabled", "false");
    assert_eq!(app.world().resource::<FxStats>().running, 0);
}

/// Over the loaded base records, as the game has them: no spell names an effect that is not there, or one that would never end.
#[test]
fn every_effect_a_shipped_spell_names_is_shipped() {
    use sf_fx_bevy::sf_fx::{DEFAULT, NOTHING, SpellFx, SpellPart};
    let db = base_record_db();
    let parts = [SpellPart::Cast, SpellPart::Trail, SpellPart::Burst, SpellPart::Hit];
    let spells: Vec<_> = db.iter::<SpellFx>().collect();
    assert!(spells.len() > 1, "the default and one of its own");
    for (spell, record) in spells {
        for part in parts {
            let Some(id) = record.get(part).filter(|id| id.as_str() != NOTHING) else { continue };
            let effect = db.get::<EffectDef>(id).unwrap_or_else(|| panic!("{} {part:?}: no effect {}", spell.as_str(), id.as_str()));
            assert!(part == SpellPart::Trail || effect.ends(), "{} {part:?}: {} never ends", spell.as_str(), id.as_str());
        }
    }
    let default = RecordId::new(DEFAULT);
    let all: std::collections::BTreeSet<_> = parts.iter().filter_map(|p| SpellFx::effect(&db, &default, *p)).collect();
    assert_eq!(all.len(), parts.len(), "a bolt that strikes somebody bursts and hits: two pictures, not one twice");
}

/// As for the spells: no hit feel row names an effect that is not there, or one that would never end.
#[test]
fn every_effect_a_shipped_hit_names_is_shipped() {
    use sf_combat::HitFeelRowDef;
    use sf_fx_bevy::sf_fx::NOTHING;
    let db = base_record_db();
    let named: Vec<_> = db.iter::<HitFeelRowDef>().filter_map(|(id, r)| Some((id, r.feel.vfx.as_ref()?))).filter(|(_, v)| *v != NOTHING).collect();
    assert!(!named.is_empty());
    for (row, vfx) in named {
        let effect = db.get::<EffectDef>(&RecordId::new(vfx)).unwrap_or_else(|| panic!("{}: no effect {vfx}", row.as_str()));
        assert!(effect.ends(), "{}: {vfx} never ends", row.as_str());
    }
}

/// As for the spells: no surface names an effect that is not there, or one that would never end; and the default has one.
#[test]
fn every_effect_a_shipped_surface_names_is_shipped() {
    use sf_fx_bevy::sf_fx::{DEFAULT, NOTHING, SurfaceFx};
    let db = base_record_db();
    assert!(SurfaceFx::hit(&db, DEFAULT).is_some());
    let named: Vec<_> = db.iter::<SurfaceFx>().filter_map(|(id, r)| Some((id, r.hit.as_ref()?))).filter(|(_, v)| v.as_str() != NOTHING).collect();
    assert!(named.len() > 1, "the default and one of its own");
    for (surface, hit) in named {
        let effect = db.get::<EffectDef>(hit).unwrap_or_else(|| panic!("{}: no effect {}", surface.as_str(), hit.as_str()));
        assert!(effect.ends(), "{}: {} never ends", surface.as_str(), hit.as_str());
    }
}

/// As for the spells: no splash names an effect that is not there, or one that would never end.
#[test]
fn every_effect_a_shipped_splash_names_is_shipped() {
    use sf_fx_bevy::sf_fx::{NOTHING, WaterFx};
    let db = base_record_db();
    assert!(WaterFx::of(&db).is_some_and(|fx| !fx.splash.is_empty()));
    for (id, water) in db.iter::<WaterFx>() {
        for step in water.splash.iter().filter(|s| s.effect.as_str() != NOTHING) {
            let effect = db.get::<EffectDef>(&step.effect).unwrap_or_else(|| panic!("{}: no effect {}", id.as_str(), step.effect.as_str()));
            assert!(effect.ends(), "{}: {} never ends", id.as_str(), step.effect.as_str());
        }
    }
}

/// What a kind of tree sheds is a file: taken at the start and at a reload, one that names no effect is refused.
#[test]
fn what_a_tree_sheds_is_a_file() {
    use sf_fx_bevy::sf_fx::{SHED_KIND, Sheds};
    let file = |effect: &str, per_s: f32| {
        let puff = self::effect("1.0, 2.0");
        with(&format!("{}, define(kind: \"{SHED_KIND}\", id: \"made_up_tree\", value: (effect: \"{effect}\", per_s: {per_s:?}))]", puff.strip_suffix(']').expect("a list")))
    };
    let per_s = |app: &App| app.world().resource::<Sheds>().get(&RecordId::new("made_up_tree")).map(|k| (k.shed.per_s, k.rate_per_s));
    let mut app = game(Some(Arc::new(file("made_up_puff", 2.0))));
    assert_eq!(per_s(&app), Some((2.0, 10.0)));
    reloaded(&mut app, file("made_up_puff", 3.0), Vec::new());
    assert_eq!(per_s(&app), Some((3.0, 10.0)));
    reloaded(&mut app, file("no_such_effect", 4.0), Vec::new());
    assert_eq!(per_s(&app), Some((3.0, 10.0)), "the last good one stays");
}
