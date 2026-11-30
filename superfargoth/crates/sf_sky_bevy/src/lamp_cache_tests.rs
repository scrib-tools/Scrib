//! The lamp shadow cache's tracker (ROADMAP 1.25 CW-4 S3, `lamp_cache.rs`): which lamps are
//! cached, what each frame's `CachedPointShadowMap` asks the renderer for, and the switch. No
//! render world: `prepare_lights` needs a device, so the faces a lamp gets views for are read
//! from the component through the vendored decision function (`point_shadow_view_faces`), and a
//! system in `Last` stands in for the render world's feedback (every capture drawn is confirmed).

use bevy::MinimalPlugins;
use bevy_app::{App, Last, PostUpdate};
use bevy_camera::Camera3d;
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::{CubemapVisibleEntities, InheritedVisibility, ViewVisibility, VisibilitySystems};
use bevy_ecs::prelude::*;
use bevy_light::{PointLight, SimulationLightSystems};
use bevy_math::{IVec3, Vec3};
use bevy_mesh::Mesh3d;
use bevy_pbr::{
    AtlasPointShadowMap, AtlasPointShadowReport, CachedPointShadowMap, CachedPointShadowReport, PointShadowCacheStore,
    point_shadow_view_faces,
};
use bevy_transform::components::{GlobalTransform, Transform};
use sf_tunables::Type;
use sf_tunables_bevy::Tunables;
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;
use sf_world_bevy::big_space::prelude::{BigSpace, CellCoord, FloatingOrigin};
use bevy_math::Vec4;
use sf_world_bevy::{BatchedStaticCasters, CasterCell, IndexedCasterBatch, StaticCastersChanged, WorldspaceId, world_grid};

use crate::lamp_cache::{LampCacheReports, LampCacheStats, LampShadowMobility};
use crate::lamp_cache_render_tests::RenderExtract;
use crate::{BudgetedShadow, PointShadowBudget, PointShadowPlugin, ShadowMapCached, ShadowSlot};

/// What the stand-in render world saw each frame: `(view, draw, load)` of the written component.
#[derive(Resource, Default)]
struct Frames(Vec<(u8, u8, u8)>);

/// Confirms every capture of a written plan (faces drawn without loading), as the render world
/// does once their pipelines are compiled; logs the masks.
fn render_stand_in(lamps: Query<(Entity, Ref<CachedPointShadowMap>)>, mut reports: ResMut<LampCacheReports>, mut frames: ResMut<Frames>) {
    for (lamp, cached) in &lamps {
        if cached.is_changed() {
            frames.0.push((cached.view_faces, cached.draw_faces, cached.load_faces));
            let confirmed = cached.draw_faces & !cached.load_faces;
            reports.0.push((lamp, CachedPointShadowReport { plan: cached.plan, confirmed, lost: false }));
        } else {
            frames.0.push((cached.view_faces, 0, 0));
        }
    }
}

struct Room {
    app: App,
    lamp: Entity,
    camera: Entity,
    /// Statics at +X and -Y (faces 0 and 3).
    statics: [Entity; 2],
}

fn caster(app: &mut App, at: Vec3) -> Entity {
    app.world_mut()
        .spawn((
            Mesh3d::default(),
            Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5)),
            GlobalTransform::from_translation(at),
            InheritedVisibility::VISIBLE,
        ))
        .id()
}

/// A lamp (range 10 m) in a room with two statics, a viewer 5 m away, one budget slot, no fade
/// time, 100 ms frames, the cache switched `on` or not.
fn room(on: bool) -> Room {
    room_in(on, false)
}

/// [`room`], with `big_space`'s grid propagation when `grids` ([`into_grid`]).
fn room_in(on: bool, grids: bool) -> Room {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_plugins(PointShadowPlugin);
    if grids {
        app.add_plugins(BigSpaceMinimalPlugins);
    }
    app.finish();
    app.cleanup();
    app.insert_resource(PointShadowBudget { max: 1, fade_time: 0.0, ..PointShadowBudget::default() });
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)));
    app.init_resource::<Frames>().add_systems(Last, render_stand_in);
    let camera = app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 0.0, -5.0))).id();
    let lamp = app
        .world_mut()
        .spawn((
            PointLight { range: 10.0, ..Default::default() },
            BudgetedShadow::default(),
            GlobalTransform::IDENTITY,
            InheritedVisibility::VISIBLE,
            ViewVisibility::VISIBLE,
        ))
        .id();
    let statics = [caster(&mut app, Vec3::new(3.0, 0.0, 0.0)), caster(&mut app, Vec3::new(0.0, -3.0, 0.0))];
    set_switch(&mut app, on);
    Room { app, lamp, camera, statics }
}

fn set_switch(app: &mut App, on: bool) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    // These tests exercise the CW-4 cube-cache path; keep the 2D atlas switch off here.
    let atlas_id = tunables.id_of(&sf_sky::shadow_atlas::ENABLED).expect("registered");
    tunables.set(atlas_id.untyped(), false.to_value()).expect("a bool");
    let id = tunables.id_of(&sf_sky::lamp_cache::ENABLED).expect("registered");
    tunables.set(id.untyped(), on.to_value()).expect("a bool");
    // The v1 lamp cache under test (v2 is the default since 2026-11-30).
    let v2 = tunables.id_of(&sf_sky::local_shadows::V2).expect("registered");
    tunables.set(v2.untyped(), false.to_value()).expect("a bool");
}

