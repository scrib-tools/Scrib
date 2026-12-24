//! The kinds of cloth in files reach what hangs: no window, no renderer, no Morrowind install.

use bevy_app::TaskPoolPlugin;
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_image::Image;
use bevy_mesh::Mesh;
use bevy_shader::Shader;
use bevy_time::TimePlugin;
use bevy_transform::TransformPlugin;
use mw_mods::base_record_db;
use sf_cloth_bevy::Hung;
use sf_cloth_bevy::sf_cloth::{ClothKind, ClothParts, ENABLED, KIND};
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;

fn game(db: Option<Arc<RecordDb>>) -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, AssetPlugin::default(), TransformPlugin, TunablesPlugin))
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<Shader>()
        .add_plugins(GameClothPlugin(db));
    app
}

fn on(app: &mut App) {
    app.world_mut().write_message(SetTunable::new("cloth.enabled", "true", SetBy::Console));
    app.update();
    app.update();
}

/// The builtin records and one kind more, `size` wide.
fn with(size: &str) -> RecordDb {
    let text = format!("[define(kind: \"{KIND}\", id: \"made_up_rag\", value: (size_m: ({size}, 1.0), held: (edges: [Top]), weight_kg_m2: 0.2, air_grip: 1.0, flutter_deg: 20, wind_height_m: 2))]");
    let mut db = base_record_db();
    let source = db.add_source("other", &[]);
    let applied = apply_record_file(&mut db, source, &text, RecordFormat::Ron).unwrap();
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    db
}

fn reloaded(app: &mut App, db: RecordDb, errors: Vec<String>) {
    app.insert_resource(LiveRecords(Arc::new(db)));
    app.world_mut().write_message(RecordsChanged { files: Vec::new(), errors });
    app.update();
}

fn width(app: &App) -> Option<f32> {
    app.world().resource::<ClothLibrary>().0.get(&RecordId::new("made_up_rag")).and_then(|k| Some(k.size_m?.0))
}

fn drawn(app: &App, cloth: Entity) -> bool {
    app.world().get::<Hung>(cloth).is_some_and(Hung::drawn)
}

/// Each file of `records/cloth/`, one by one, is a kind that hangs or a rule whose kinds there are, and nothing hangs while the switch is off, as in the game.
#[test]
fn every_shipped_file_is_a_kind_that_hangs() {
    assert!(!ENABLED.default_value(), "off in the game");
    let mut app = game(None);
    let files = mw_base::GAME.files("records/cloth/", "ron");
    assert!(files.len() >= 4, "{files:?}");
    let (all, mut cloths, mut rules) = (base_record_db(), Vec::new(), 0);
    for file in files {
        let mut db = RecordDb::new();
        sf_cloth_bevy::sf_cloth::register_kinds(&mut db).unwrap();
        let source = db.add_source("file", &[]);
        let applied = apply_record_file(&mut db, source, &mw_base::GAME.text(&file), RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{file}: {:?}", applied.errors);
        let kinds: Vec<RecordId> = db.iter::<ClothKind>().map(|(id, _)| id.clone()).collect();
        for (id, rule) in db.iter::<ClothParts>() {
            assert_eq!(rule.check(), Ok(()), "{file}: {id:?}");
            for part in &rule.parts {
                assert!(all.iter::<ClothKind>().any(|(kind, _)| *kind == part.cloth), "{file}: no kind {:?}", part.cloth);
            }
            rules += 1;
        }
        assert!(!kinds.is_empty() || db.iter::<ClothParts>().next().is_some(), "{file} holds no kind and no rule");
        cloths.extend(kinds.into_iter().map(|id| (file.clone(), app.world_mut().spawn(Cloth::new(id)).id())));
    }
    assert!(rules > 0);
    app.update();
    assert!(cloths.iter().all(|(_, c)| !drawn(&app, *c)));
    on(&mut app);
    for (file, cloth) in cloths {
        assert!(drawn(&app, cloth), "{file}");
        assert_eq!(app.world().get::<LampShadowMobility>(cloth), Some(&LampShadowMobility::Movable), "the lamps' shadows follow it");
        assert!(app.world().get::<MovesInPlace>(cloth).is_some(), "the sun's too");
    }
}

#[test]
fn a_saved_file_reaches_what_hangs_and_a_bad_one_does_not() {
    let mut app = game(Some(Arc::new(base_record_db())));
    let rag = app.world_mut().spawn(Cloth::new(RecordId::new("made_up_rag"))).id();
    on(&mut app);
    assert!((width(&app), drawn(&app, rag)) == (None, false), "no such kind");
    reloaded(&mut app, with("1.0"), Vec::new());
    assert!((width(&app), drawn(&app, rag)) == (Some(1.0), true), "one more file");
    reloaded(&mut app, with("2.0"), Vec::new());
    assert_eq!(width(&app), Some(2.0));
    reloaded(&mut app, with("-1.0"), Vec::new());
    assert_eq!(width(&app), Some(2.0), "it parses and is refused");
    reloaded(&mut app, base_record_db(), vec!["records/cloth/made_up.ron: 1:7 expected ...".to_owned()]);
    assert!((width(&app), drawn(&app, rag)) == (Some(2.0), true), "it does not parse: its record is missing");
}

/// The shipped rules by made-up names of the kind a model may have, and a rule in a reloaded file.
#[test]
fn the_shipped_rules_go_by_whole_words() {
    let app = game(Some(Arc::new(base_record_db())));
    let rules = &app.world().resource::<ClothRules>().0;
    let kind = |model: &str, texture: &str| rules.of(model)?.part("", Some(texture)).map(|p| p.cloth.as_str().to_owned());
    assert_eq!(kind("m/made_up_banner_01.nif", "tx_banner_x.dds").as_deref(), Some("banner"));
    assert_eq!(kind("m/made_up_flag.nif", "tx_flag_x.dds").as_deref(), Some("flag"));
    assert_eq!(kind("m/made_up_banner_01.nif", "tx_wood.dds"), None, "the pole stays the model's");
    assert_eq!(kind("m/made_up_flagon.nif", "tx_flag_x.dds"), None, "a whole word only");
}
