//! Made-up models through the real streaming, without a renderer.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use bevy::asset::UntypedHandle;
use bevy::camera::visibility::{NoCpuCulling, VisibilityPlugin, VisibilityRange};
use bevy::mesh::MeshPlugin;
use bevy::math::DVec3;
use bevy::prelude::*;
use sf_bake::{Manifest, ProductKey, Store};
use sf_cloth_bevy::sf_cloth::register_kinds;
use sf_cloth_bevy::{Cloth, ClothPlugin};
use sf_coords::{WorldPos, WorldTransform};
use sf_model::{CookSettings, Material as ModelMaterial, MeshData, Model, Node, cook};
use sf_model_bevy::{BAKED_SOURCE, BakedManifest, CookedModelAsset, baked_path, baked_source};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_vfs::VfsPath;
use sf_world::{
    IndexParams, IndexStats, MemoryIndex, ModelInfo, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldIndex, WorldspaceId,
};
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{
    ActiveWorldspace, CellScene, SceneCellCx, SceneCells, Streaming, StreamingAnchor, StreamingConfig, WorldIndexSource, WorldStreamingPlugin,
    WorldspaceRegistry, to_grid,
};

use crate::*;

const RULE: &str = r#"define(kind: "sf.cloth.parts", id: "banners", value: (models: (words: ["banner"]), parts: [(materials: Some((words: ["weave"])), cloth: "hung")])),"#;

fn ws() -> WorldspaceId {
    WorldspaceId::new("test")
}

fn id(key: &str) -> PlacementId {
    PlacementId::from_key("test", key.as_bytes())
}

/// A grid of `size` from `at`, along x and down, or a solid block as deep as wide.
fn slab(at: Vec3, size: Vec2, material: u32, solid: bool) -> MeshData {
    let mut mesh = MeshData { material, normals: Some(Vec::new()), uvs: Some(Vec::new()), ..MeshData::default() };
    for z in if solid { vec![0.0, -size.x] } else { vec![0.0] } {
        let first = u32::try_from(mesh.positions.len()).unwrap();
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            mesh.positions.push((at + Vec3::new(u * size.x, -v * size.y, z)).to_array());
            mesh.normals.as_mut().unwrap().push([0.0, 0.0, 1.0]);
            mesh.uvs.as_mut().unwrap().push([u, v]);
        }
        mesh.indices.extend([0, 2, 1, 1, 2, 3].map(|i| first + i));
    }
    if solid {
        mesh.indices.extend([0, 4, 2, 2, 4, 6, 1, 3, 5, 5, 3, 7]);
    }
    mesh
}

/// A pole and what hangs on it: one cloth, 1 m by 2 m from (0.2, 3, 0), or a block.
fn model(solid: bool) -> Model {
    let material = |name: &str| ModelMaterial { name: name.into(), ..ModelMaterial::default() };
    let meshes = vec![slab(Vec3::new(0.0, 4.0, 0.0), Vec2::new(0.1, 4.0), 0, false), slab(Vec3::new(0.2, 3.0, 0.0), Vec2::new(1.0, 2.0), 1, solid)];
    let nodes = (0..2).map(|n| Node { mesh: Some(n), ..Node::new("part") }).collect();
    Model { nodes, meshes, materials: vec![material("wood"), material("red_weave")] }
}

/// The scene draws `one` in one piece, if it is told to.
struct Scene(Arc<HashSet<PlacementId>>);

impl CellScene for Scene {
    fn acquire(&self, _: &World, _: &WorldspaceId, _: IVec3) -> Option<UntypedHandle> {
        None
    }
    fn ready(&self, _: &World, _: &WorldspaceId, _: IVec3) -> bool {
        true
    }
    fn covered(&self, _: &World, _: &WorldspaceId, _: IVec3, indexed: &[PlacementId]) -> Option<Arc<HashSet<PlacementId>>> {
        indexed.iter().any(|p| self.0.contains(p)).then(|| self.0.clone())
    }
    fn upload(&self, _: &mut World, _: &SceneCellCx<'_>) -> u64 {
        0
    }
    fn release(&self, _: &mut World, _: &WorldspaceId, _: IVec3) {}
}

fn rules(app: &mut App, rules: &str) {
    let kind = r#"define(kind: "sf.cloth.kind", id: "hung", value: (held: (edges: [Top]), weight_kg_m2: 0.3, air_grip: 1.2, flutter_deg: 20, wind_height_m: 2)),"#;
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let applied = apply_record_file(&mut db, source, &format!("[{kind}{rules}]"), RecordFormat::Ron).unwrap();
    assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    let mut library = app.world_mut().resource_mut::<ClothLibrary>();
    let mut next = library.clone();
    assert!(next.0.refill(&db).is_empty());
    library.set_if_neq(next);
    assert!(app.world_mut().resource_mut::<ClothRules>().0.refill(&db).is_empty());
}