impl Room {
    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            self.app.update();
        }
    }

    fn cached(&self) -> Option<&CachedPointShadowMap> {
        self.app.world().get::<CachedPointShadowMap>(self.lamp)
    }

    /// Face views the renderer keeps for the lamp: six on the stock path, the mask when cached.
    fn views(&self) -> u8 {
        let faces = self.cached().map(CachedPointShadowMap::faces);
        let shadowed = self.light().shadow_maps_enabled || faces.is_some();
        if shadowed { point_shadow_view_faces(faces.as_ref()) } else { 0 }
    }

    fn light(&self) -> &PointLight {
        self.app.world().get::<PointLight>(self.lamp).expect("lamp")
    }

    fn fade(&self) -> f32 {
        self.app.world().get::<ShadowSlot>(self.lamp).map_or(0.0, |s| s.fade)
    }

    fn ready(&self) -> bool {
        self.app.world().get::<ShadowMapCached>(self.lamp).is_some_and(|c| c.ready)
    }

    fn list(&self, face: usize) -> Vec<Entity> {
        self.app.world().get::<CubemapVisibleEntities>(self.lamp).expect("lists").get(face).entities.clone()
    }

    fn take_frames(&mut self) -> Vec<(u8, u8, u8)> {
        std::mem::take(&mut self.app.world_mut().resource_mut::<Frames>().0)
    }

    fn translate(&mut self, entity: Entity, by: Vec3) {
        let mut t = self.app.world_mut().get_mut::<GlobalTransform>(entity).expect("transform");
        *t = GlobalTransform::from_translation(t.translation() + by);
    }

    fn stats(&self) -> LampCacheStats {
        *self.app.world().resource::<LampCacheStats>()
    }
}

#[test]
fn still_room_ends_with_no_lamp_views_after_capture() {
    let mut room = room(true);
    room.run(1);
    assert!(!room.ready() && room.fade() < 1e-6, "a new slot shows no shadow before its faces are captured");
    room.run(5);
    let frames = room.take_frames();
    // The first written plan captures the two faces with statics (two per frame), cleared first.
    assert_eq!(frames[0], (0b1001, 0b1001, 0), "first plan: capture +X and -Y");
    assert!(room.ready(), "every face captured and confirmed");
    assert_eq!(room.views(), 0, "a clean cube has no face view");
    let cached = room.cached().expect("cached");
    assert_eq!((cached.draw_faces, cached.load_faces), (0, 0));
    assert!(!room.light().shadow_maps_enabled, "the stock scan skips a cached lamp");
    assert!((room.fade() - 1.0).abs() < 1e-6, "shadow faded in once ready");
    assert_eq!(room.list(0), vec![room.statics[0]], "the capture listed the +X static");
    assert_eq!(room.list(3), vec![room.statics[1]]);
    // Still frames draw nothing and write nothing.
    room.run(10);
    assert!(room.take_frames().iter().all(|&(view, draw, _)| view == 0 && draw == 0));
    assert_eq!(room.stats().frame.captures, 0);
}

#[test]
fn a_walker_gets_views_only_on_its_faces_then_none_after_linger() {
    let mut room = room(true);
    room.run(6);
    let walker = caster(&mut room.app, Vec3::new(0.0, 0.0, 3.0));
    room.app.world_mut().entity_mut(walker).insert(LampShadowMobility::Movable);
    room.take_frames();
    room.run(3);
    for (view, draw, load) in room.take_frames() {
        assert_eq!(view, 0b10_0000, "only the walker's face (world +Z: cube face 5) has a view");
        assert_eq!((draw, load), (0b10_0000, 0b10_0000), "drawn every frame within 16 m, over the depth");
    }
    assert_eq!(room.list(5), vec![walker]);
    assert!(room.stats().movers >= 1);

    // It walks out of range: the face lingers 0.5 s, then nothing.
    room.translate(walker, Vec3::new(0.0, 0.0, 30.0));
    room.run(2);
    assert_eq!(room.views(), 0b10_0000, "lingering");
    room.run(6);
    assert_eq!(room.views(), 0, "no view once the linger is over");
}

#[test]
fn a_spawned_static_recaptures_its_face() {
    let mut room = room(true);
    room.run(6);
    room.take_frames();
    let chair = caster(&mut room.app, Vec3::new(0.0, 0.0, -3.0));
    room.run(40);
    let frames = room.take_frames();
    // New and rigid: a mover on world -Z (cube face 4) until it settles (1 s) ...
    assert_eq!(frames[0], (0b1_0000, 0b1_0000, 0b1_0000), "drawn as a mover meanwhile");
    // ... then that face alone is captured again, cleared first, with the chair listed.
    let capture = frames.iter().position(|&(_, draw, load)| draw & 0b1_0000 != 0 && load & 0b1_0000 == 0);
    let capture = capture.expect("the -Z face is captured again");
    assert_eq!(frames[capture].1, 0b1_0000, "no other face recaptured");
    assert!(frames[capture + 1..].iter().all(|&(_, draw, _)| draw == 0), "clean after the capture");
    assert_eq!(room.list(4), vec![chair]);
    assert_eq!(room.views(), 0);
}

#[test]
fn a_moved_lamp_takes_the_stock_path_until_still() {
    let mut room = room(true);
    room.run(6);
    let lamp = room.lamp;
    room.translate(lamp, Vec3::new(0.5, 0.0, 0.0));
    room.run(2);
    assert!(room.cached().is_none(), "a moving lamp is not cached");
    assert!(room.light().shadow_maps_enabled, "stock cube map");
    assert_eq!(room.views(), 0b11_1111, "six stock face views");
    assert!((room.fade() - 1.0).abs() < 1e-6, "no pop: the stock path drew it");
    // Still for the settle time: cached again.
    room.run(12);
    assert!(room.cached().is_some(), "cached again once still");
    assert!(!room.light().shadow_maps_enabled);
}

/// The room's lamp, statics and camera under a `big_space` grid (a worldspace), placed by
/// `CellCoord` + `Transform` (`big_space` writes their `GlobalTransform`), with a floating-origin
/// proxy at the grid's cell 0. Returns the grid root and the proxy.
fn into_grid(room: &mut Room, with_camera: bool) -> (Entity, Entity) {
    let world = room.app.world_mut();
    let grid = world.spawn((BigSpace::default(), world_grid(), GlobalTransform::default())).id();
    let origin = world.spawn((CellCoord::default(), Transform::IDENTITY, FloatingOrigin, ChildOf(grid))).id();
    let mut members = vec![room.lamp, room.statics[0], room.statics[1]];
    if with_camera {
        members.push(room.camera);
    }
    for e in members {
        let at = world.get::<GlobalTransform>(e).expect("placed").translation();
        world.entity_mut(e).insert((CellCoord::default(), Transform::from_translation(at), ChildOf(grid)));
    }
    (grid, origin)
}

