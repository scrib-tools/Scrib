//! Hanging, updating and taking down, without a renderer.
#![allow(clippy::float_cmp)] // values handed on, not computed

use std::time::Duration;

use bevy::camera::primitives::Aabb;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use bevy::time::TimeUpdateStrategy;
use bevy_mesh::MeshTag;
use sf_coords::WorldPos;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_wind_bevy::{WindBuffer, WindPlugin};

use crate::hang::{seed, uniform_scale};
use crate::*;

/// Two made-up kinds; `drop` and `weight` to change them, `more` for further entries.
pub(crate) fn kinds(drop: f32, weight: f32) -> String {
    format!(
        r#"[
        define(kind: "sf.cloth.kind", id: "pennon", value: (size_m: (1.5, {drop:.3}), held: (edges: [Left]), weight_kg_m2: {weight:.3},
            air_grip: 0.2, flutter_deg: 30, light_through: 0.3, wind_height_m: 5)),
        define(kind: "sf.cloth.kind", id: "cut_out", value: (held: (edges: [Top]), weight_kg_m2: 0.3, air_grip: 1.2, flutter_deg: 20, wind_height_m: 2)),
    ]"#
    )
}

pub(crate) fn fill(app: &mut App, text: &str) {
    let mut db = RecordDb::new();
    sf_cloth::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    assert!(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors.is_empty());
    assert_eq!(app.world_mut().resource_mut::<ClothLibrary>().0.refill(&db), Vec::<String>::new());
}

pub(crate) fn tune(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
    app.update();
}

pub(crate) fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TransformPlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<Shader>()
        .init_asset::<ShaderBuffer>()
        .add_plugins((WindPlugin::default(), ClothPlugin));
    fill(&mut app, &kinds(1.0, 0.12));
    app
}

pub(crate) fn cloth(kind: &str) -> Cloth {
    Cloth::new(RecordId::new(kind))
}

type Drawn<'a> = (&'a Mesh3d, &'a MeshMaterial3d<ClothMaterial>, &'a MeshTag, &'a Aabb);

pub(crate) fn drawn(app: &App, entity: Entity) -> Option<(Handle<Mesh>, Handle<ClothMaterial>, u32, Aabb)> {
    app.world().entity(entity).get_components::<Drawn>().ok().map(|(mesh, material, tag, aabb)| (mesh.0.clone(), material.0.clone(), tag.value, *aabb))
}

fn uniform(app: &App, entity: Entity) -> ClothUniform {
    let (_, material, ..) = drawn(app, entity).expect("drawn");
    app.world().resource::<Assets<ClothMaterial>>().get(&material).unwrap().extension.hung
}

fn is_hung(app: &App, entity: Entity) -> Option<bool> {
    app.world().get::<Hung>(entity).map(Hung::drawn)
}

#[test]
fn off_hangs_nothing_and_going_off_leaves_nothing() {
    let mut app = app();
    let flag = app.world_mut().spawn(cloth("pennon")).id();
    app.update();
    app.update();
    assert!(!app.world().resource::<ClothSettings>().enabled, "off by default");
    assert!(is_hung(&app, flag).is_none() && drawn(&app, flag).is_none());
    assert!(app.world().resource::<Assets<Mesh>>().is_empty() && app.world().resource::<Assets<ClothMaterial>>().is_empty());

    tune(&mut app, "cloth.enabled", "true");
    let first = drawn(&app, flag).expect("hangs");
    assert_eq!(is_hung(&app, flag), Some(true));
    let material = app.world().resource::<Assets<ClothMaterial>>().get(&first.1).unwrap().clone();
    assert!(material.base.double_sided && material.base.cull_mode.is_none() && material.base.diffuse_transmission == 0.3);
    assert!(app.world().get::<bevy::light::TransmittedShadowReceiver>(flag).is_some());
    assert_eq!(material.extension.wind, app.world().resource::<WindBuffer>().0);
    drop(material);
    drop(first);

    tune(&mut app, "cloth.enabled", "false");
    app.update();
    assert!(is_hung(&app, flag).is_none() && drawn(&app, flag).is_none() && app.world().get::<Cloth>(flag).is_some());
    assert!(app.world().resource::<Assets<Mesh>>().is_empty() && app.world().resource::<Assets<ClothMaterial>>().is_empty());
    // Hung while off, it waits for the switch.
    tune(&mut app, "cloth.enabled", "true");
    assert_eq!(is_hung(&app, flag), Some(true));
    app.world_mut().entity_mut(flag).remove::<Cloth>();
    app.update();
    assert!(is_hung(&app, flag).is_none() && drawn(&app, flag).is_none() && app.world().get::<Transform>(flag).is_some());
}

