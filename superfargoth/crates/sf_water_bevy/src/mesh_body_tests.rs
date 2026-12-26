//! Mesh water bodies ([`crate::WaterMeshSurface`]): the plugin's systems give a host mesh the water
//! material on the mesh-body path, leave it to Bevy's frustum culling, and count it as a shown body
//! for the visibility gate and the SSPR plane; the ocean keeps the clipmap path.
#![allow(clippy::float_cmp, deprecated)] // exact: copied levels and box corners; the frustum as gate_tests builds it

use bevy_asset::{Assets, RenderAssetUsages};
use bevy_camera::primitives::{Aabb, Frustum};
use bevy_camera::visibility::{InheritedVisibility, NoFrustumCulling};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::{Mat4, Quat, Vec3};
use bevy_mesh::{Indices, Mesh, Mesh3d, PrimitiveTopology};
use bevy_pbr::MeshMaterial3d;
use bevy_transform::components::{GlobalTransform, Transform};

use crate::{
    gate, render, world_box, ClipmapSettings, OceanSpectrum, OceanSurface, WaterBody, WaterCamera, WaterCascades, WaterFrame, WaterGate, WaterGateSettings, WaterLook, WaterMaterial, WaterMeshSurface, WaterQuality,
    WaterRain, WaterRainSettings, WaterReflections, WaterRegionsInput, WaterShoreInput, WaterSurface, WaterSurfFoam,
};