/// Moves a floating-origin proxy by whole cells: its grid rebases every `GlobalTransform` in it.
fn move_origin(room: &mut Room, origin: Entity, by: IVec3) {
    let mut cell = room.app.world_mut().get_mut::<CellCoord>(origin).expect("proxy");
    cell.x += by.x;
    cell.y += by.y;
    cell.z += by.z;
}

/// The floating origin moves 32 cells (8192 m) in the lamp's grid: every render-space position
/// in it jumps alike. F2: the lamp's own move test removes its grid's shift.
#[test]
fn an_origin_shift_changes_nothing() {
    let mut room = room_in(true, true);
    let (_, origin) = into_grid(&mut room, true);
    room.run(6);
    assert!(room.cached().is_some() && room.ready(), "cached and captured");
    let before = room.app.world().get::<GlobalTransform>(room.lamp).expect("lamp").translation();
    room.take_frames();
    move_origin(&mut room, origin, IVec3::new(32, 0, -32));
    room.run(30);
    let after = room.app.world().get::<GlobalTransform>(room.lamp).expect("lamp").translation();
    assert!((before - after - Vec3::new(8192.0, 0.0, -8192.0)).length() < 1e-3, "rebased: {before} -> {after}");
    assert!(room.cached().is_some(), "still cached");
    assert!(room.take_frames().iter().all(|&(view, draw, _)| view == 0 && draw == 0), "no recapture, no view");
}

/// A door into another worldspace and back (F3 check of F2): the viewer leaves the lamp's grid
/// for another one, the left grid's floating-origin proxy moves (its cell jumps, so all of its
/// `GlobalTransform`s do), the lamp keeps its slot while it fades out, then the viewer comes
/// back. Shifts are per grid, so the left worldspace's lamp never counts as moved: no moving path,
/// no recapture. With F2's active-worldspace shift it moved by three cells.
#[test]
fn a_worldspace_switch_moves_no_lamp_of_the_other_worldspace() {
    let mut room = room_in(true, true);
    room.app.insert_resource(PointShadowBudget { max: 1, fade_time: 10.0, ..PointShadowBudget::default() });
    let (a, origin) = into_grid(&mut room, true);
    let b = room.app.world_mut().spawn((BigSpace::default(), world_grid(), GlobalTransform::default())).id();
    room.app.world_mut().spawn((CellCoord::default(), Transform::IDENTITY, FloatingOrigin, ChildOf(b)));
    room.run(25); // fade 0.25 (10 s fade): still held through the 10 frames away
    assert!(room.cached().is_some() && room.ready(), "cached and captured");
    room.take_frames();

    // Through the door: the camera into grid B, A's origin proxy jumps three cells.
    let camera = room.camera;
    room.app.world_mut().entity_mut(camera).insert(ChildOf(b));
    move_origin(&mut room, origin, IVec3::new(3, 0, 0));
    for frame in 0..10 {
        room.run(1);
        assert!(room.cached().is_some(), "frame {frame}: the left worldspace's lamp left the cache");
        assert!(room.fade() > 0.0, "frame {frame}: still held while it fades out");
    }
    // And back out: the camera into A again, the proxy back.
    room.app.world_mut().entity_mut(camera).insert(ChildOf(a));
    move_origin(&mut room, origin, IVec3::new(-3, 0, 0));
    room.run(10);
    assert!(room.cached().is_some(), "cached on return");
    assert!(room.take_frames().iter().all(|&(view, draw, _)| view == 0 && draw == 0), "no recapture, no view");
}

/// A GPU instance batch (one entity, instances rewritten in place) in the room.
fn batch(room: &mut Room) -> Entity {
    use bevy_pbr::gpu_instance_batch::GpuBatchedMesh3d;
    room.app
        .world_mut()
        .spawn((GpuBatchedMesh3d { mesh: bevy_asset::Handle::default(), max_capacity: 1, ranges: Vec::new() }, InheritedVisibility::VISIBLE))
        .id()
}

/// Runs until the stand-in saw a capture (a face drawn without loading) and returns its faces.
fn next_capture(room: &mut Room, frames: usize) -> Option<u8> {
    room.take_frames();
    for _ in 0..frames {
        room.run(1);
        if let Some(&(_, draw, load)) = room.take_frames().iter().find(|&&(_, draw, load)| draw & !load != 0) {
            return Some(draw & !load);
        }
    }
    None
}

/// BG-72 (F3): a streamed cell commits instances into a scene batch next to the lamp (one entity,
/// rewritten in place: no transform, bounds or visibility change for the cache to see). Its
/// producer's box (`StaticCastersChanged`) dirties the faces it meets, and only those, which
/// recapture under the usual rate limit with the batch listed. Before, nothing recaptured.
#[test]
fn a_cell_commit_recaptures_only_the_faces_its_box_meets() {
    let mut room = room(true);
    let batch = batch(&mut room);
    room.run(6);
    assert!(room.cached().is_some() && room.ready(), "cached and captured");
    room.take_frames();
    // The cell's box, 2 m along +X (face 0) only.
    room.app.world_mut().write_message(StaticCastersChanged { min: Vec3::new(1.5, -0.5, -0.5), max: Vec3::new(2.5, 0.5, 0.5) });
    let captured = next_capture(&mut room, 30);
    assert_eq!(captured, Some(0b1), "the +X face alone recaptures");
    assert!(room.list(0).contains(&batch), "the batch is in the capture");
    assert_eq!(next_capture(&mut room, 30), None, "clean after it");
}

/// BG-72 (F3): a cell streamed out releases its batch ranges below the lamp (-Y, face 3): its
/// box recaptures that face, so the released instances' shadow (a ghost) is gone.
#[test]
fn a_cell_stream_out_recaptures_its_ghost_away() {
    let mut room = room(true);
    batch(&mut room);
    room.run(6);
    room.take_frames();
    room.app.world_mut().write_message(StaticCastersChanged { min: Vec3::new(-0.5, -2.5, -0.5), max: Vec3::new(0.5, -1.5, 0.5) });
    assert_eq!(next_capture(&mut room, 30), Some(0b1000), "the -Y face recaptures");
    // A box out of the lamp's reach touches nothing.
    room.app.world_mut().write_message(StaticCastersChanged { min: Vec3::splat(40.0), max: Vec3::splat(41.0) });
    assert_eq!(next_capture(&mut room, 30), None, "out of reach: no recapture");
}