#[test]
fn like_cloths_share_and_each_has_its_seed() {
    let mut app = app();
    tune(&mut app, "cloth.enabled", "true");
    let at = |x: f32| Transform::from_xyz(x, 3.0, 0.0).with_rotation(Quat::from_euler(EulerRot::YXZ, x, 0.3, -0.7));
    let [a, b, again] = [1.0, 7.0, 1.0].map(|x| app.world_mut().spawn((cloth("pennon"), at(x))).id());
    let red = Cloth { look: ClothLook { color: Color::srgb(1.0, 0.0, 0.0), texture: None }, ..cloth("pennon") };
    let red = app.world_mut().spawn((red, at(1.0))).id();
    app.update();
    let [a, b, again, red] = [a, b, again, red].map(|e| drawn(&app, e).unwrap());
    assert!(a.0 == b.0 && a.1 == b.1 && a.0 == red.0 && a.1 != red.1, "one mesh a kind, one material a look");
    assert!(a.2 != b.2 && a.2 == again.2 && a.2 >> 16 == 0, "the seed is the place's");
    let far = WorldPos::from_f64(bevy::math::DVec3::new(1.0e6, 3.0, -2.0e6));
    assert_eq!(seed(far), seed(far.offset(Vec3::splat(0.001))));
}

/// A saved file and a tunable reach what hangs, without hanging it anew.
#[test]
fn changes_show_on_what_hangs() {
    let mut app = app();
    tune(&mut app, "cloth.enabled", "true");
    let flag = app.world_mut().spawn(cloth("pennon")).id();
    let missing = app.world_mut().spawn(cloth("new_one")).id();
    app.update();
    assert_eq!(is_hung(&app, missing), Some(false), "refused, not forgotten");
    let (before, look) = (drawn(&app, flag).unwrap(), uniform(&app, flag));
    let vertices = |app: &App| app.world().resource::<Assets<Mesh>>().get(&before.0).unwrap().count_vertices();
    let count = vertices(&app);

    for (name, value) in [("cloth.strength", "0.5"), ("cloth.bend.strong_wind_mps", "30"), ("cloth.mesh.cells_per_wave", "4")] {
        tune(&mut app, name, value);
    }
    let tuned = uniform(&app, flag);
    assert_eq!((look.hold.w, tuned.hold.w), (1.0, 0.5));
    assert!(tuned.cloth != look.cloth && vertices(&app) < count);
    for (name, value) in [("cloth.roughness", "0.4"), ("cloth.thickness_m", "0.1")] {
        tune(&mut app, name, value);
    }
    let base = app.world().resource::<Assets<ClothMaterial>>().get(&before.1).unwrap().base.clone();
    assert_eq!((base.perceptual_roughness, base.thickness), (0.4, 0.1));

    // The soft edge: the kind has it, the switch shows it, off is black: no shader for it.
    let sheen = |app: &App| {
        let base = &app.world().resource::<Assets<ClothMaterial>>().get(&before.1).unwrap().base;
        (base.sheen_color.to_linear().to_vec3(), base.sheen_roughness)
    };
    fill(&mut app, &kinds(1.0, 0.12).replace("light_through: 0.3", "light_through: 0.3, sheen: 0.5, sheen_roughness: 0.3"));
    app.update();
    assert_eq!(sheen(&app).0, Vec3::ZERO, "off by default");
    tune(&mut app, "cloth.sheen.enabled", "true");
    assert_eq!(sheen(&app), (Vec3::splat(0.5), 0.3));
    tune(&mut app, "cloth.sheen.strength", "3");
    assert_eq!(sheen(&app).0, Vec3::ONE, "never more light than there is");
    tune(&mut app, "cloth.sheen.enabled", "false");
    assert_eq!(sheen(&app).0, Vec3::ZERO);

    // The lights behind it: likewise. Never more straight on than comes through at all.
    let through = |app: &App| {
        let base = &app.world().resource::<Assets<ClothMaterial>>().get(&before.1).unwrap().base;
        (base.through_gaps, base.through_glow, base.through_glow_angle.to_degrees().round())
    };
    fill(&mut app, &kinds(1.0, 0.12).replace("light_through: 0.3", "light_through: 0.3, gaps: 0.125, glow: 0.5, glow_deg: 20"));
    app.update();
    let off = through(&app);
    assert_eq!((off.0, off.1), (0.0, 0.0), "off by default");
    tune(&mut app, "cloth.through.enabled", "true");
    assert_eq!(through(&app), (0.125, 0.5, 20.0));
    tune(&mut app, "cloth.through.sun", "3");
    tune(&mut app, "cloth.through.glow", "3");
    tune(&mut app, "cloth.through.width", "2");
    assert_eq!(through(&app), (0.3, 1.0, 40.0));
    tune(&mut app, "cloth.through.enabled", "false");
    assert_eq!((through(&app).0, through(&app).1), (0.0, 0.0));

    fill(&mut app, &kinds(2.0, 0.5).replace("cut_out", "new_one").replace("value: (held", "value: (size_m: (1, 1), held"));
    app.update();
    let after = drawn(&app, flag).unwrap();
    assert!(after.0 == before.0 && after.1 == before.1, "in place");
    assert!(uniform(&app, flag).cloth[0].y == 2.0 && after.3.half_extents.x > before.3.half_extents.x);
    assert_eq!(is_hung(&app, missing), Some(true), "a kind that came later hangs");
    // A kind that is gone takes its cloth with it.
    fill(&mut app, "[]");
    app.update();
    assert!(is_hung(&app, flag) == Some(false) && drawn(&app, flag).is_none());
}

