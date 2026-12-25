//! `IN1d2` headless exact tests: a break of a placement with live visuals cuts its set from their
//! bounds in model space (scale divided out) and dresses every piece with a box mesh, the first
//! opaque surface, the worldspace root as parent and its content layer; with no `LiveRoot` the set
//! is a cube of the index radius in the material's flat colour.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::App;
use bevy_asset::{Assets, Handle};
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::RenderLayers;
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_material::AlphaMode;
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_time::{Fixed, Time};
use bevy_transform::components::Transform;
use glam::{DVec3, Quat, Vec3, Vec3A};
use mw_interaction::breakable::kind;
use mw_interaction::{Breakable, DebrisParams, debris_set, shell_pieces};
use mw_scripts_bevy::LiveRoot;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::{DebrisPiece, DebrisSets, PropDamage};
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsFocus};
use sf_records::RecordId;
use sf_world::{IndexedPlacement, PlacementId};
use sf_world_bevy::{ActivateCx, PlacementSpawner, WorldspaceRoot};

use crate::BreakablesTable;
use crate::index::FurnitureHook;
use crate::tests::{Nothing, app, cell, placement, tick};
use crate::tests_door::ws;

/// A class of the shipped records.
fn class(name: &str) -> Arc<mw_interaction::BreakClass> {
    let (classes, issues) = mw_interaction::BreakClasses::from_files(&[&mw_base::GAME.text("records/breakables.ron")]);
    assert!(issues.is_empty(), "{issues:?}");
    classes.get(name).cloned().expect("a shipped class")
}

const CRATE: PlacementId = PlacementId(90);
const POT: PlacementId = PlacementId(91);
const CRATE_BASE: &str = "contain_crate_01";
const POT_BASE: &str = "misc_com_redware_pot_01";
const BARREL: PlacementId = PlacementId(92);
const BARREL_BASE: &str = "contain_barrel_01";
/// The worldspace root's world layer.
const LAYER: usize = 3;

/// A client with physics (a floor, the focus at the origin), render assets, the two breakables and
/// a worldspace root; returns the root.
fn debris_app() -> (App, Entity) {
    let mut app = app();
    let table = BTreeMap::from([
        (RecordId::new(CRATE_BASE), Breakable { class: class("crate"), spills: false }),
        (RecordId::new(POT_BASE), Breakable { class: class("pottery"), spills: false }),
        (RecordId::new(BARREL_BASE), Breakable { class: class("barrel"), spills: false }),
    ]);
    app.insert_resource(BreakablesTable(Arc::new(table)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(PhysicsFocus(Some(WorldPos::ORIGIN)))
        .init_resource::<Physics>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>();
    let mut physics = app.world_mut().resource_mut::<Physics>();
    let floor = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(0.0, -0.5, 0.0)), ..WorldTransform::IDENTITY };
    physics.insert(&ws(), &BodyDesc::fixed(floor, ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC));
    physics.worlds.set_active(Some(ws()));
    let root = app.world_mut().spawn(WorldspaceRoot { id: ws(), layer: LAYER }).id();
    (app, root)
}

fn activate(app: &mut App, p: &IndexedPlacement) {
    let world = app.world_mut();
    let cell_entity = world.spawn_empty().id();
    let worldspace = ws();
    let cx = ActivateCx { worldspace: &worldspace, cell: cell(), cell_entity, discard: false };
    FurnitureHook(Arc::new(Nothing)).activate(world, &cx, p);
    tick(app, 1);
}

/// Breaks `placement` outright, releases it and runs the frame's mesh hook.
fn smash(app: &mut App, placement: PlacementId) {
    let point = Vec3::ZERO;
    app.world_mut().write_message(PropDamage { placement, amount: 1000.0, kind: kind::BLUNT, point, dir: Vec3::NEG_Z, culprit: None });
    tick(app, 3);
    app.update();
}

fn material(app: &mut App, alpha_mode: AlphaMode) -> Handle<StandardMaterial> {
    app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { alpha_mode, ..StandardMaterial::default() })
}

/// The set's pieces as (half, centre), and the pieces spawned for it.
fn set_of(app: &App, set: &RecordId) -> Vec<(Vec3, Vec3)> {
    let sets = app.world().resource::<DebrisSets>();
    sets.get(set)
        .expect("the set was cut")
        .iter()
        .map(|d| {
            let ShapeRef::Box(half) = d.shape else { panic!("a box piece") };
            (half, d.local.translation)
        })
        .collect()
}

fn expected(half: Vec3, centre: Vec3, cut: &str) -> Vec<(Vec3, Vec3)> {
    shell_pieces(half, class(cut).pieces, &DebrisParams::default()).into_iter().map(|s| (s.half, centre + s.local)).collect()
}

fn close(a: &[(Vec3, Vec3)], b: &[(Vec3, Vec3)]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.0.abs_diff_eq(y.0, 1e-5) && x.1.abs_diff_eq(y.1, 1e-5))
}