/// BG-72 (F3), groundcover: a batch marked `NotLampShadowCaster` (the grass casting ring, which
/// follows the player) is never in a lamp's lists; an unmarked batch is.
#[test]
fn grass_batches_stay_out_of_lamp_shadows() {
    let mut room = room(true);
    let grass = batch(&mut room);
    room.app.world_mut().entity_mut(grass).insert(sf_world_bevy::NotLampShadowCaster);
    let scenery = batch(&mut room);
    room.run(6);
    assert!(room.ready());
    for face in [0, 3] {
        assert!(room.list(face).contains(&scenery) && !room.list(face).contains(&grass), "face {face}: {:?}", room.list(face));
    }
}

/// BG-73 (F3): a door arrival's lamp counts as pending until its capture is confirmed, and the
/// warm-up (at black) lifts the per-frame capture cap: all six faces in the first plan instead of
/// `capture_faces_per_frame` (2) a frame.
#[test]
fn captures_pending_until_confirmed_and_the_warmup_lifts_the_cap() {
    use bevy_ecs::system::SystemState;

    use crate::lamp_cache::{LampCaptureWarmup, LampCapturesPending};

    let count = |room: &mut Room| {
        let mut state: SystemState<LampCapturesPending> = SystemState::new(room.app.world_mut());
        state.get(room.app.world()).expect("valid").count(Vec3::ZERO, 50.0)
    };
    let six_faces = |room: &mut Room| {
        for at in [Vec3::new(-3.0, 0.0, 0.0), Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.0, 0.0, 3.0), Vec3::new(0.0, 0.0, -3.0)] {
            caster(&mut room.app, at);
        }
    };
    let mut room = room(true);
    six_faces(&mut room);
    room.run(1);
    assert_eq!(count(&mut room), 1, "held, not captured yet");
    let first = room.take_frames().iter().map(|&(_, draw, load)| draw & !load).find(|&d| d != 0);
    assert_eq!(first.map(u8::count_ones), Some(2), "capped: two faces a frame");
    room.run(6);
    assert!(room.ready());
    assert_eq!(count(&mut room), 0, "captured and confirmed: nothing pending");

    let mut room = room_in(true, false);
    six_faces(&mut room);
    room.app.insert_resource(LampCaptureWarmup(true));
    room.run(1);
    let first = room.take_frames().iter().map(|&(_, draw, load)| draw & !load).find(|&d| d != 0);
    assert_eq!(first, Some(0b11_1111), "warm-up: every face in the first plan");
}

/// BG-70 (F2): a lamp whose loose statics in reach are mostly its own lantern meshes (they move
/// with it), plus a GPU instance batch, is carried 0.5 m. The old test voted over its non-batch
/// statics (> half shifted relative to it): its two lantern meshes voted "still" against the one
/// wall, the batch did not vote, and the old capture was sampled from the new place.
#[test]
fn a_lamp_moved_with_its_own_meshes_leaves_the_cache() {
    use bevy_pbr::gpu_instance_batch::GpuBatchedMesh3d;

    let mut room = room(true);
    room.app.world_mut().despawn(room.statics[1]);
    let lantern = [caster(&mut room.app, Vec3::new(0.0, 0.3, 0.0)), caster(&mut room.app, Vec3::new(0.0, -0.3, 0.0))];
    room.app.world_mut().spawn((
        GpuBatchedMesh3d { mesh: bevy_asset::Handle::default(), max_capacity: 1, ranges: Vec::new() },
        InheritedVisibility::VISIBLE,
    ));
    room.run(6);
    assert!(room.cached().is_some() && room.ready(), "cached and captured");
    let lamp = room.lamp;
    for e in [lamp, lantern[0], lantern[1]] {
        room.translate(e, Vec3::new(0.5, 0.0, 0.0));
    }
    room.run(1);
    assert!(room.cached().is_none(), "out of the cache the frame it moved");
    assert!(room.light().shadow_maps_enabled, "drawn on the stock (moving) path");
    room.take_frames();
    room.run(14); // the settle time (1 s), the admission, its capture and confirmation
    assert!(room.cached().is_some() && room.ready(), "cached again once still, at its new place");
    assert!(room.take_frames().iter().any(|&(_, draw, load)| draw & !load != 0), "captured again");
}

/// Atlas mode at 120 fps with the stand-in confirming atlas captures (static draws).
fn atlas_room() -> Room {
    let mut room = room(true);
    {
        let mut tunables = room.app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id_of(&sf_sky::shadow_atlas::ENABLED).expect("registered");
        tunables.set(id.untyped(), true.to_value()).expect("a bool");
    }
    room.app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_micros(8_333)));
    room.app.add_systems(Last, confirm_atlas_captures);
    room
}

/// The render world's atlas feedback: every static capture drawn is confirmed.
fn confirm_atlas_captures(lamps: Query<(Entity, Ref<AtlasPointShadowMap>)>, mut reports: ResMut<crate::LampShadowAtlasReports>) {
    for (lamp, map) in &lamps {
        let confirmed = map.draw_faces & !map.draw_to_live;
        if map.is_changed() && confirmed != 0 {
            reports.0.push((lamp, AtlasPointShadowReport { plan: map.plan, confirmed, ..Default::default() }));
        }
    }
}

fn atlas_map(room: &Room) -> Option<AtlasPointShadowMap> {
    room.app.world().get::<AtlasPointShadowMap>(room.lamp).copied()
}

/// On the moving path: the Live Atlas only, nothing in the Static Atlas.
fn on_moving_path(room: &Room) -> bool {
    atlas_map(room).is_some_and(|a| a.static_rects == [None; 6] && a.draw_static_rects == [None; 6])
}

