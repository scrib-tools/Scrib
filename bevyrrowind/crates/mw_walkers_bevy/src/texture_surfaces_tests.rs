//! A made-up bake through the shape source the game's physics adds: two squares side by side in one mesh, `tx_zorp` and `tx_goo`.

use std::sync::Arc;

use bevy_app::App;
use bevy_math::{Affine3A, Quat, Vec3};
use sf_bake::ProductKey;
use sf_controller::{CollisionBuilder, ProbeQuery, SurfaceId, SurfaceNames};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics::{BodyDesc, Layer, MeshShape, PhysicsParams, PhysicsWorld, ShapeRef};
use sf_physics_bevy::PhysicsShapeSource;
use sf_records::{RecordFormat, apply_record_file};

use super::*;

fn words(list: &[(&str, &str)]) -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    mw_world::item_surfaces::register_kinds(&mut db).unwrap();
    sf_controller::register_surface_kinds(&mut db).unwrap();
    let define = |(id, surface): &(&str, &str)| format!("define(kind: \"sf.surface.texture\", id: {id:?}, value: (surface: {surface:?})),");
    let src = db.add_source("test", &[]);
    let outcome = apply_record_file(&mut db, src, &format!("[{}]", list.iter().map(define).collect::<String>()), RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    Arc::new(db)
}

/// The floor from x = -4 to 4 at height 0, its half below 0 and the one above of other textures, and its sheet.
fn floor() -> (CollisionMesh, SurfaceSheet) {
    let (mut builder, mut names) = (CollisionBuilder::new(1e-3), SurfaceNames::default());
    for (x, texture) in [(-4.0, "tx_zorp"), (0.0, "tx_goo")] {
        let corners = [[x, 0.0, -2.0], [x, 0.0, 2.0], [x + 4.0, 0.0, 2.0], [x + 4.0, 0.0, -2.0]];
        builder.add(&corners, &[0, 1, 2, 0, 2, 3], Affine3A::IDENTITY, names.id(texture));
    }
    let mut mesh = builder.finish();
    let sheet = SurfaceSheet::take("made up", &names, &mut mesh);
    (mesh, sheet)
}

struct Game {
    app: App,
    _bake: tempfile::TempDir,
}

impl Game {
    /// Models baked with these bytes for a sheet; `None`: a bake from before there were any.
    fn new(models: &[(&str, Option<Vec<u8>>)], db: Arc<RecordDb>) -> Self {
        let bake = tempfile::tempdir().unwrap();
        let store = Store::open(bake.path()).unwrap();
        let mut manifest = Manifest::default();
        let mut put = |step: &str, model: &str, bytes: &[u8]| {
            manifest.products.insert(ProductKey::new(step, model), store.put(bytes, false).unwrap());
        };
        for (model, sheet) in models {
            put(COLLISION_COOK, model, &floor().0.to_bytes());
            if let Some(sheet) = sheet {
                put(COLLISION_SURFACE, model, sheet);
            }
        }
        let mut app = App::new();
        crate::physics::add(&mut app, store, manifest, false, Some(db));
        Self { app, _bake: bake }
    }

    fn model(&self, model: &str) -> Arc<MeshShape> {
        MeshShape::from_static(&(self.app.world().resource::<PhysicsShapeSource>().0)(model).expect("a shape"))
    }

    fn name(&self, surface: SurfaceId) -> String {
        self.app.world().resource::<Surfaces>().0.name(surface).to_owned()
    }

    /// What a ray and a ball meet on both halves of the floor in `world`, `scale` times as large.
    fn met(&self, world: &PhysicsWorld, scale: Vec3) -> [String; 2] {
        [-2.0, 2.0].map(|x| {
            let from = WorldPos::ORIGIN.offset(Vec3::new(x * scale.x, 3.0, 0.5 * scale.z));
            let of = |q: ProbeQuery| self.name(world.probe(Layer::WORLD).cast(&q).expect("the floor").1.surface);
            let [ray, ball] = [of(ProbeQuery::down(from, 9.0)), of(ProbeQuery::sphere(from, Vec3::NEG_Y, 9.0, 0.05))];
            assert_eq!(ray, ball);
            ray
        })
    }
}

fn placed(shape: &Arc<MeshShape>, scale: Vec3) -> PhysicsWorld {
    let mut world = PhysicsWorld::new(WorldPos::ORIGIN, PhysicsParams::default());
    let pose = WorldTransform { pos: WorldPos::ORIGIN, rotation: Quat::IDENTITY, scale };
    world.insert(&BodyDesc::fixed(pose, ShapeRef::Mesh(shape.clone()), Layer::STATIC));
    world.refresh_queries();
    world
}

#[test]
fn a_saved_word_counts_for_loaded_models_scaled_ones_and_the_next() {
    let sheet = Some(floor().1.to_bytes());
    let mut game = Game::new(&[("a", sheet.clone()), ("b", sheet)], words(&[("tx_zorp", "clonk")]));
    let early = game.model("a");
    let scales = [Vec3::ONE, Vec3::splat(2.0), Vec3::new(1.0, 1.0, 3.0)];
    let worlds = scales.map(|s| (placed(&early, s), s));
    for (world, scale) in &worlds {
        assert_eq!(game.met(world, *scale), ["clonk", "default"], "{scale}");
    }
    let (made, holders) = (early.scaled_count(), Arc::strong_count(&early));
    load(game.app.world_mut(), &words(&[("tx_zorp", "boing"), ("goo", "splat")]));
    for (world, scale) in &worlds {
        assert_eq!(game.met(world, *scale), ["boing", "splat"], "{scale}");
    }
    assert_eq!((early.scaled_count(), Arc::strong_count(&early)), (made, holders), "no new shape");
    let late = game.model("b");
    assert_eq!(game.met(&placed(&late, Vec3::ONE), Vec3::ONE), ["boing", "splat"]);
    load(game.app.world_mut(), &words(&[]));
    for shape in [&early, &late] {
        assert_eq!(game.met(&placed(shape, Vec3::ONE), Vec3::ONE), ["default"; 2]);
    }
}

#[test]
fn a_missing_damaged_or_unfitting_sheet_leaves_the_default() {
    let (_, good) = floor();
    let bytes = good.to_bytes();
    let short = SurfaceSheet { triangles: good.triangles[1..].to_vec(), ..good.clone() };
    let long = SurfaceSheet { triangles: [&good.triangles[..], &[1]].concat(), ..good.clone() };
    let models = [
        ("fine", Some(bytes.clone())), ("missing", None), ("cut", Some(bytes[..bytes.len() - 1].to_vec())), ("empty", Some(Vec::new())),
        ("other", Some(floor().0.to_bytes())), ("short", Some(short.to_bytes())), ("long", Some(long.to_bytes())),
    ];
    let game = Game::new(&models, words(&[("tx_", "clonk")]));
    for (model, _) in &models {
        let expect = if *model == "fine" { "clonk" } else { "default" };
        assert_eq!(game.met(&placed(&game.model(model), Vec3::ONE), Vec3::ONE), [expect; 2], "{model}");
    }
    assert!((game.app.world().resource::<PhysicsShapeSource>().0)("nothing").is_none());
}