fn app(dir: &std::path::Path, scene: &[&str]) -> App {
    let store = Store::open(dir).unwrap();
    let mut manifest = Manifest::default();
    for (path, solid) in [("made_banner_01.mdl", false), ("solid_banner.mdl", true), ("made_sign.mdl", false)] {
        let cooked = cook(&model(solid), &CookSettings::default()).unwrap().to_bytes();
        manifest.products.insert(ProductKey::new("mesh.cook", path), store.put(&cooked, true).unwrap());
    }
    let place = |key: &str, model: &str, x: f64, scale: Vec3| Placement {
        id: id(key),
        base: RecordRef::new("thing", key),
        model: Some(VfsPath::new(model).unwrap()),
        transform: WorldTransform { pos: WorldPos::from_f64(DVec3::new(x, 1.0, 10.0)), rotation: Quat::from_rotation_y(1.0), scale },
        class: PlacementClass::Static,
        flags: PlacementFlags::empty(),
    };
    let placements = vec![
        place("one", "made_banner_01.mdl", 10.0, Vec3::splat(1.5)),
        place("two", "made_banner_01.mdl", 14.0, Vec3::splat(1.5)),
        place("stretched", "made_banner_01.mdl", 18.0, Vec3::new(1.0, 2.0, 1.0)),
        place("solid", "solid_banner.mdl", 22.0, Vec3::ONE),
        place("sign", "made_sign.mdl", 26.0, Vec3::ONE),
    ];
    let info = |_: &VfsPath| Some(ModelInfo { min: Vec3::new(0.0, 0.0, -1.0), max: Vec3::new(1.2, 4.0, 0.0), bytes: 5_000, lod_distance: 0.0 });
    let params = IndexParams { far_min_radius: f32::MAX, ..IndexParams::default() };
    let (pages, _) = sf_world::build_pages(&params, placements, &info);
    let directory = sf_world::build_directory(ws(), &params, &pages);
    let mut index = MemoryIndex::new();
    index.insert(&WorldIndex { directory, pages, stats: IndexStats::default() });
    let mut app = App::new();
    app.register_asset_source(BAKED_SOURCE, baked_source(store, BakedManifest::new(manifest), BTreeMap::from([("mesh.cook".to_owned(), "sfmesh".to_owned())])));
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), MeshPlugin, TunablesPlugin))
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_asset::<Shader>()
        .add_plugins((WorldStreamingPlugin { config: StreamingConfig::default() }, ClothPlugin, ClothWorldPlugin))
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(ActiveWorldspace(Some(ws())));
    if !scene.is_empty() {
        app.insert_resource(SceneCells(Some(Arc::new(Scene(Arc::new(scene.iter().map(|k| id(k)).collect()))))));
    }
    app.finish();
    app.cleanup();
    rules(&mut app, RULE);
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws()).root;
    let (cell, transform) = to_grid(WorldPos::from_f64(DVec3::new(0.0, 2.0, 0.0)));
    app.world_mut().spawn((cell, transform, StreamingAnchor::visual(), FloatingOrigin, ChildOf(root)));
    app
}