/// BG-71 (F2): an unmarked lamp carried slowly (0.5 mm per frame at 120 fps, 6 cm/s, turning every
/// quarter second) after a first move. "Still" used to be judged frame to frame at 1 mm against
/// one static (possibly the lantern's own mesh): it settled after 1 s while moving and was
/// admitted as a static lamp at fade 0. Now the lamp's own displacement from where it last moved
/// counts, so it stays on the moving path for as long as it moves.
#[test]
fn an_unmarked_lamp_carried_slowly_keeps_the_moving_path() {
    const FRAMES: usize = 360;
    const STEP_M: f32 = 5e-4;
    const TURN_FRAMES: usize = 30;

    let mut room = atlas_room();
    let lantern = caster(&mut room.app, Vec3::new(0.0, 0.3, 0.0));
    room.run(12);
    assert!(atlas_map(&room).is_some_and(|a| a.draw_static_rects.iter().any(Option::is_some)), "a static lamp first");
    let lamp = room.lamp;
    for e in [lamp, lantern] {
        room.translate(e, Vec3::new(0.5, 0.0, 0.0));
    }
    room.run(1);
    assert!(on_moving_path(&room), "moved: the moving path at once: {:?}", atlas_map(&room));
    for frame in 0..FRAMES {
        let dir = if (frame / TURN_FRAMES).is_multiple_of(2) { 1.0 } else { -1.0 };
        for e in [lamp, lantern] {
            room.translate(e, Vec3::new(STEP_M * dir, 0.0, 0.0));
        }
        room.run(1);
        assert!(on_moving_path(&room), "frame {frame}: a moving lamp settled: {:?}", atlas_map(&room));
    }
}

/// Carried, then put down: drives the lamp until it is back in the Static Atlas, ready, and
/// returns every frame's fade from the put-down on.
fn put_down(room: &mut Room) -> Vec<f32> {
    use crate::CarriedLight;

    let lamp = room.lamp;
    room.app.world_mut().entity_mut(lamp).insert(CarriedLight);
    for _ in 0..30 {
        room.translate(lamp, Vec3::new(0.01, 0.0, 0.0));
        room.run(1);
    }
    assert!(on_moving_path(room) && (room.fade() - 1.0).abs() < 1e-6, "carried, shadowed: {:?}", atlas_map(room));
    room.app.world_mut().entity_mut(lamp).remove::<CarriedLight>();
    let mut fades = Vec::new();
    for _ in 0..240 {
        room.run(1);
        fades.push(room.fade());
        let map = atlas_map(room).expect("an atlas lamp");
        if room.ready() && map.static_rects.iter().any(Option::is_some) && map.live_rects == [None; 6] {
            break;
        }
    }
    let map = atlas_map(room).expect("an atlas lamp");
    assert!(room.ready() && map.static_rects.iter().any(Option::is_some), "a confirmed static lamp: {map:?}");
    assert_eq!(map.live_rects, [None; 6], "the kept live depth freed once captured (no movers)");
    fades
}

/// BG-71 put-down (F2): a lamp leaving the moving path keeps sampling its last live depth until
/// its static capture is confirmed, so the fade never drops (it used to restart at 0 and wait for
/// six captures); `shadow.lamp.cache.settle_handover` off is the old hand-over (the A/B arm).
#[test]
fn a_put_down_lamp_keeps_its_shadow_until_captured() {
    let mut room = atlas_room();
    let fades = put_down(&mut room);
    assert!(fades.iter().all(|f| (f - 1.0).abs() < 1e-6), "the fade never dropped: {fades:?}");

    let mut room = atlas_room();
    {
        let mut tunables = room.app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id_of(&sf_sky::lamp_cache::SETTLE_HANDOVER).expect("registered");
        tunables.set(id.untyped(), false.to_value()).expect("a bool");
    }
    let fades = put_down(&mut room);
    assert!(fades.contains(&0.0), "off: the old hand-over restarts the fade at 0: {fades:?}");
}

#[test]
fn switch_off_is_the_stock_path() {
    let mut room = room(false);
    room.run(6);
    assert!(room.cached().is_none());
    assert!(room.app.world().get::<ShadowMapCached>(room.lamp).is_none());
    assert!(room.light().shadow_maps_enabled, "the budget's stock cube map");
    assert_eq!(room.views(), 0b11_1111, "six face views, as today");
    assert!((room.fade() - 1.0).abs() < 1e-6);
    assert!(room.list(0).is_empty(), "the cache wrote no list");
    assert_eq!(room.app.world().resource::<PointShadowCacheStore>().layers, 0, "no store texture");
    assert_eq!(room.stats(), LampCacheStats::default());
}

#[test]
fn flipping_the_switch_live_both_ways() {
    let mut room = room(false);
    room.run(3);
    set_switch(&mut room.app, true);
    for _ in 0..6 {
        room.run(1);
        assert!((room.fade() - 1.0).abs() < 1e-6, "the stock path's fade kept through the switch (no pop)");
    }
    assert!(room.cached().is_some() && room.ready(), "on: cached and captured");
    assert_eq!(room.views(), 0);
    assert!(room.app.world().resource::<PointShadowCacheStore>().layers > 0);

    set_switch(&mut room.app, false);
    room.run(1);
    assert!(room.cached().is_none() && room.app.world().get::<ShadowMapCached>(room.lamp).is_none(), "off: components gone");
    assert!(room.light().shadow_maps_enabled, "stock cube map again");
    assert_eq!(room.views(), 0b11_1111);
    assert!((room.fade() - 1.0).abs() < 1e-6, "no pop");
    assert_eq!(room.app.world().resource::<PointShadowCacheStore>().layers, 0);

    room.take_frames();
    set_switch(&mut room.app, true);
    for _ in 0..6 {
        room.run(1);
        assert!((room.fade() - 1.0).abs() < 1e-6, "no pop on again");
    }
    assert!(room.cached().is_some() && room.ready(), "on again: captured again");
    assert_eq!(room.take_frames().iter().filter(|f| f.1 != 0).count(), 1, "one capture plan (two faces), confirmed");
    assert_eq!(room.views(), 0);
}

/// Stand-in for `bevy_light`'s `check_point_light_mesh_visibility`: a shadowed lamp's six lists,
/// each caster in range on the face of its dominant axis; unshadowed (cached) lamps untouched.
fn stock_visibility(
    mut lamps: Query<(&PointLight, &GlobalTransform, &mut CubemapVisibleEntities)>,
    casters: Query<(Entity, &GlobalTransform), With<Mesh3d>>,
) {
    for (light, at, mut lists) in &mut lamps {
        if !light.shadow_maps_enabled {
            continue;
        }
        for face in 0..6 {
            lists.get_mut(face).entities.clear();
        }
        for (caster, t) in &casters {
            let d = t.translation() - at.translation();
            if d.length() > light.range {
                continue;
            }
            let a = d.abs();
            let face = if a.x >= a.y && a.x >= a.z {
                usize::from(d.x < 0.0)
            } else if a.y >= a.z {
                2 + usize::from(d.y < 0.0)
            } else {
                4 + usize::from(d.z > 0.0)
            };
            lists.get_mut(face).entities.push(caster);
        }
    }
}