/// Twice as large is a cloth of twice the size; stretched, sheared or mirrored is refused, never a wrong shape.
#[test]
fn scale() {
    let mut app = app();
    tune(&mut app, "cloth.enabled", "true");
    let turned = Quat::from_euler(EulerRot::YXZ, 1.1, 0.2, 2.9);
    let one = app.world_mut().spawn((cloth("pennon"), Transform::from_rotation(turned))).id();
    app.update();
    let (small, same_mesh) = (uniform(&app, one), drawn(&app, one).unwrap());
    app.world_mut().get_mut::<Transform>(one).unwrap().scale = Vec3::splat(2.0);
    app.update();
    let large = uniform(&app, one);
    assert_eq!((small.cloth[0].xy(), large.cloth[0].xy(), large.corner.w), (Vec2::new(1.5, 1.0), Vec2::new(3.0, 2.0), 2.0));
    let now = drawn(&app, one).unwrap();
    assert_eq!(now.0, same_mesh.0);
    // In the mesh's own space it reaches as far as before.
    assert!((now.3.half_extents - same_mesh.3.half_extents).length() < 1e-3);
    for wrong in [Vec3::new(1.0, 1.2, 1.0), Vec3::new(-1.0, 1.0, 1.0), Vec3::ZERO] {
        app.world_mut().get_mut::<Transform>(one).unwrap().scale = wrong;
        app.update();
        assert!(is_hung(&app, one) == Some(false) && drawn(&app, one).is_none(), "{wrong}");
    }
    app.world_mut().get_mut::<Transform>(one).unwrap().scale = Vec3::ONE;
    app.update();
    assert_eq!(is_hung(&app, one), Some(true));
    let sheared = GlobalTransform::from_scale(Vec3::new(1.0, 2.0, 1.0)) * Transform::from_rotation(turned);
    assert_eq!(uniform_scale(&sheared.affine()), None);
}

#[test]
fn a_piece_of_a_model_hangs() {
    let mut app = app();
    tune(&mut app, "cloth.enabled", "true");
    let mut mesh = Plane3d::new(Vec3::Z, Vec2::new(1.0, 2.0)).mesh().subdivisions(10).build();
    let raw = mesh.clone();
    let fit = fit_mesh(&mut mesh, Vec3::Y, Vec3::Z).unwrap();
    assert!((fit.corner - Vec3::new(-1.0, 2.0, 0.0)).length() < 1e-4 && (Vec2::from(fit.size) - Vec2::new(2.0, 4.0)).length() < 1e-4, "{fit:?}");
    let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
    let (mesh, raw) = (meshes.add(mesh), meshes.add(raw));
    let hang = |app: &mut App, piece| app.world_mut().spawn(Cloth { piece, ..cloth("cut_out") }).id();
    let good = hang(&mut app, Some(ClothPiece { mesh: mesh.clone(), fit }));
    let unready = hang(&mut app, Some(ClothPiece { mesh: raw, fit }));
    let sizeless = hang(&mut app, None);
    app.update();
    assert_eq!(drawn(&app, good).unwrap().0, mesh);
    assert_eq!(uniform(&app, good).corner, fit.corner.extend(1.0));
    // Held at the top in its middle, so that is where the ball around it is.
    let bounds = drawn(&app, good).unwrap().3;
    assert!((Vec3::from(bounds.center) - Vec3::new(0.0, 2.0, 0.0)).length() < 1e-3 && bounds.half_extents.x > 4.999, "{bounds:?}");
    assert_eq!((is_hung(&app, unready), is_hung(&app, sizeless)), (Some(false), Some(false)));
}