/// Until the streaming and the cloth have nothing left to do. In no frame is anything drawn twice or not at all.
fn run(app: &mut App) {
    let mut idle = 0;
    for _ in 0..5000 {
        app.update();
        for key in ["one", "two"] {
            let (own, cloths) = (own(app, key), cloths(app, key));
            let shown = own.iter().filter(|(m, seen)| m == "red_weave" && *seen).count();
            assert!(shown == 0 && cloths == 1 || cloths == 0 && (own.is_empty() || shown > 0), "{key}: {own:?}, {cloths} cloths");
        }
        let quiet = app.world().resource::<Streaming>().is_idle() && !app.world().resource::<WorldCloth>().busy(None);
        idle = if quiet { idle + 1 } else { 0 };
        if idle > 40 {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("never idle");
}

fn switch(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    run(app);
}

/// The model's own parts of a placement: material, and whether it is shown.
fn own(app: &mut App, key: &str) -> Vec<(String, bool)> {
    let mut q = app.world_mut().query::<(&LodPart, &Mesh3d, Option<&Visibility>)>();
    q.iter(app.world())
        .filter(|(part, ..)| part.chain.of().is_some_and(|of| of.placement == id(key)))
        .map(|(part, mesh, seen)| {
            let n = part.chain.template().lods[usize::from(part.level)].parts.iter().position(|(m, _)| *m == mesh.0).unwrap();
            (["wood", "red_weave"][n].to_owned(), seen != Some(&Visibility::Hidden))
        })
        .collect()
}

/// The cloths of a placement that are drawn.
fn cloths(app: &mut App, key: &str) -> usize {
    app.world_mut().query::<(&Draped, &Hung, &Mesh3d)>().iter(app.world()).filter(|(d, hung, _)| d.placement() == id(key) && hung.drawn()).count()
}

fn all_cloths(app: &mut App) -> usize {
    app.world_mut().query::<&Cloth>().iter(app.world()).count()
}

#[test]
fn bevy_picks_the_loader_by_the_type_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(dir.path(), &[]);
    let server = app.world().resource::<AssetServer>().clone();
    let path = || baked_path("mesh.cook", "made_banner_01.mdl", Some("sfmesh"));
    let (theirs, ours) = (server.load::<CookedModelAsset>(path()), server.load::<model::ClothModel>(path()));
    for _ in 0..500 {
        app.update();
        std::thread::sleep(Duration::from_millis(1));
        if server.is_loaded(&theirs) && server.is_loaded(&ours) {
            break;
        }
    }
    assert!(app.world().resource::<Assets<CookedModelAsset>>().get(&theirs).is_some_and(|m| !m.lods.is_empty()));
    assert!(app.world().resource::<Assets<model::ClothModel>>().get(&ours).is_some());
}

#[test]
fn a_hidden_part_is_hidden_where_the_graphics_card_culls_too() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), MeshPlugin, TransformPlugin, VisibilityPlugin));
    let part = app.world_mut().spawn((Transform::default(), Visibility::Inherited, NoCpuCulling)).id();
    let seen = |app: &mut App| {
        app.update();
        app.world().get::<ViewVisibility>(part).unwrap().get()
    };
    assert!(seen(&mut app));
    app.world_mut().entity_mut(part).insert(Visibility::Hidden);
    assert!(!seen(&mut app), "the extraction drops a mesh whose ViewVisibility is off");
    app.world_mut().entity_mut(part).insert(Visibility::Inherited);
    assert!(seen(&mut app));
}

#[test]
fn a_banner_hangs_in_place_of_the_models_and_comes_and_goes_with_the_switch() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(dir.path(), &[]);
    run(&mut app);
    assert_eq!((all_cloths(&mut app), own(&mut app, "one").len()), (0, 2), "off");
    for _ in 0..2 {
        switch(&mut app, "cloth.enabled", "true");
        assert_eq!((cloths(&mut app, "one"), cloths(&mut app, "two"), all_cloths(&mut app)), (1, 1, 2));
        for (key, weave) in [("one", false), ("stretched", true), ("solid", true), ("sign", true)] {
            let mut own = own(&mut app, key);
            own.sort();
            assert_eq!(own, [("red_weave".to_owned(), weave), ("wood".to_owned(), true)], "{key}");
        }
        let hung: Vec<_> = app.world_mut().query::<(&Cloth, &Mesh3d, &GlobalTransform, &VisibilityRange)>().iter(app.world()).map(|(c, m, at, r)| (c.clone(), m.0.clone(), *at, r.clone())).collect();
        assert_eq!(hung[0].1, hung[1].1, "one mesh for both");
        let fit = hung[0].0.piece.as_ref().unwrap().fit;
        assert!((fit.size.0 - 1.0).abs() < 1e-2 && (fit.size.1 - 2.0).abs() < 1e-2, "{fit:?}");
        // Where the model has its corner: the camera is the origin's reference, so by the pole's own place.
        let poles: Vec<GlobalTransform> = app.world_mut().query_filtered::<&GlobalTransform, With<OwnPart>>().iter(app.world()).copied().collect();
        assert!(hung.iter().all(|(_, _, at, range)| poles.contains(at) && range.end_margin.end > 10.0));
        assert!(fit.corner.distance(Vec3::new(0.2, 3.0, 0.0)).min(fit.corner.distance(Vec3::new(1.2, 3.0, 0.0))) < 1e-2, "{fit:?}");
        switch(&mut app, "cloth.enabled", "false");
        assert_eq!(all_cloths(&mut app), 0);
        assert!(own(&mut app, "one").iter().all(|(_, seen)| *seen));
        assert_eq!(app.world().resource::<WorldCloth>().held(), [0, 0, 0]);
    }
}