/// The live handover the owner did (2026-11-17 crash): a stock lamp, the switch flipped on, the
/// lamp moving (stock path with the very lists it had before), still again (cached), the switch
/// off and on again. After every frame the render app's extraction runs and each face view
/// `prepare_lights` would create has its list.
#[test]
fn every_face_view_has_its_list_through_live_switches_and_moves() {
    let mut room = room(false);
    room.app.add_systems(
        PostUpdate,
        stock_visibility
            .in_set(SimulationLightSystems::CheckLightVisibility)
            .after(VisibilitySystems::VisibilityPropagate),
    );
    let mut extract = RenderExtract::new();
    extract.link(room.app.world_mut(), room.lamp);
    let mut step = |room: &mut Room, frames: usize, what: &str| {
        for _ in 0..frames {
            room.run(1);
            extract.extract(room.app.world_mut());
            let missing = extract.faces_without_list();
            assert!(missing.is_empty(), "{what}: face views without a list: {missing:?}");
        }
    };

    step(&mut room, 3, "stock");
    assert_eq!(room.list(0), vec![room.statics[0]], "the stand-in lists the stock faces");
    set_switch(&mut room.app, true);
    step(&mut room, 6, "switched on");
    assert!(room.cached().is_some() && room.ready());

    let lamp = room.lamp;
    room.translate(lamp, Vec3::new(0.5, 0.0, 0.0));
    step(&mut room, 2, "moved");
    assert!(room.cached().is_none() && room.light().shadow_maps_enabled, "stock path while moving");
    step(&mut room, 12, "settling");
    assert!(room.cached().is_some(), "cached again once still");

    set_switch(&mut room.app, false);
    step(&mut room, 2, "switched off");
    assert!(room.cached().is_none() && room.light().shadow_maps_enabled);
    set_switch(&mut room.app, true);
    step(&mut room, 6, "switched on again");
    assert!(room.cached().is_some());
}

/// SH-33 (2026-11-20): an atlas rect is sampled only once a draw went into it since it was
/// (re)allocated; before, Live tiles were sampled on the mover scheduler's skip frames and read
/// another lamp's old depth (flashing stray shadows).
#[test]
fn atlas_rects_publish_only_after_their_first_draw() {
    use crate::lamp_cache::AtlasWritten;
    const A: [u16; 3] = [0, 0, 256];
    const B: [u16; 3] = [256, 0, 256];
    let none = [None; 6];
    let one = |r: [u16; 3]| {
        let mut rects = [None; 6];
        rects[2] = Some(r);
        rects
    };
    let mut w = AtlasWritten::default();

    // Static rect captured the frame it is allocated: published at once.
    let (s, _) = w.gate(one(A), none, 1 << 2, 0);
    assert_eq!(s, one(A));
    // Live rect allocated for a visible mover on a skip frame: not sampled yet.
    let (s, l) = w.gate(one(A), one(B), 0, 0);
    assert_eq!((s, l), (one(A), none));
    // Movers drawn into it: published, and stays published on later skip frames.
    let (_, l) = w.gate(one(A), one(B), 0, 1 << 2);
    assert_eq!(l, one(B));
    let (_, l) = w.gate(one(A), one(B), 0, 0);
    assert_eq!(l, one(B));
    // Tier resize: the new Static rect waits for its recapture.
    let (s, _) = w.gate(one(B), none, 0, 0);
    assert_eq!(s, none);
    let (s, _) = w.gate(one(B), none, 1 << 2, 0);
    assert_eq!(s, one(B));
    // Freed and later reallocated at the same place: unwritten again.
    let (s, _) = w.gate(none, none, 0, 0);
    assert_eq!(s, none);
    let (s, _) = w.gate(one(B), none, 0, 0);
    assert_eq!(s, none);
}

/// SH-34 (2026-11-22): a carried torch's idle sway is slower than the 1 mm per frame "still" test,
/// so it used to settle, be admitted as a static lamp (fade back to zero, six captures, fade in)
/// and be thrown back to the moving path by its next faster movement, every second or two. With
/// [`CarriedLight`] it stays in the Live Atlas; without it, it is a static lamp again.
#[test]
fn a_carried_light_stays_on_the_moving_path_until_put_down() {
    use bevy_pbr::AtlasPointShadowMap;

    use crate::CarriedLight;

    /// 120 fps.
    const FRAME: std::time::Duration = std::time::Duration::from_micros(8_333);
    /// Three seconds of frames.
    const FRAMES: usize = 360;
    /// Idle sway: 0.2 mm per frame (0.024 m/s), turning every quarter second.
    const STEP_M: f32 = 2e-4;
    const TURN_FRAMES: usize = 30;

    let mut room = room(true);
    {
        let mut tunables = room.app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id_of(&sf_sky::shadow_atlas::ENABLED).expect("registered");
        tunables.set(id.untyped(), true.to_value()).expect("a bool");
    }
    room.app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(FRAME));
    let lamp = room.lamp;
    let atlas = |room: &Room| room.app.world().get::<AtlasPointShadowMap>(lamp).copied();
    let on_static_path = |room: &Room| atlas(room).is_some_and(|a| a.draw_static_rects.iter().any(Option::is_some));
    let on_moving_path = |room: &Room| {
        atlas(room).is_some_and(|a| a.static_rects == [None; 6] && a.draw_static_rects == [None; 6]) && room.ready()
    };

    // Held and swaying: on the moving path from the first frames, and it never leaves it.
    room.app.world_mut().entity_mut(lamp).insert(CarriedLight);
    let mut fade = 0.0_f32;
    for frame in 0..FRAMES {
        let dir = if (frame / TURN_FRAMES).is_multiple_of(2) { 1.0 } else { -1.0 };
        room.translate(lamp, Vec3::new(STEP_M * dir, 0.0, 0.0));
        room.run(1);
        if frame >= 2 {
            assert!(on_moving_path(&room), "frame {frame}: a carried light left the moving path: {:?}", atlas(&room));
            assert!(atlas(&room).is_some_and(|a| a.draw_faces != 0), "frame {frame}: redrawn every frame");
        }
        assert!(room.fade() >= fade, "frame {frame}: the shadow faded back from {fade} to {}", room.fade());
        fade = room.fade();
    }
    assert!((fade - 1.0).abs() < 1e-6, "the carried light's shadow faded in: {fade}");

    // Put down (mark removed, no more movement): a static lamp again after the settle time.
    room.app.world_mut().entity_mut(lamp).remove::<CarriedLight>();
    let admitted = (0..FRAMES).find(|_| {
        room.run(1);
        on_static_path(&room)
    });
    assert!(admitted.is_some(), "a put-down light is admitted as a static lamp: {:?}", atlas(&room));
    assert!(admitted.is_some_and(|f| f >= 60), "not before the settle time: frame {admitted:?}");

    // Grabbed again without moving: out of the static path at once.
    room.app.world_mut().entity_mut(lamp).insert(CarriedLight);
    room.run(2);
    assert!(on_moving_path(&room), "a grabbed light is back on the moving path: {:?}", atlas(&room));
}