/// A ribbon `length` m along +X, `width` m wide, dropping `drop` m downstream (a flat lake polygon
/// at `drop` 0), in two-metre segments, at local height `y`.
pub(crate) fn ribbon(length: f32, width: f32, y: f32, drop: f32) -> Mesh {
    let segments = 8u32;
    let mut positions = Vec::new();
    let mut flow = Vec::new();
    #[allow(clippy::cast_precision_loss)]
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        for z in [-0.5 * width, 0.5 * width] {
            positions.push([t * length, y - t * drop, z]);
            flow.push([1.0, 0.0]);
        }
    }
    let mut indices = Vec::new();
    for i in 0..segments {
        let a = 2 * i;
        indices.extend_from_slice(&[a, a + 1, a + 2, a + 2, a + 1, a + 3]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(crate::mesh::ATTRIBUTE_WATER_FLOW, flow);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// A camera at `eye` looking along `dir` (as `gate_tests`).
fn frustum(eye: Vec3, dir: Vec3) -> Frustum {
    let up = if dir.normalize().y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let view = Mat4::look_to_rh(eye, dir, up);
    let proj = Mat4::perspective_infinite_reverse_rh(60f32.to_radians(), 16.0 / 9.0, 0.1);
    Frustum(<<Frustum as std::ops::Deref>::Target>::from_clip_from_world(&(proj * view)))
}

/// The plugin's resources and its attach, gate and drive systems in their order, without a renderer.
pub(crate) fn world() -> (World, Schedule) {
    let mut world = World::new();
    world.init_resource::<Assets<Image>>();
    world.init_resource::<Assets<Mesh>>();
    world.init_resource::<Assets<WaterMaterial>>();
    world.init_resource::<WaterQuality>();
    world.init_resource::<WaterCascades>();
    world.init_resource::<OceanSpectrum>();
    world.init_resource::<crate::WaterWaveHeight>();
    world.init_resource::<WaterLook>();
    world.init_resource::<WaterShoreInput>();
    world.init_resource::<WaterRegionsInput>();
    world.init_resource::<WaterReflections>();
    world.init_resource::<crate::WaterShow>();
    world.init_resource::<WaterSurfFoam>();
    world.init_resource::<WaterRain>();
    world.init_resource::<WaterRainSettings>();
    world.init_resource::<crate::WaterFlowSettings>();
    world.init_resource::<crate::fall::WaterFallSettings>();
    world.init_resource::<crate::foam::WaterFoamSettings>();
    world.init_resource::<crate::foam_field::FoamFieldSettings>();
    world.init_resource::<crate::foam_field::FoamField>();
    world.init_resource::<crate::whitecaps::WhitecapSettings>();
    world.init_resource::<crate::far_waves::FarWaveSettings>();
    world.init_resource::<crate::crest_light::CrestLightSettings>();
    world.init_resource::<crate::sea_join::SeaJoinSettings>();
    world.init_resource::<crate::reactive::WaterReactiveSettings>();
    world.init_resource::<crate::foam_swash::FoamSwashMaps>();
    world.init_resource::<crate::level_map::LevelMap>();
    world.init_resource::<crate::level_map::LevelMapSettings>();
    world.init_resource::<crate::reactive::ReactiveWater>();
    world.init_resource::<crate::WaterBelow>();
    world.init_resource::<crate::WaterCausticsSlots>();
    world.init_resource::<ClipmapSettings>();
    world.init_resource::<gate::WetTilesCache>();
    world.init_resource::<render::WaterRender>();
    // `RenderOrderPlugin`'s: `drive` writes the shown bodies' planes for the sky visibility (BG-279).
    world.init_resource::<sf_render_order_bevy::RefractivePlanes>();
    world.insert_resource(WaterGateSettings { enabled: true, ..WaterGateSettings::default() });
    // No ocean this frame (an inland view): only the bodies.
    world.insert_resource(WaterFrame { enabled: false, ..WaterFrame::default() });
    let mut startup = Schedule::default();
    startup.add_systems(crate::create_images);
    startup.run(&mut world);
    let mut schedule = Schedule::default();
    schedule.add_systems((crate::attach_surface, crate::attach_mesh_surface, gate::update_tiles, gate::gate_views, crate::drive).chain());
    (world, schedule)
}

/// A lake polygon at 40 m: the water material on the mesh path, the host's mesh, an `Aabb` and no
/// `NoFrustumCulling`; the gate's box and the SSPR plane are the lake's; the body's params are
/// flat (no swell) at its level, and the velocity redraw (a clipmap) stays off with only mesh bodies.
#[test]
fn a_mesh_body_is_drawn_culled_and_seen() {
    let (mut world, mut schedule) = world();
    let lake = world.resource_mut::<Assets<Mesh>>().add(ribbon(16.0, 10.0, 0.0, 0.0));
    let at = Transform::from_xyz(100.0, 40.0, 50.0);
    let body = world.spawn((WaterMeshSurface::still(lake.clone(), WaterLook::default()), at, GlobalTransform::from(at), InheritedVisibility::VISIBLE)).id();
    let ocean = world.spawn((OceanSurface, bevy_camera::visibility::Visibility::Inherited, InheritedVisibility::VISIBLE)).id();
    let eye = Vec3::new(108.0, 80.0, 50.0);
    let camera = world.spawn((WaterCamera, GlobalTransform::from_translation(eye), frustum(eye, Vec3::NEG_Y))).id();
    schedule.run(&mut world);

    let e = world.entity(body);
    assert_eq!(e.get::<Mesh3d>().map(|m| m.0.clone()), Some(lake.clone()), "the host's mesh");
    assert!(e.get::<Aabb>().is_some(), "no Aabb: not frustum-culled");
    assert!(!e.contains::<NoFrustumCulling>(), "a mesh body is culled like any mesh");
    let handle = e.get::<MeshMaterial3d<WaterMaterial>>().expect("the water material").0.clone();
    let material = world.resource::<Assets<WaterMaterial>>().get(&handle).expect("material asset");
    assert!(material.extension.mesh, "the mesh-body vertex path");
    let p = material.extension.params;
    assert_eq!(p.clip.w, 40.0, "the body's level");
    assert_eq!(p.waves.x, 0.0, "no swell on a mesh body");
    assert!(p.waves.y > 0.0, "the chop's ripples");
    assert_eq!(p.waves.z, 0.0, "no rectangle clip");

    // The ocean keeps the clipmap (camera-centred, never culled).
    let o = world.entity(ocean);
    assert!(o.contains::<NoFrustumCulling>());
    let oh = o.get::<MeshMaterial3d<WaterMaterial>>().expect("ocean material").0.clone();
    assert!(!world.resource::<Assets<WaterMaterial>>().get(&oh).expect("asset").extension.mesh);

    let gate = world.get::<WaterGate>(camera).expect("gated camera");
    assert!(gate.in_frustum() && !gate.forced, "{gate:?}");
    assert_eq!(gate.boxes.len(), 1, "{:?}", gate.boxes);
    let [lo, hi] = gate.boxes[0];
    assert!(lo.x <= 100.0 && hi.x >= 116.0 && lo.z <= 45.0 && hi.z >= 55.0 && lo.y < 40.0 && hi.y > 40.0, "{lo} {hi}");

    let state = world.resource::<render::WaterRender>();
    assert!(state.active, "a shown body keeps the water passes on");
    assert!(!state.clipmap, "no clipmap to redraw for motion vectors");
    assert_eq!(state.sspr.map(|s| s.level), Some(40.0), "SSPR mirrors the lake");
}

/// A mesh body out of view (looking away) gives the gate no box; a hidden one is not a body at all.
#[test]
fn hidden_or_unseen_mesh_bodies_close_the_gate() {
    let (mut world, mut schedule) = world();
    let lake = world.resource_mut::<Assets<Mesh>>().add(ribbon(16.0, 10.0, 0.0, 0.0));
    let at = Transform::from_xyz(100.0, 40.0, 50.0);
    let body = world.spawn((WaterMeshSurface::still(lake, WaterLook::default()), at, GlobalTransform::from(at), InheritedVisibility::VISIBLE)).id();
    let eye = Vec3::new(108.0, 80.0, 50.0);
    let camera = world.spawn((WaterCamera, GlobalTransform::from_translation(eye), frustum(eye, Vec3::Y))).id();
    schedule.run(&mut world);
    assert!(!world.get::<WaterGate>(camera).expect("gated").in_frustum(), "looking at the sky");
    world.entity_mut(body).insert(InheritedVisibility::HIDDEN);
    world.entity_mut(camera).insert(frustum(eye, Vec3::NEG_Y));
    schedule.run(&mut world);
    assert!(!world.get::<WaterGate>(camera).expect("gated").in_frustum(), "a hidden body is no water");
    assert!(!world.resource::<render::WaterRender>().active);
}

/// A sloped river ribbon under a rotated, moved transform: its render-space box is the mesh's
/// through the transform, its level the box's middle; swapping the mesh swaps `Mesh3d`.
#[test]
fn a_river_ribbon_slopes_and_swaps_its_mesh() {
    let (mut world, mut schedule) = world();
    let river = world.resource_mut::<Assets<Mesh>>().add(ribbon(32.0, 6.0, 4.0, 4.0));
    let at = Transform::from_xyz(10.0, 20.0, 30.0).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
    let body = world.spawn((WaterMeshSurface::still(river, WaterLook::default()), at, GlobalTransform::from(at), InheritedVisibility::VISIBLE)).id();
    schedule.run(&mut world);
    let aabb = *world.get::<Aabb>(body).expect("aabb");
    let [lo, hi] = world_box(&aabb, &GlobalTransform::from(at));
    // Local x 0..32 turns to world -z; local z ±3 to world x; heights 20 + (0..4).
    assert!((lo - Vec3::new(7.0, 20.0, -2.0)).length() < 1e-4 && (hi - Vec3::new(13.0, 24.0, 30.0)).length() < 1e-4, "{lo} {hi}");
    let surface = world.get::<WaterMeshSurface>(body).expect("body").clone();
    let placed = (world.get::<WaterMeshSurface>(body), Some((&aabb, &GlobalTransform::from(at))));
    match WaterBody::of(None, false, placed) {
        WaterBody::Mesh(w, _) => assert_eq!(w.level, 22.0),
        other => panic!("{other:?}"),
    }
    // A new mesh from the host (a rebuilt ribbon).
    let next = world.resource_mut::<Assets<Mesh>>().add(ribbon(40.0, 6.0, 4.0, 4.0));
    world.entity_mut(body).insert(WaterMeshSurface { mesh: next.clone(), ..surface });
    schedule.run(&mut world);
    assert_eq!(world.get::<Mesh3d>(body).map(|m| m.0.clone()), Some(next));
}

/// Two tiles of one sloping water: one material, the plane at the level under the camera's view, each pixel by its own height; a
/// second, level lake keeps the exact rule; out of view and far, the passes rest, near they run without a view's.
#[test]
fn tiles_of_a_sloping_water_share_a_plane_and_rest_unseen() {
    use sf_water::{LevelPoint, WaterLevels};
    let (mut world, mut schedule) = world();
    let levels = std::sync::Arc::new(WaterLevels::gather((0..128_u8).flat_map(|x| (0..10_u8).map(move |z| LevelPoint { at: Vec3::new(f32::from(x), 17.0 - f32::from(x) * 17.0 / 128.0, f32::from(z) - 5.0), area: 1.0 })), 4.0));
    let tile = |world: &mut World, from: f32| {
        let mesh = world.resource_mut::<Assets<Mesh>>().add(ribbon(64.0, 10.0, 17.0 - from * 17.0 / 128.0, 8.5));
        let at = Transform::from_xyz(from, 0.0, 0.0);
        // (A network's tiles share an origin; these ribbons are placed: only the first gives the levels theirs.)
        world.spawn((WaterMeshSurface::sloping(mesh, WaterLook::default(), levels.clone()), at, GlobalTransform::from(at), InheritedVisibility::VISIBLE)).id()
    };
    let tiles = [tile(&mut world, 0.0), tile(&mut world, 64.0)];
    let look = |world: &mut World, schedule: &mut Schedule, eye: Vec3, dir: Vec3| {
        let cameras: Vec<Entity> = world.query_filtered::<Entity, With<WaterCamera>>().iter(world).collect();
        for c in cameras { world.despawn(c); }
        world.spawn((WaterCamera, GlobalTransform::from(Transform::from_translation(eye).looking_to(dir, Vec3::Y)), frustum(eye, dir)));
        schedule.run(world);
        let s = world.resource::<render::WaterRender>();
        (s.active, s.seen, s.sspr.map(|s| s.level))
    };
    let (active, seen, level) = look(&mut world, &mut schedule, Vec3::new(20.0, 16.5, 0.0), Vec3::new(1.0, -0.3, 0.0));
    println!("plane {level:?}, the water 5 m ahead lies at {}", 17.0 - 25.0 * 17.0 / 128.0);
    assert!(active && seen && level.is_some_and(|l| (l - 13.7).abs() < 0.5), "{level:?}");
    let handles = tiles.map(|t| world.get::<MeshMaterial3d<WaterMaterial>>(t).expect("drawn").0.clone());
    assert_eq!(handles[0], handles[1], "one material");
    let p = world.resource::<Assets<WaterMaterial>>().get(&handles[0]).expect("asset").extension.params;
    assert!(p.reflection.y > 0.0 && Some(p.reflection.z) == level && p.mirror.x == crate::WATER_REFLECTION_SLIP.default_value());
    assert_eq!(world.resource::<sf_render_order_bevy::RefractivePlanes>().0.len(), 1, "one plane for the water, not one a tile");
    world.resource_mut::<WaterReflections>().slip = 0.1;
    look(&mut world, &mut schedule, Vec3::new(20.0, 16.5, 0.0), Vec3::X);
    assert_eq!(world.resource::<Assets<WaterMaterial>>().get(&handles[0]).expect("asset").extension.params.mirror.x, 0.1, "the tunable arrives");
    let (near, far) = (look(&mut world, &mut schedule, Vec3::new(-40.0, 20.0, 0.0), Vec3::NEG_X), look(&mut world, &mut schedule, Vec3::new(-100.0, 20.0, 0.0), Vec3::NEG_X));
    assert_eq!(((near.0, near.1), (far.0, far.1)), ((true, false), (false, false)), "near but behind: foam goes on, no view pass");
    // A level lake nearer than the river: its exact plane, as without a river.
    let lake = world.resource_mut::<Assets<Mesh>>().add(ribbon(16.0, 10.0, 0.0, 0.0));
    let at = Transform::from_xyz(-120.0, 19.0, 0.0);
    let lake = world.spawn((WaterMeshSurface::still(lake, WaterLook::default()), at, GlobalTransform::from(at), InheritedVisibility::VISIBLE)).id();
    assert_eq!(look(&mut world, &mut schedule, Vec3::new(-110.0, 20.0, 0.0), Vec3::NEG_Y), (true, true, Some(19.0)));
    let lake = world.get::<MeshMaterial3d<WaterMaterial>>(lake).expect("drawn").0.clone();
    let p = world.resource::<Assets<WaterMaterial>>().get(&lake).expect("asset").extension.params;
    assert!(p.mirror.x == 0.0 && p.reflection.y > 0.0);
}

/// Level water keeps the rule it had before there were sloping ones: the plane is [`sf_water::reflection_plane`]'s to the bit, a
/// surface at that level reads all of its image, another level what slips unseen (`mirror.y`). The sea beside a lake and a pool, then a room's water alone (no sea); each
/// also with a river in the world that is farther off.
#[test]
fn level_water_keeps_the_exact_rule() {
    use sf_water::{reflection_plane, LevelPoint, PlaneCandidate, WaterLevels};
    let bounds = [bevy_math::Vec2::new(-60.0, -10.0), bevy_math::Vec2::new(-40.0, 10.0)];
    for (sea, river) in [(true, false), (true, true), (false, false), (false, true)] {
        let (mut world, mut schedule) = world();
        let at = Transform::from_xyz(100.0, 40.0, 0.0);
        let mut bodies = vec![PlaneCandidate { level: 3.25, bounds: if sea { Some(bounds) } else { None } }];
        let pool = WaterSurface { bounds: bodies[0].bounds, ..WaterSurface::pool(3.25, WaterLook::default()) };
        let mut level = vec![(world.spawn((pool, bevy_camera::visibility::Visibility::Inherited, InheritedVisibility::VISIBLE)).id(), 3.25)];
        if sea {
            world.insert_resource(WaterFrame { enabled: true, level: 0.1, ..WaterFrame::default() });
            level.push((world.spawn((OceanSurface, bevy_camera::visibility::Visibility::Inherited, InheritedVisibility::VISIBLE)).id(), 0.1));
            let lake = world.resource_mut::<Assets<Mesh>>().add(ribbon(16.0, 10.0, 0.0, 0.0));
            level.push((world.spawn((WaterMeshSurface::still(lake, WaterLook::default()), at, GlobalTransform::from(at), InheritedVisibility::VISIBLE)).id(), 40.0));
            bodies.push(PlaneCandidate { level: 0.1, bounds: None });
            bodies.push(PlaneCandidate { level: 40.0, bounds: Some([bevy_math::Vec2::new(100.0, -5.0), bevy_math::Vec2::new(116.0, 5.0)]) });
        }
        if river {
            let levels = std::sync::Arc::new(WaterLevels::gather((0..64_u8).map(|x| LevelPoint { at: Vec3::new(f32::from(x), 17.0 - 0.2 * f32::from(x), 0.0), area: 1.0 }), 4.0));
            let mesh = world.resource_mut::<Assets<Mesh>>().add(ribbon(64.0, 4.0, 17.0, 12.8));
            let far = Transform::from_xyz(0.0, 0.0, 900.0);
            world.spawn((WaterMeshSurface::sloping(mesh, WaterLook::default(), levels), far, GlobalTransform::from(far), InheritedVisibility::VISIBLE));
        }
        let camera = world.spawn((WaterCamera, GlobalTransform::default())).id();
        let mut seen = Vec::new();
        for eye in [Vec3::new(0.0, 1.8, 0.0), Vec3::new(-50.0, 4.9, 0.0), Vec3::new(-61.0, 5.5, 3.0), Vec3::new(99.0, 41.7, 0.0), Vec3::new(108.0, 39.0, 0.0), Vec3::new(0.0, -2.0, 0.0)] {
            for dir in [Vec3::new(1.0, -0.2, 0.0), Vec3::new(-1.0, -0.2, 0.3)] {
                world.entity_mut(camera).insert((GlobalTransform::from(Transform::from_translation(eye).looking_to(dir, Vec3::Y)), frustum(eye, dir)));
                schedule.run(&mut world);
                let plane = reflection_plane(eye, &bodies);
                let state = world.resource::<render::WaterRender>();
                assert_eq!(state.sspr.map(|s| s.level), plane, "sea {sea}, river {river}, {eye}");
                assert!(state.active && state.seen, "level water never rests");
                for (body, own) in &level {
                    let handle = world.get::<MeshMaterial3d<WaterMaterial>>(*body).expect("drawn").0.clone();
                    let p = world.resource::<Assets<WaterMaterial>>().get(&handle).expect("asset").extension.params;
                    let off = plane.is_some_and(|l| l != *own);
                    assert_eq!(p.mirror, bevy_math::Vec4::Y * if off { crate::WATER_REFLECTION_SLIP.default_value() } else { 0.0 }, "whole in its own plane");
                    let reads = plane.map_or([0.0; 2], |l| [1.0, l]);
                    assert_eq!([f32::from(u8::from(p.reflection.y > 0.0)), p.reflection.z], reads, "{own} at {eye}");
                }
                seen.push(plane);
            }
        }
        println!("sea {sea}, river {river}: {seen:?}");
    }
}

/// BG-623: a river half a metre over a sea whose bed goes on under it. From 30 m the picture mirrors in the river, not in the
/// sea below; without the river, in the sea. `water.reflection.blend` arrives.
#[test]
fn a_river_over_the_sea_is_mirrored_from_afar() {
    use bevy_math::DVec2;
    use sf_water::{LevelPoint, ShoreField, ShoreSettings, WaterLevels, WetMask};
    let (mut world, mut schedule) = world();
    let mask = WetMask::from_ground(DVec2::splat(-300.0), DVec2::splat(300.0), 4.0, 0.0, |p| Some(if p.y.abs() < 8.0 || p.x > 200.0 { -2.0 } else { 3.0 }));
    world.insert_resource(WaterShoreInput { field: Some(std::sync::Arc::new(ShoreField::bake(&mask, ShoreSettings::default()))) });
    world.insert_resource(WaterFrame { enabled: true, level: 0.0, ..WaterFrame::default() });
    // As in the game: the gate off.
    world.resource_mut::<WaterGateSettings>().enabled = false;
    let sea = world.spawn((OceanSurface, bevy_camera::visibility::Visibility::Inherited, InheritedVisibility::VISIBLE)).id();
    let eye = Vec3::new(0.0, 4.7, 38.0);
    world.spawn((WaterCamera, GlobalTransform::from(Transform::from_translation(eye).looking_to(Vec3::new(0.0, -0.1, -1.0), Vec3::Y)), frustum(eye, Vec3::NEG_Z)));
    schedule.run(&mut world);
    assert_eq!(world.resource::<render::WaterRender>().sspr.map(|s| s.level), Some(0.0), "the sea alone");
    let levels = std::sync::Arc::new(WaterLevels::gather((-75..75_i16).flat_map(|x| (-4..4_i16).map(move |z| LevelPoint { at: Vec3::new(2.0 * f32::from(x) + 1.0, 0.5, 2.0 * f32::from(z) + 1.0), area: 4.0 })), 2.0));
    let mesh = world.resource_mut::<Assets<Mesh>>().add(ribbon(300.0, 16.0, 0.5, 0.5));
    let at = Transform::default();
    world.spawn((WaterMeshSurface::sloping(mesh, WaterLook::default(), levels), at, GlobalTransform::from(at), InheritedVisibility::VISIBLE));
    schedule.run(&mut world);
    schedule.run(&mut world);
    let level = |world: &World| world.resource::<render::WaterRender>().sspr.expect("mirrors").level;
    assert!((level(&world) - 0.5).abs() < 1e-3, "{}", level(&world));
    let handle = world.get::<MeshMaterial3d<WaterMaterial>>(sea).expect("drawn").0.clone();
    let p = world.resource::<Assets<WaterMaterial>>().get(&handle).expect("asset").extension.params;
    assert!(p.reflection.y > 0.0 && p.mirror.y == crate::WATER_REFLECTION_SLIP.default_value(), "the sea keeps what slips unseen");
    world.resource_mut::<WaterReflections>().blend = 20.0;
    schedule.run(&mut world);
    assert!(level(&world) < 0.45, "a wide blend takes the sea in: {}", level(&world));
}

/// A falling sheet mirrors nothing, as before the tiles; the sheets of a look share a material, not the river's.
#[test]
fn sheets_mirror_nothing_beside_a_river_that_does() {
    use sf_water::{LevelPoint, WaterLevels};
    let (mut world, mut schedule) = world();
    let levels = std::sync::Arc::new(WaterLevels::gather([LevelPoint { at: Vec3::new(5.0, 2.0, 0.0), area: 100.0 }], 4.0));
    let spawn = |world: &mut World, body: WaterMeshSurface| world.spawn((body, Transform::default(), GlobalTransform::default(), InheritedVisibility::VISIBLE)).id();
    let mesh = world.resource_mut::<Assets<Mesh>>().add(ribbon(10.0, 10.0, 2.0, 0.0));
    let look = WaterLook::default();
    let (tile, sheets) = (spawn(&mut world, WaterMeshSurface::sloping(mesh.clone(), look, levels)), [0, 1].map(|_| spawn(&mut world, WaterMeshSurface::falling(mesh.clone(), look))));
    let eye = Vec3::new(0.0, 3.7, 0.0);
    world.spawn((WaterCamera, GlobalTransform::from(Transform::from_translation(eye).looking_to(Vec3::X, Vec3::Y)), frustum(eye, Vec3::X)));
    schedule.run(&mut world);
    let handle = |e: Entity| world.get::<MeshMaterial3d<WaterMaterial>>(e).expect("drawn").0.clone();
    let of = |e: Entity| world.resource::<Assets<WaterMaterial>>().get(&handle(e)).expect("asset").extension.params;
    assert_eq!(handle(sheets[0]), handle(sheets[1]));
    assert!(of(tile).reflection.y > 0.0 && of(tile).reflection.z == 2.0, "{}", of(tile).reflection);
    assert_eq!((of(sheets[0]).reflection.truncate(), of(sheets[0]).reflection.w), (Vec3::ZERO, 1.0), "the second bounce stays");
}

/// A river the ocean's own surface draws (its tiles hidden, their water in the level map) stays water for the visibility gate: its
/// box is there above the sea's. With no ocean shown nothing draws it, and a hidden level pool never counts.
#[test]
fn a_hidden_river_tile_stays_in_the_gate_while_the_ocean_draws_it() {
    use sf_water::{LevelPoint, WaterLevels};
    let (mut world, mut schedule) = world();
    let levels = std::sync::Arc::new(WaterLevels::gather([LevelPoint { at: Vec3::new(5.0, 0.0, 0.0), area: 100.0 }], 4.0));
    let mesh = world.resource_mut::<Assets<Mesh>>().add(ribbon(10.0, 10.0, 0.0, 0.0));
    let at = |x: f32| Transform::from_xyz(x, 40.0, 0.0);
    world.spawn((WaterMeshSurface::sloping(mesh.clone(), WaterLook::default(), levels), at(0.0), GlobalTransform::from(at(0.0)), InheritedVisibility::HIDDEN));
    world.spawn((WaterMeshSurface::still(mesh, WaterLook::default()), at(60.0), GlobalTransform::from(at(60.0)), InheritedVisibility::HIDDEN));
    world.spawn((OceanSurface, bevy_camera::visibility::Visibility::Inherited, InheritedVisibility::VISIBLE));
    let eye = Vec3::new(30.0, 120.0, 0.0);
    let camera = world.spawn((WaterCamera, GlobalTransform::from_translation(eye), frustum(eye, Vec3::NEG_Y))).id();
    let mut raised = |shown: bool| {
        world.resource_mut::<WaterFrame>().enabled = shown;
        // Twice: the first run gives the tiles their bounds.
        schedule.run(&mut world);
        schedule.run(&mut world);
        world.get::<WaterGate>(camera).expect("gated").boxes.iter().filter(|[_, hi]| hi.y > 40.0).count()
    };
    assert_eq!((raised(true), raised(false)), (1, 0));
}

/// BG-350: the ocean draws a river inside the shore square with the look of that river's own tiles, the river nearest to the
/// square's when there are two; `water.join.look` off, or no river in the map, leaves the sea's look.
#[test]
fn the_ocean_draws_a_river_of_the_map_with_the_rivers_own_look() {
    use sf_water::{LevelPoint, ShapeKind, ShapeRest, WaterLevels};
    let (mut world, mut schedule) = world();
    world.insert_resource(WaterFrame { enabled: true, ..WaterFrame::default() });
    let layout = sf_water::level_map::LevelMapLayout { levels: 1, texels: 64, finest: 1.0 };
    world.resource_mut::<crate::level_map::LevelMap>().frame = Some(crate::level_map::LevelMapFrame { layout, eye: bevy_math::DVec2::ZERO, origin_cell: bevy_math::IVec3::ZERO, sea_level: 0.0 });
    let green = WaterLook { absorption: Vec3::new(0.5, 0.1, 0.2), scattering: Vec3::new(0.1, 0.3, 0.2), roughness: 0.11, ..WaterLook::default() };
    let brown = WaterLook { absorption: Vec3::new(0.1, 0.4, 0.9), ..green };
    let mut rest = crate::RestBodies::default();
    for (id, x, look) in [("green", 0.0, green), ("brown", 500.0, brown)] {
        let levels = std::sync::Arc::new(WaterLevels::gather([LevelPoint { at: Vec3::new(5.0, 1.0, 0.0), area: 100.0 }], 4.0));
        let mesh = world.resource_mut::<Assets<Mesh>>().add(ribbon(10.0, 10.0, 1.0, 0.0));
        let at = Transform::from_xyz(x, 0.0, 0.0);
        world.spawn((WaterMeshSurface::sloping(mesh, look, levels.clone()), at, GlobalTransform::from(at), InheritedVisibility::VISIBLE));
        rest.set(id, 0, crate::RestBodySource::Shape(ShapeRest { kind: ShapeKind::Polygon, bounds: None, level: 0.0, rings: Vec::new(), points: Vec::new() }));
        rest.set_levels(id, Some(crate::RestLevels { levels, origin: Vec3::new(x, 0.0, 0.0) }));
        rest.set_drawn(id, true);
    }
    world.insert_resource(rest);
    let sea = world.spawn((OceanSurface, bevy_camera::visibility::Visibility::Inherited, InheritedVisibility::VISIBLE)).id();
    let eye = Vec3::new(10.0, 20.0, 0.0);
    world.spawn((WaterCamera, GlobalTransform::from_translation(eye), frustum(eye, Vec3::NEG_Y)));
    let mut held = |world: &mut World| {
        schedule.run(world);
        schedule.run(world);
        let handle = world.get::<MeshMaterial3d<WaterMaterial>>(sea).expect("the ocean's material").0.clone();
        world.resource::<Assets<WaterMaterial>>().get(&handle).expect("material asset").extension.params.held_look
    };
    let on = |l: WaterLook| {
        let [a, b, c] = l.table();
        [a, b, c.with_w(1.0)]
    };
    // (The caps are drawn or not by their own switch.)
    let same = |got: [bevy_math::Vec4; 3], want: [bevy_math::Vec4; 3]| got[0].truncate() == want[0].truncate() && got[1..] == want[1..];
    let near_eye = held(&mut world);
    assert!(same(near_eye, on(green)), "no square: the river nearest to the camera, {near_eye:?}");
    world.insert_resource(crate::foam_swash::WaterFoamLook { at: bevy_math::Vec2::new(480.0, 0.0), ex: bevy_math::Vec2::X, ez: bevy_math::Vec2::Y, size: 72.0, cells: 1536.0, fade: 1.0, drift_mix: 0.0 });
    let near_square = held(&mut world);
    assert!(same(near_square, on(brown)), "the river in the square, {near_square:?}");
    world.resource_mut::<crate::WaterFlowSettings>().join_look = false;
    assert_eq!(held(&mut world), [bevy_math::Vec4::ZERO; 3], "off: the sea's look");
    world.resource_mut::<crate::WaterFlowSettings>().join_look = true;
    world.resource_mut::<crate::RestBodies>().clear();
    assert_eq!(held(&mut world), [bevy_math::Vec4::ZERO; 3], "no river in the map");
}