#[test]
fn another_rule_or_setting_hangs_anew() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(dir.path(), &[]);
    switch(&mut app, "cloth.enabled", "true");
    assert_eq!(all_cloths(&mut app), 2);
    rules(&mut app, &RULE.replace("\"banner\"", "\"sign\""));
    run(&mut app);
    assert_eq!((cloths(&mut app, "sign"), all_cloths(&mut app)), (1, 1));
    rules(&mut app, RULE);
    run(&mut app);
    assert_eq!(all_cloths(&mut app), 2);
    switch(&mut app, "cloth.parts.smallest_m", "1.5");
    assert_eq!(all_cloths(&mut app), 0, "a metre wide is too small now");
    assert!(own(&mut app, "one").iter().all(|(_, seen)| *seen));
}

#[test]
fn what_the_scene_draws_becomes_an_entity_only_with_its_cloth_made() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(dir.path(), &["one", "two", "stretched", "solid", "sign"]);
    run(&mut app);
    assert!(own(&mut app, "one").is_empty(), "the scene draws it");
    app.world_mut().write_message(SetTunable::new("cloth.enabled", "true", SetBy::Console));
    while own(&mut app, "one").is_empty() {
        app.update();
        let made = app.world().resource::<Assets<Mesh>>().iter().any(|(_, m)| m.contains_attribute(sf_cloth_bevy::ATTRIBUTE_CLOTH));
        assert!(made || own(&mut app, "one").is_empty());
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(cloths(&mut app, "one"), 1, "in the frame its entity came");
    run(&mut app);
    assert_eq!(all_cloths(&mut app), 2);
    for key in ["stretched", "solid", "sign"] {
        assert!(own(&mut app, key).is_empty(), "{key} is left to the scene");
    }
}

#[test]
fn an_unload_and_a_removal_leave_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(dir.path(), &[]);
    switch(&mut app, "cloth.enabled", "true");
    let parts: Vec<Entity> = app.world_mut().query::<(Entity, &OwnPart, &LodPart)>().iter(app.world()).filter(|(_, _, p)| p.chain.of().unwrap().placement == id("two")).map(|(e, ..)| e).collect();
    assert_eq!(parts.len(), 2);
    for part in parts {
        app.world_mut().despawn(part);
    }
    run(&mut app);
    assert_eq!((cloths(&mut app, "one"), all_cloths(&mut app)), (1, 1), "the other stays");
    let camera = app.world_mut().query_filtered::<Entity, With<FloatingOrigin>>().single(app.world()).unwrap();
    app.world_mut().entity_mut(camera).insert(to_grid(WorldPos::from_f64(DVec3::new(50_000.0, 2.0, 0.0))));
    run(&mut app);
    run(&mut app);
    assert_eq!((all_cloths(&mut app), app.world().resource::<WorldCloth>().held()), (0, [0, 0, 0]));
    let left = app.world().resource::<Assets<Mesh>>().iter().filter(|(_, m)| m.contains_attribute(sf_cloth_bevy::ATTRIBUTE_CLOTH)).count();
    assert_eq!(left, 0, "the meshes went too");
}

#[test]
fn it_reaches_as_far_as_its_model_after_a_live_change() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(dir.path(), &[]);
    switch(&mut app, "cloth.enabled", "true");
    let ends = |app: &mut App| -> Vec<f32> {
        let chains: Vec<_> = app.world_mut().query_filtered::<&LodPart, With<OwnPart>>().iter(app.world()).map(|p| p.chain.whole_range().unwrap()).collect();
        let ranges: Vec<_> = app.world_mut().query_filtered::<&VisibilityRange, With<Draped>>().iter(app.world()).cloned().collect();
        assert!(ranges.iter().all(|r| chains.contains(r)));
        ranges.iter().map(|r| r.end_margin.end).collect()
    };
    let before = ends(&mut app);
    let screen = app.world().resource::<Streaming>().config().lod;
    app.world_mut().resource_mut::<Streaming>().set_lod_screen(sf_model::LodScreen { bias: screen.bias * 0.25, ..screen });
    run(&mut app);
    let after = ends(&mut app);
    assert!(before.len() == 2 && after.len() == 2 && after[0] < before[0], "{before:?} {after:?}");
}

/// While cloth is off no system of this crate runs: they leave their only trace, the observer, away.
#[test]
fn nothing_runs_while_cloth_is_off() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app(dir.path(), &[]);
    run(&mut app);
    let before = app.world().resource_ref::<WorldCloth>().last_changed();
    for _ in 0..5 {
        app.update();
    }
    let state = app.world().resource_ref::<WorldCloth>();
    assert!(!state.is_watching() && state.held() == [0, 0, 0] && state.last_changed() == before);
}