/// F4b (2026-11-22): new holders used to enter the Static Atlas in query order, so when it was
/// nearly full a far lamp listed first took the tiles of the lamp next to the viewer. They now
/// enter by [`ShadowSlot::importance`]: a Static Atlas with room for four tiles (no handover
/// reserve), eight lamps with one static face each, the far ones first and last in spawn order.
#[test]
fn a_full_static_atlas_goes_to_the_most_important_lamps() {
    use bevy_pbr::AtlasPointShadowMap;

    /// Each lamp's place along Z from the viewer, in spawn order; the four nearest are in the middle.
    const OFFSETS_M: [f32; 8] = [-6.0, 7.0, 1.0, -2.0, 3.0, -4.0, 5.0, -8.0];
    /// Static Atlas side: four tiles of the 512 tier every lamp here asks for.
    const STATIC_PX: u32 = 1024;
    const TILES: usize = 4;

    let mut room = room(true);
    // A slot for every lamp: the atlas, not the count, is what runs short here.
    room.app.insert_resource(PointShadowBudget { max: OFFSETS_M.len(), fade_time: 0.0, ..PointShadowBudget::default() });
    {
        let mut tunables = room.app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id_of(&sf_sky::shadow_atlas::ENABLED).expect("registered");
        tunables.set(id.untyped(), true.to_value()).expect("a bool");
        let id = tunables.id_of(&sf_sky::shadow_atlas::STATIC_SIZE_PX).expect("registered");
        tunables.set(id.untyped(), STATIC_PX.to_value()).expect("a count");
        // Every lamp here asks for the 512 tier: the distance tiers (all within 10 m).
        let id = tunables.id_of(&sf_sky::shadow_atlas::SCREEN_TIERS).expect("registered");
        tunables.set(id.untyped(), false.to_value()).expect("a bool");
        // No texels held back for handovers: the whole atlas is for admissions.
        let id = tunables.id_of(&sf_sky::shadow_atlas::HANDOVER_SPARES).expect("registered");
        tunables.set(id.untyped(), 0_u32.to_value()).expect("a count");
    }
    // Only this test's lamps and statics.
    for entity in [room.lamp, room.statics[0], room.statics[1]] {
        room.app.world_mut().despawn(entity);
    }
    let eye = room.app.world().get::<GlobalTransform>(room.camera).expect("camera").translation();
    // A lamp of 1 m reach with one small static on its +X face, out of every other lamp's reach.
    let lamps: Vec<(Entity, f32)> = OFFSETS_M
        .iter()
        .map(|&offset| {
            let at = eye + Vec3::new(0.0, 0.0, offset);
            let world = room.app.world_mut();
            world.spawn((
                Mesh3d::default(),
                Aabb::from_min_max(Vec3::splat(-0.1), Vec3::splat(0.1)),
                GlobalTransform::from_translation(at + Vec3::new(0.5, 0.0, 0.0)),
                InheritedVisibility::VISIBLE,
            ));
            let lamp = world
                .spawn((
                    PointLight { range: 1.0, ..Default::default() },
                    BudgetedShadow::default(),
                    GlobalTransform::from_translation(at),
                    InheritedVisibility::VISIBLE,
                    ViewVisibility::VISIBLE,
                ))
                .id();
            (lamp, offset.abs())
        })
        .collect();

    room.run(5);

    let world = room.app.world();
    let mut by_distance = lamps.clone();
    by_distance.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (lamp, distance) in &lamps {
        let slot = world.get::<ShadowSlot>(*lamp).expect("every lamp is ranked and holds a slot");
        assert!(slot.held && slot.importance > 0.0, "the lamp at {distance} m holds a ranked slot: {slot:?}");
    }
    for pair in by_distance.windows(2) {
        let score = |lamp: Entity| world.get::<ShadowSlot>(lamp).expect("slot").importance;
        assert!(score(pair[0].0) > score(pair[1].0), "the nearer lamp scores higher: {pair:?}");
    }
    let with_tiles = |lamp: Entity| world.get::<AtlasPointShadowMap>(lamp).is_some();
    let holders: Vec<f32> = by_distance.iter().filter(|(lamp, _)| with_tiles(*lamp)).map(|(_, d)| *d).collect();
    let nearest: Vec<f32> = by_distance.iter().take(TILES).map(|(_, d)| *d).collect();
    assert_eq!(holders, nearest, "the Static Atlas holds the nearest lamps (distances in metres)");
    let (farthest, distance) = by_distance[by_distance.len() - 1];
    assert!(!with_tiles(farthest), "the lamp at {distance} m has no tiles");
}

/// A scene batch whose instances are listed in [`BatchedStaticCasters`] (F4).
fn listed_batch(room: &mut Room) -> Entity {
    let batch = batch(room);
    room.app.world_mut().entity_mut(batch).insert(IndexedCasterBatch);
    batch
}