type Dressed = (Option<Mesh3d>, Option<Handle<StandardMaterial>>, Option<Entity>, Option<RenderLayers>);

/// Every live piece's set and dress.
fn pieces(app: &mut App) -> Vec<(RecordId, Dressed)> {
    let mut q = app.world_mut().query::<(
        &DebrisPiece,
        Option<&Mesh3d>,
        Option<&MeshMaterial3d<StandardMaterial>>,
        Option<&ChildOf>,
        Option<&RenderLayers>,
    )>();
    q.iter(app.world())
        .map(|(d, mesh, mat, parent, layers)| {
            (d.set.clone(), (mesh.cloned(), mat.map(|m| m.0.clone()), parent.map(ChildOf::parent), layers.cloned()))
        })
        .collect()
}

#[test]
fn a_live_break_cuts_its_set_from_the_visuals_in_model_space_and_dresses_every_piece() {
    let (mut app, root) = debris_app();
    // A crate at scale 2: its visual child carries the scale, 1 m up, its mesh a unit cube.
    let mut p = placement(CRATE, CRATE_BASE, DVec3::new(2.0, 0.0, 3.0), Quat::from_rotation_y(0.5));
    p.placement.class = mw_world::source::CONTAINER;
    p.placement.transform.scale = Vec3::splat(2.0);
    p.radius = 2.0 * 3f32.sqrt();
    let blended = material(&mut app, AlphaMode::Blend);
    let opaque = material(&mut app, AlphaMode::Opaque);
    let live = app.world_mut().spawn((LiveRoot(CRATE), Transform::from_xyz(2.0, 0.0, 3.0))).id();
    // A blended surface first (no bounds), then the opaque mesh: the opaque one is the look.
    app.world_mut().spawn((Transform::default(), MeshMaterial3d(blended), ChildOf(live)));
    let unit = Aabb { center: Vec3A::ZERO, half_extents: Vec3A::splat(0.5) };
    let visual = Transform { translation: Vec3::new(0.0, 1.0, 0.0), scale: Vec3::splat(2.0), ..Transform::default() };
    app.world_mut().spawn((visual, unit, MeshMaterial3d(opaque.clone()), ChildOf(live)));
    activate(&mut app, &p);
    smash(&mut app, CRATE);

    let set = debris_set(&RecordId::new(CRATE_BASE));
    // Root frame: centre (0, 1, 0), half 1; model space (scale 2 out): centre (0, 0.5, 0), half 0.5.
    let want = expected(Vec3::splat(0.5), Vec3::new(0.0, 0.5, 0.0), "crate");
    assert_eq!(want.len(), 8);
    assert!(close(&set_of(&app, &set), &want), "{:?}", set_of(&app, &set));
    let spawned = pieces(&mut app);
    assert_eq!(spawned.len(), 8);
    for (s, (mesh, mat, parent, layers)) in spawned {
        assert_eq!(s, set);
        assert!(mesh.is_some(), "every piece has a mesh");
        assert_eq!(mat, Some(opaque.clone()), "the captured opaque surface");
        assert_eq!(parent, Some(root), "under the worldspace root");
        assert_eq!(layers, Some(sf_world_bevy::WorldspaceLayers::of(LAYER).content()));
    }
}

/// BG-527: a pot is an item, its visuals hang under its [`ItemPivot`] and the world gives it no size of its own.
#[test]
fn a_broken_item_leaves_pieces_cut_from_its_own_visuals() {
    let (mut app, _) = debris_app();
    let mut p = placement(POT, POT_BASE, DVec3::new(0.5, 0.0, 0.0), Quat::IDENTITY);
    p.radius = 0.0;
    let opaque = material(&mut app, AlphaMode::Opaque);
    let item = app.world_mut().spawn((sf_physics_bevy::ItemPivot { worldspace: ws(), id: POT, origin: WorldPos::ORIGIN }, Transform::from_xyz(0.5, 0.0, 0.0))).id();
    let bounds = Aabb { center: Vec3A::ZERO, half_extents: Vec3A::splat(0.1) };
    app.world_mut().spawn((Transform::default(), bounds, MeshMaterial3d(opaque.clone()), ChildOf(item)));
    activate(&mut app, &p);
    smash(&mut app, POT);
    let want = expected(Vec3::splat(0.1), Vec3::ZERO, "pottery");
    assert_eq!(want.len(), 5, "no lid");
    assert!(close(&set_of(&app, &debris_set(&RecordId::new(POT_BASE))), &want));
    let spawned = pieces(&mut app);
    assert_eq!(spawned.len(), 5);
    assert!(spawned.iter().all(|(_, (mesh, mat, ..))| mesh.is_some() && *mat == Some(opaque.clone())), "the pot's own surface");
}

#[test]
fn a_break_with_no_live_visuals_cuts_a_radius_cube_in_the_flat_colour() {
    let (mut app, root) = debris_app();
    let mut p = placement(POT, POT_BASE, DVec3::new(0.5, 0.0, 0.0), Quat::IDENTITY);
    p.radius = 0.3;
    activate(&mut app, &p);
    smash(&mut app, POT);

    let set = debris_set(&RecordId::new(POT_BASE));
    let want = expected(Vec3::splat(0.3 / 3f32.sqrt()), Vec3::ZERO, "pottery");
    assert_eq!(want.len(), 5, "no lid");
    assert!(close(&set_of(&app, &set), &want), "{:?}", set_of(&app, &set));
    let spawned = pieces(&mut app);
    assert_eq!(spawned.len(), 5);
    let rgb = DebrisParams::default().clay.rgb;
    for (_, (mesh, mat, parent, _)) in spawned {
        assert!(mesh.is_some());
        let mat = mat.expect("a flat material");
        let colour = app.world().resource::<Assets<StandardMaterial>>().get(&mat).expect("material").base_color;
        assert_eq!(colour, Color::srgb(rgb[0], rgb[1], rgb[2]));
        assert_eq!(parent, Some(root));
    }
}

/// BG-526: a barrel leaves staves, ends and hoops: bodies of their own form that fall and lie on the floor, the hoops in iron's colour.
#[test]
fn a_broken_barrel_leaves_staves_and_iron_hoops_that_come_to_lie_on_the_floor() {
    let (mut app, _) = debris_app();
    let p = placement(BARREL, BARREL_BASE, DVec3::new(0.5, 0.0, 0.0), Quat::IDENTITY);
    let opaque = material(&mut app, AlphaMode::Opaque);
    let live = app.world_mut().spawn((LiveRoot(BARREL), Transform::from_xyz(0.5, 0.0, 0.0))).id();
    let bounds = Aabb { center: Vec3A::new(0.0, 0.5, 0.0), half_extents: Vec3A::new(0.35, 0.5, 0.35) };
    app.world_mut().spawn((Transform::default(), bounds, MeshMaterial3d(opaque.clone()), ChildOf(live)));
    activate(&mut app, &p);
    smash(&mut app, BARREL);
    let cut = shell_pieces(Vec3::new(0.35, 0.5, 0.35), class("barrel").pieces, &DebrisParams::default());
    let spawned = pieces(&mut app);
    assert_eq!(spawned.len(), cut.len());
    let (own, iron): (Vec<_>, Vec<_>) = spawned.iter().partition(|(_, (_, mat, ..))| *mat == Some(opaque.clone()));
    assert_eq!((own.len(), iron.len()), (14, 4));
    let rgb = DebrisParams::default().metal.rgb;
    let colour = |m: &Handle<StandardMaterial>| app.world().resource::<Assets<StandardMaterial>>().get(m).expect("material").base_color;
    assert!(iron.iter().all(|(_, (_, mat, ..))| mat.as_ref().map(colour) == Some(Color::srgb(rgb[0], rgb[1], rgb[2]))));
    // Every mesh fills its piece's bounds, and no face looks inwards.
    let meshes = app.world().resource::<Assets<Mesh>>();
    for (_, (mesh, ..)) in &spawned {
        let mesh = meshes.get(&mesh.as_ref().expect("a mesh").0).expect("built");
        assert!(mesh.count_vertices() >= 24 && mesh.indices().is_some_and(|i| i.len() >= 36));
        // Six times the volume by its triangles: positive when they face outwards.
        let volume: f32 = mesh.triangles().expect("triangles").map(|t| t.vertices[0].dot(t.vertices[1].cross(t.vertices[2]))).sum();
        assert!(volume.is_finite() && volume > 0.0, "{volume}");
    }
    tick(&mut app, 90);
    let mut lying = app.world_mut().query_filtered::<&Transform, With<DebrisPiece>>();
    let heights: Vec<f32> = lying.iter(app.world()).map(|t| t.translation.y).collect();
    assert_eq!(heights.len(), cut.len());
    assert!(heights.iter().all(|y| y.is_finite() && *y > -0.6 && *y < 1.2), "through the floor or away: {heights:?}");
}

#[test]
fn a_live_box_is_measured_in_the_space_of_what_the_visuals_hang_under() {
    let (mut app, root) = debris_app();
    let pose = Transform::from_xyz(7.0, 1.0, -3.0).with_rotation(Quat::from_rotation_y(1.0));
    let scaled = Transform::from_xyz(0.0, 0.5, 0.0).with_scale(Vec3::splat(2.0));
    let half = Vec3::new(0.25, 0.5, 0.125);
    let seen = app.world_mut().spawn((LiveRoot(CRATE), pose, ChildOf(root))).id();
    app.world_mut().spawn((scaled, Aabb { center: Vec3A::ZERO, half_extents: half.into() }, ChildOf(seen)));
    // Its visuals are not there yet.
    app.world_mut().spawn((LiveRoot(BARREL), pose, ChildOf(root)));

    let boxes = crate::debris::live_boxes(app.world_mut(), &[POT, CRATE, BARREL]);
    assert_eq!(boxes, [None, Some((seen, Vec3::Y * 0.5, half * 2.0)), None], "in the order asked, scale in, pose out");
}