/// Lists one cell (the origin's, render space = cell space) with these instance spheres.
fn list_cell(room: &mut Room, spheres: &[Vec4]) {
    room.app.world_mut().resource_mut::<BatchedStaticCasters>().insert(
        WorldspaceId::from("test"),
        IVec3::ZERO,
        CasterCell::new(IVec3::ZERO, spheres.to_vec()),
    );
}

/// The faces the lamp has Static Atlas tiles for (published or being drawn).
fn tile_faces(room: &Room) -> u8 {
    atlas_map(room).map_or(0, |a| {
        (0..6).filter(|&f| a.static_rects[f].is_some() || a.draw_static_rects[f].is_some()).fold(0, |m, f| m | (1 << f))
    })
}

/// The lamp's Static Atlas tile size.
fn tile_px(room: &Room) -> Option<u16> {
    atlas_map(room).and_then(|a| a.static_rects.iter().chain(a.draw_static_rects.iter()).flatten().map(|r| r[2]).max())
}

/// BG-75 (F4): a scene batch has no CPU bounds, so it counted on all six faces of every lamp:
/// six tiles per lamp, the Static Atlas full at a few lamps. A batch whose instances are listed
/// counts on the faces they meet only: here the -Z face (4), beside the room's +X (0) and -Y (3)
/// statics. Without the fix the lamp held six tiles.
#[test]
fn a_listed_batch_takes_only_the_faces_its_instances_meet() {
    let mut room = atlas_room();
    list_cell(&mut room, &[Vec4::new(0.0, 0.0, -3.0, 0.5)]);
    listed_batch(&mut room);
    room.run(10);
    assert_eq!(tile_faces(&room), 0b01_1001, "+X and -Y statics, -Z batch instance");
    // A cell commits an instance above the lamp: its box comes with the listing, +Y joins.
    list_cell(&mut room, &[Vec4::new(0.0, 0.0, -3.0, 0.5), Vec4::new(0.0, 3.0, 0.0, 0.5)]);
    room.app.world_mut().write_message(StaticCastersChanged { min: Vec3::new(-0.5, 2.5, -0.5), max: Vec3::new(0.5, 3.5, 0.5) });
    room.run(10);
    assert_eq!(tile_faces(&room), 0b01_1101, "+Y added by the commit");
}

/// F4: a batch nobody lists (another producer) still counts on every face, the safe side.
#[test]
fn an_unlisted_batch_still_counts_on_every_face() {
    let mut room = atlas_room();
    list_cell(&mut room, &[Vec4::new(0.0, 0.0, -3.0, 0.5)]);
    batch(&mut room);
    room.run(10);
    assert_eq!(tile_faces(&room), 0b11_1111);
}

/// BG-75, BG-4 (F4): the lamp's tiles follow its size on screen. Its 10 m reach seen from 2 m
/// fills the screen: the 1024 tier, which the distance tiers never gave (512 within 10 m).
/// Walked back to 35 m it covers 154 px (196 wanted, under 241 with the hysteresis): past the
/// cooldown it drops to the 256 tier.
#[test]
fn lamp_tiles_follow_the_lamps_size_on_screen() {
    let mut room = atlas_room();
    // The budget's fade band reaches past 35 m.
    room.app.insert_resource(PointShadowBudget { max: 1, fade_time: 0.0, fade_start: 50.0, fade_end: 60.0, ..PointShadowBudget::default() });
    *room.app.world_mut().get_mut::<GlobalTransform>(room.camera).expect("camera") = GlobalTransform::from_xyz(0.0, 0.0, -2.0);
    room.run(10);
    assert_eq!(tile_px(&room), Some(1024), "screen-dominant at 2 m");
    assert_eq!(room.app.world().resource::<crate::LampShadowAtlasStats>().atlas.lamps_by_tier[3], 1, "counted in the 1024 tier");
    *room.app.world_mut().get_mut::<GlobalTransform>(room.camera).expect("camera") = GlobalTransform::from_xyz(0.0, 0.0, -35.0);
    // 2 s cooldown at 8.3 ms frames, then the recapture.
    room.run(300);
    assert_eq!(tile_px(&room), Some(256), "154 px at 35 m (1080 px fallback, cot 1): the 256 tier");
}

/// BG-79 (F8): under `shadow.lamp.bias.texel` a lamp's own model (its [`crate::LampFixture`])
/// casts nothing into its shadow and the light takes `shadow.lamp.near_m` with no meter bias; the
/// switch off re-admits the lamp with its spawn values and the fixture back in its lists.
#[test]
fn a_lamps_own_fixture_stays_out_of_its_shadow_and_the_bias_switch_readmits_it() {
    let set = |room: &mut Room, on: bool| {
        let mut tunables = room.app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id_of(&sf_sky::shadow_atlas::TEXEL_BIAS).expect("registered");
        tunables.set(id.untyped(), on.to_value()).expect("a bool");
    };
    let mut room = atlas_room();
    set(&mut room, true); // the F8 arm (off by default since SH-43)
    let spawn = (room.light().shadow_depth_bias, room.light().shadow_map_near_z);
    let fixture = room.app.world_mut().spawn(GlobalTransform::from_xyz(2.0, 0.0, 0.0)).id();
    let cage = caster(&mut room.app, Vec3::new(2.0, 0.0, 0.0));
    room.app.world_mut().entity_mut(cage).insert(ChildOf(fixture));
    room.app.world_mut().entity_mut(room.lamp).insert(crate::LampFixture(fixture));
    room.run(12);
    assert!(room.ready(), "captured");
    assert!(room.list(0).contains(&room.statics[0]) && !room.list(0).contains(&cage), "+X: the static, not its own cage: {:?}", room.list(0));
    let near = sf_sky::shadow_atlas::NEAR_M.default_value();
    assert_eq!((room.light().shadow_depth_bias, room.light().shadow_map_near_z), (0.0, near), "texel bias: no meter bias, the low near plane");

    set(&mut room, false);
    room.run(12);
    assert_eq!((room.light().shadow_depth_bias, room.light().shadow_map_near_z), spawn, "off: the spawn values");
    assert!(room.ready() && room.list(0).contains(&cage), "re-admitted (a fresh scan) with its cage casting: {:?}", room.list(0));

    set(&mut room, true);
    room.run(12);
    assert!(room.ready() && !room.list(0).contains(&cage), "on again: the cage out again");
}
