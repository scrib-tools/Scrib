//! The local shadows host (`local_shadows.rs`, spec `local-shadows.md` v2 §6 L2), headless: a
//! system in `Last` stands in for the render world and confirms every draw of the written
//! `AtlasPointShadowMap` (static faces in `confirmed`, live ones in `confirmed_live`), read back
//! the next frame as `PointShadowAtlasFeedback` would be.

use bevy::MinimalPlugins;
use bevy_app::{App, Last};
use bevy_camera::Camera3d;
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::{CubemapVisibleEntities, InheritedVisibility, ViewVisibility};
use bevy_ecs::prelude::*;
use bevy_light::PointLight;
use bevy_math::Vec3;
use bevy_mesh::Mesh3d;
use bevy_mesh::skinning::SkinnedMesh;
use bevy_pbr::{AtlasPointShadowMap, AtlasPointShadowReport};
use bevy_transform::components::GlobalTransform;
use sf_tunables::Type;
use sf_tunables_bevy::Tunables;

use crate::lamp_cache::LampShadowMobility;
use crate::local_shadows::LocalShadowsStats;
use crate::{BudgetedShadow, CarriedLight, LampShadowAtlasReports, PointShadowBudget, PointShadowPlugin, ShadowMapCached};

/// Faces of the room's statics: +X (0) and -Y (3).
const STATIC_FACES: u8 = 0b00_1001;

/// What the stand-in render world drew each frame: `(draw_faces, draw_to_live)`.
#[derive(Resource, Default)]
struct Drawn(Vec<(u8, u8)>);

/// Casters whose mesh the stand-in render world has not prepared yet (the upload budget): a face
/// whose list holds one is drawn but not confirmed, as `finalize_point_shadow_atlas_views` reports
/// it with the caster pending (SH-44).
#[derive(Resource, Default)]
struct Unprepared(Vec<Entity>);

fn render_stand_in(
    lamps: Query<(Entity, Ref<AtlasPointShadowMap>, &CubemapVisibleEntities)>,
    unprepared: Res<Unprepared>,
    mut reports: ResMut<LampShadowAtlasReports>,
    mut drawn: ResMut<Drawn>,
) {
    for (lamp, map, lists) in &lamps {
        let (draw, live) = if map.is_changed() { (map.draw_faces, map.draw_to_live) } else { (0, 0) };
        drawn.0.push((draw, live));
        if draw != 0 {
            let pending = (0..6).filter(|f| lists.get(*f).entities.iter().any(|e| unprepared.0.contains(e))).fold(0u8, |m, f| m | (1 << f));
            let complete = draw & !pending;
            let report = AtlasPointShadowReport { plan: map.plan, confirmed: complete & !live, confirmed_live: complete & live, lost: false };
            reports.0.push((lamp, report));
        }
    }
}

struct Room {
    app: App,
    lamp: Entity,
    statics: [Entity; 2],
}

fn caster(app: &mut App, at: Vec3) -> Entity {
    app.world_mut()
        .spawn((
            Mesh3d::default(),
            Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5)),
            GlobalTransform::from_translation(at),
            InheritedVisibility::VISIBLE,
            ViewVisibility::default(),
        ))
        .id()
}

fn set<T: Type + Sync>(app: &mut App, def: &sf_tunables::Def<T>, value: T) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id_of(def).expect("registered");
    tunables.set(id.untyped(), value.to_value()).expect("value of the def's type");
}

/// A lamp (range 10 m) with two static casters (world geometry), a viewer 5 m away, one budget
/// slot without fade time, the atlas on and `shadow.lamp.v2` = `v2`.
fn room(v2: bool) -> Room {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_plugins(PointShadowPlugin);
    app.finish();
    app.cleanup();
    app.insert_resource(PointShadowBudget { max: 1, fade_time: 0.0, ..PointShadowBudget::default() });
    app.init_resource::<Drawn>().init_resource::<Unprepared>().add_systems(Last, render_stand_in);
    app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 0.0, -5.0)));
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
    for e in statics {
        app.world_mut().entity_mut(e).insert(LampShadowMobility::Static);
    }
    set(&mut app, &sf_sky::shadow_atlas::ENABLED, true);
    set(&mut app, &sf_sky::local_shadows::V2, v2);
    Room { app, lamp, statics }
}

impl Room {
    fn run(&mut self, frames: usize) -> Vec<(u8, u8)> {
        self.app.world_mut().resource_mut::<Drawn>().0.clear();
        for _ in 0..frames {
            self.app.update();
        }
        std::mem::take(&mut self.app.world_mut().resource_mut::<Drawn>().0)
    }

    fn map(&self) -> AtlasPointShadowMap {
        *self.app.world().get::<AtlasPointShadowMap>(self.lamp).expect("an atlas lamp")
    }

    fn ready(&self) -> bool {
        self.app.world().get::<ShadowMapCached>(self.lamp).is_some_and(|c| c.ready)
    }

    fn stats(&self) -> LocalShadowsStats {
        *self.app.world().resource::<LocalShadowsStats>()
    }

    fn translate(&mut self, entity: Entity, by: Vec3) {
        let mut at = self.app.world_mut().get_mut::<GlobalTransform>(entity).expect("placed");
        *at = GlobalTransform::from_translation(at.translation() + by);
    }

    fn list(&self, face: usize) -> Vec<Entity> {
        self.app.world().get::<CubemapVisibleEntities>(self.lamp).expect("a point light").get(face).entities.clone()
    }
}

/// Static draws per face over `frames`.
fn static_draws(frames: &[(u8, u8)], face: usize) -> usize {
    frames.iter().filter(|(draw, live)| (draw & !live) & (1 << face) != 0).count()
}

/// Live draws per face over `frames`.
fn live_draws(frames: &[(u8, u8)], face: usize) -> usize {
    frames.iter().filter(|(_, live)| live & (1 << face) != 0).count()
}

/// `shadow.lamp.static_faces_per_frame` reaches the policy live: a new lamp's two faces with casters
/// are drawn in one frame without a limit, and one a frame at 1.
#[test]
fn the_face_limit_spreads_a_new_lamps_draws() {
    for (limit, most) in [(384, 2), (1, 1)] {
        let mut room = room(true);
        set(&mut room.app, &sf_sky::local_shadows::STATIC_FACES_PER_FRAME, limit);
        let mut seen = 0;
        for _ in 0..10 {
            room.run(1);
            seen = seen.max(room.stats().frame.static_draws);
        }
        assert_eq!(seen, most, "limit {limit}");
        assert!(room.ready(), "limit {limit}: every face is drawn in the end");
    }
}

/// SH-36: a standing lantern in a loaded cell gets its static layer, one confirmed draw per face
/// with a caster, and never draws again.
#[test]
fn a_standing_lantern_draws_each_static_face_once_and_never_again() {
    let mut room = room(true);
    let frames = room.run(30);
    for face in 0..6 {
        let want = usize::from(STATIC_FACES & (1 << face) != 0);
        assert_eq!(static_draws(&frames, face), want, "face {face}: {frames:?}");
        assert_eq!(live_draws(&frames, face), 0, "face {face}: no dynamic layer");
    }
    assert!(frames[5..].iter().all(|(draw, _)| *draw == 0), "still and unchanged: nothing redraws: {frames:?}");
    assert!(room.ready(), "every face with a caster shows a confirmed draw");
    let map = room.map();
    assert!((0..6).all(|f| map.static_rects[f].is_some() == (STATIC_FACES & (1 << f) != 0)), "{map:?}");
    assert_eq!(map.live_rects, [None; 6]);
    assert_eq!(room.list(0), vec![room.statics[0]], "the static draw listed its static");
    assert_eq!(room.stats().frame.lights, 1);
}

/// A carried light redraws all its faces every frame it moves, from clear, with no static
/// layer; put down (the mark removed), it ends with one static draw per face and no live tile.
#[test]
fn a_carried_light_redraws_each_frame_and_settles_on_one_static_draw() {
    let mut room = room(true);
    let lamp = room.lamp;
    room.app.world_mut().entity_mut(lamp).insert(CarriedLight);
    room.run(2);
    for _ in 0..10 {
        room.translate(lamp, Vec3::new(0.01, 0.0, 0.0));
        let frames = room.run(1);
        assert_eq!(frames, vec![(STATIC_FACES, STATIC_FACES)], "every caster face, into the Live Atlas");
        let map = room.map();
        assert_eq!(map.static_rects, [None; 6], "a moving light keeps no static layer");
        assert_eq!(map.blit_from_static, 0, "drawn from clear");
    }
    room.app.world_mut().entity_mut(lamp).remove::<CarriedLight>();
    let frames = room.run(30);
    for face in 0..6 {
        let want = usize::from(STATIC_FACES & (1 << face) != 0);
        assert_eq!(static_draws(&frames, face), want, "face {face}: one static draw once put down: {frames:?}");
        assert_eq!(live_draws(&frames, face), 0, "face {face}: nothing moves");
    }
    assert!(room.ready());
    let map = room.map();
    assert_eq!(map.live_rects, [None; 6], "no live tile left: {map:?}");
    assert!((0..6).all(|f| map.static_rects[f].is_some() == (STATIC_FACES & (1 << f) != 0)), "{map:?}");
}

/// A parked dynamic prop (a crate, a door at rest) is drawn into its face once, then never
/// again: its key does not change. On a face with statics it is drawn over their copy.
#[test]
fn a_parked_prop_draws_its_face_once() {
    let mut room = room(true);
    let alone = caster(&mut room.app, Vec3::new(0.0, 3.0, 0.0)); // face 2, no statics
    let by_wall = caster(&mut room.app, Vec3::new(2.0, 0.0, 0.0)); // face 0, with a static
    let frames = room.run(30);
    assert_eq!(live_draws(&frames, 2), 1, "a face with only the prop: drawn once: {frames:?}");
    assert!(live_draws(&frames, 0) <= 2, "from clear, then over the static layer once it is drawn: {frames:?}");
    assert!(frames[5..].iter().all(|(draw, _)| *draw == 0), "parked: nothing redraws: {frames:?}");
    let map = room.map();
    assert!(map.live_rects[0].is_some() && map.live_rects[2].is_some(), "both prop faces sample their live layer");
    assert_eq!(room.list(2), vec![alone]);
    assert_eq!(room.list(0), vec![by_wall], "the dynamic draw lists the prop only (the static is copied)");
    assert!(room.ready());
}

/// A walking caster (moved every frame) and a skinned one (animated in place) redraw only the
/// faces they are in, every frame; the static faces stay as drawn.
#[test]
fn moving_and_skinned_casters_redraw_only_their_faces() {
    let mut room = room(true);
    let walker = caster(&mut room.app, Vec3::new(0.0, 3.0, 0.0)); // face 2
    let skinned = caster(&mut room.app, Vec3::new(0.0, 0.0, 3.0)); // face 5 (Bevy flips Z)
    room.app.world_mut().entity_mut(skinned).insert(SkinnedMesh::default());
    room.run(10);
    for _ in 0..10 {
        room.translate(walker, Vec3::new(0.01, 0.0, 0.0));
        let frames = room.run(1);
        assert_eq!(frames, vec![(0b10_0100, 0b10_0100)], "faces 2 and 5 only, into the Live Atlas");
    }
    assert!(room.ready());
    assert!(room.map().static_rects[0].is_some(), "the static faces keep their layer");
}

/// FS-L4, `shadow.lamp.mover_redraw.enabled` off: a walking and an animated caster cost no draw, their shadows stay as
/// they were; on again, both are drawn every frame, at once.
#[test]
fn with_the_mover_redraw_off_nothing_is_drawn_for_who_walks() {
    let mut room = room(true);
    let walker = caster(&mut room.app, Vec3::new(0.0, 3.0, 0.0)); // face 2
    let skinned = caster(&mut room.app, Vec3::new(0.0, 0.0, 3.0)); // face 5
    room.app.world_mut().entity_mut(skinned).insert(SkinnedMesh::default());
    room.run(10);
    let walk = |room: &mut Room| -> Vec<(u8, u8)> {
        (0..10)
            .flat_map(|_| {
                room.translate(walker, Vec3::new(0.01, 0.0, 0.0));
                room.run(1)
            })
            .collect()
    };
    set(&mut room.app, &sf_sky::local_shadows::MOVER_REDRAW, false);
    let held = walk(&mut room);
    assert!(held[2..].iter().all(|(draw, _)| *draw == 0), "at most one last draw: {held:?}");
    assert!(room.map().live_rects[2].is_some() && room.map().live_rects[5].is_some(), "their shadows stay");
    set(&mut room.app, &sf_sky::local_shadows::MOVER_REDRAW, true);
    let again = walk(&mut room);
    assert!(again[1..].iter().all(|drawn| *drawn == (0b10_0100, 0b10_0100)), "both, every frame: {again:?}");
    assert!(room.ready());
}

/// BG-235: an animated NPC in front of a wall (face 0 redraws its live layer every frame). The wall's
/// static layer is drawn once when the lamp enters, once more when its tile is resized (fewer
/// texels per pixel), each reported, and never again. Before, the live draw of the same frame replaced
/// the static one in the plan: never drawn, never reported, planned again every 9 frames.
#[test]
fn a_wall_behind_an_animated_npc_is_drawn_once_per_tile() {
    let mut room = room(true);
    let npc = caster(&mut room.app, Vec3::new(2.0, 0.0, 0.0));
    room.app.world_mut().entity_mut(npc).insert(SkinnedMesh::default());
    // 20 m away: outside the lamp's reach, so its size on screen picks the tile.
    let camera = room.app.world_mut().query_filtered::<Entity, With<Camera3d>>().single(room.app.world()).expect("one viewer");
    room.translate(camera, Vec3::new(0.0, 0.0, -15.0));
    let side = |room: &Room, face: usize| room.map().static_rects[face].map(|r| r[2]);
    let entering = room.run(30);
    assert_eq!(static_draws(&entering, 0), 1, "the wall behind the NPC: {entering:?}");
    let near = side(&room, 0).expect("a static tile");

    set(&mut room.app, &sf_sky::shadow_atlas::TEXELS_PER_PIXEL, 0.25);
    let resized = room.run(60);
    assert!(side(&room, 3).is_some_and(|s| s < near), "a smaller tile: {:?}", side(&room, 3));
    assert_eq!(side(&room, 0), side(&room, 3), "the face with the NPC is resized too");
    assert_eq!(static_draws(&resized, 0), 1, "one redraw into the new tile: {resized:?}");
    assert!(live_draws(&resized, 0) >= resized.len() - 1, "the NPC's layer lags one frame at most: {resized:?}");
    let stats = room.stats().frame;
    assert_eq!((stats.unconfirmed, stats.queued, stats.static_draws), (0, 0, 0), "{stats:?}");
}

/// With `shadow.lamp.v2` off nothing of this module runs (the v1 lamp cache has the lamp); on,
/// it takes the lamp; off again, it hands the lamp back.
#[test]
fn with_v2_off_nothing_of_this_module_runs() {
    let mut room = room(false);
    room.run(10);
    assert_eq!(room.stats(), LocalShadowsStats::default(), "v2 off: no frame of it");
    assert!(room.app.world().get::<AtlasPointShadowMap>(room.lamp).is_some(), "the v1 lamp cache has the lamp");

    set(&mut room.app, &sf_sky::local_shadows::V2, true);
    room.run(10);
    assert_eq!(room.stats().frame.lights, 1, "v2 on: it has the lamp");
    assert!(room.ready());

    set(&mut room.app, &sf_sky::local_shadows::V2, false);
    room.run(1);
    assert_eq!(room.stats(), LocalShadowsStats::default(), "off again: stood down");
    room.run(10);
    assert!(room.app.world().get::<AtlasPointShadowMap>(room.lamp).is_some(), "the v1 lamp cache has it back");
}

/// SH-44: lamp faces drawn at load while a caster's mesh is still uploading (the render world
/// reports it pending, so the draw is unconfirmed) are drawn again until a draw comes out
/// complete with that caster listed; the light shows its shadow only then, and nothing redraws
/// after. Before the render fix the pending caster was dropped and the face confirmed without it.
#[test]
fn a_face_drawn_while_a_caster_loads_is_redrawn_until_complete() {
    let mut room = room(true);
    let wall = room.statics[0]; // face 0
    room.app.world_mut().resource_mut::<Unprepared>().0.push(wall);
    let loading = room.run(8);
    assert!(static_draws(&loading, 0) >= 2, "unconfirmed: drawn again: {loading:?}");
    assert_eq!(static_draws(&loading, 3), 1, "the other face came out complete once: {loading:?}");
    assert!(!room.ready(), "no shadow while a face lacks its caster");
    assert_eq!(room.list(0), vec![wall], "every draw lists the loading caster");

    room.app.world_mut().resource_mut::<Unprepared>().0.clear();
    let loaded = room.run(30);
    assert_eq!(static_draws(&loaded, 0), 1, "one complete draw once its mesh is in: {loaded:?}");
    assert_eq!(static_draws(&loaded, 3), 0, "the complete face is kept");
    assert!(loaded[2..].iter().all(|(draw, _)| *draw == 0), "then nothing redraws: {loaded:?}");
    assert!(room.ready());
}

/// The caster grid (`caster_grid.rs`): a moving light rescans only its neighbourhood, so a caster
/// spawned after the grid was built must still reach it (filed from the frame's changes), and one
/// far away must not.
#[test]
fn a_caster_spawned_next_to_a_carried_light_is_listed_and_a_far_one_is_not() {
    let mut room = room(true);
    let lamp = room.lamp;
    room.app.world_mut().entity_mut(lamp).insert(CarriedLight);
    room.run(3);
    let near = caster(&mut room.app, Vec3::new(4.0, 0.0, 0.0));
    let far = caster(&mut room.app, Vec3::new(400.0, 0.0, 0.0));
    room.translate(lamp, Vec3::new(0.01, 0.0, 0.0));
    room.run(2);
    assert!(room.list(0).contains(&near), "+X lists the new caster: {:?}", room.list(0));
    assert!((0..6).all(|f| !room.list(f).contains(&far)), "the far caster is in no list");
    // It walks off: out of every list once the light rescans.
    room.translate(near, Vec3::new(400.0, 0.0, 0.0));
    room.translate(lamp, Vec3::new(0.01, 0.0, 0.0));
    room.run(2);
    assert!((0..6).all(|f| !room.list(f).contains(&near)), "moved away, unlisted");
}

/// BG-79: `shadow.lamp.fixture_out` leaves the lamp's own model out of its shadow and brings the
/// near plane down to `shadow.lamp.near_m`, keeping the light's meter bias. A caster 0.15 m from
/// the lamp is listed either way; the near plane the face is drawn with (the GPU clips nearer
/// depth) decides whether it shows: 0.25 m off, `near_m` on.
#[test]
#[allow(clippy::float_cmp)] // exact: values the code copies, never computes
fn with_the_fixture_out_a_caster_close_to_the_lamp_casts_and_the_cage_does_not() {
    let mut room = room(true);
    let lamp = room.lamp;
    set(&mut room.app, &sf_sky::shadow_atlas::TEXEL_BIAS, false); // the arm without the fixture out
    room.app.world_mut().get_mut::<PointLight>(lamp).expect("a light").shadow_map_near_z = 0.25;
    let fixture = room.app.world_mut().spawn(GlobalTransform::IDENTITY).id();
    let cage = caster(&mut room.app, Vec3::new(1.0, 0.0, 0.0));
    room.app.world_mut().entity_mut(cage).insert((ChildOf(fixture), LampShadowMobility::Static));
    room.app.world_mut().entity_mut(lamp).insert(crate::LampFixture(fixture));
    let candle = caster(&mut room.app, Vec3::new(0.15, 0.0, 0.0));
    room.app.world_mut().entity_mut(candle).insert((Aabb::from_min_max(Vec3::splat(-0.04), Vec3::splat(0.04)), LampShadowMobility::Static));
    room.run(6);
    let spawn_bias = room.app.world().get::<PointLight>(lamp).expect("a light").shadow_depth_bias;
    assert_eq!(room.app.world().get::<PointLight>(lamp).expect("a light").shadow_map_near_z, 0.25, "off: the spawn near plane");
    assert!(room.list(0).contains(&cage) && room.list(0).contains(&candle), "off: the cage casts: {:?}", room.list(0));

    set(&mut room.app, &sf_sky::shadow_atlas::FIXTURE_OUT, true);
    room.run(6);
    let light = *room.app.world().get::<PointLight>(lamp).expect("a light");
    assert_eq!((light.shadow_depth_bias, light.shadow_map_near_z), (spawn_bias, sf_sky::shadow_atlas::NEAR_M.default_value()), "meter bias kept, low near plane");
    assert!(room.list(0).contains(&candle), "on: the close caster is listed: {:?}", room.list(0));
    assert!(!room.list(0).contains(&cage), "on: the lamp's own cage is out");
    assert!(room.ready());
}

/// BG-119: with a [`crate::LampEnclosure`] only the enclosure (the glass) is left out of the lamp's
/// own shadow; the rest of its fixture (the holder) casts. Removing the enclosure leaves the whole
/// fixture out again, live.
#[test]
fn an_enclosure_leaves_only_the_glass_out_and_the_holder_casts() {
    let mut room = room(true);
    let lamp = room.lamp;
    let fixture = room.app.world_mut().spawn(GlobalTransform::IDENTITY).id();
    let glass = caster(&mut room.app, Vec3::new(0.1, 0.0, 0.0));
    let holder = caster(&mut room.app, Vec3::new(1.0, 0.0, 0.0));
    for part in [glass, holder] {
        room.app.world_mut().entity_mut(part).insert((ChildOf(fixture), LampShadowMobility::Static));
    }
    room.app.world_mut().entity_mut(lamp).insert((crate::LampFixture(fixture), crate::LampEnclosure(vec![glass])));
    room.run(6);
    assert!(room.list(0).contains(&holder), "the holder casts: {:?}", room.list(0));
    assert!(!room.list(0).contains(&glass), "the glass is out");
    room.app.world_mut().entity_mut(lamp).remove::<crate::LampEnclosure>();
    room.run(6);
    assert!(!room.list(0).contains(&holder) && !room.list(0).contains(&glass), "no enclosure: the whole fixture is out");
    assert!(room.ready());
}

/// BG-116 (owner 2026-11-30, SH-46): an item resting as world geometry (its pivot marked static),
/// picked up (pivot marked movable) and carried: its face is redrawn every frame it moves.
#[test]
fn a_picked_up_item_redraws_its_face_every_frame_it_moves() {
    let mut room = room(true);
    let pivot = room.app.world_mut().spawn((GlobalTransform::from_xyz(2.0, 0.0, 0.0), LampShadowMobility::Static)).id();
    let item = caster(&mut room.app, Vec3::new(2.0, 0.0, 0.0)); // face 0, by the wall static
    room.app.world_mut().entity_mut(item).insert(ChildOf(pivot));
    room.run(20);
    *room.app.world_mut().get_mut::<LampShadowMobility>(pivot).expect("marked") = LampShadowMobility::Movable;
    let mut frames = Vec::new();
    for _ in 0..20 {
        room.translate(item, Vec3::new(0.0, 0.01, 0.0));
        frames.extend(room.run(1));
    }
    println!("carried: {frames:?}");
    assert_eq!(live_draws(&frames[3..], 0), 17, "face 0 redrawn every frame after the pickup: {frames:?}");
}

/// BG-79 (SH-43, SH-47), the shadow lab's contact corner as placed (`levels/shadow-lab.ron`, light
/// points and model boxes measured on the installed content by the app's
/// `lamp_models_attach_census` / `shadow_lab_lamps_attach_points`): a candle whose light sits at
/// its flame 0.39 m over a table, and a street light whose light sits at its hook with its whole
/// lantern hanging 0-0.70 m below it (a model with no attach node lights from its root). Per arm
/// of `shadow.lamp.bias.texel` (which leaves the fixture out): both lights hold a slot and a ready
/// map, the near plane they are drawn with, and the -Y face lists. Off, the street light's own
/// lantern is in its downward face and reaches past the 0.25 m near plane, so the lantern shadows
/// the ground under it (the extra shadows B showed); on, it is out, and the candle's list never
/// changes: what the owner saw lost in A was the street light no longer blocked by its lantern
/// (the measurement probe: the candle's shadows there went from 0.74 to 0.28 mean depth).
#[test]
#[allow(clippy::float_cmp)] // exact: values the code copies, never computes
fn the_shadow_lab_contact_corner_per_bias_arm() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_plugins(PointShadowPlugin);
    app.finish();
    app.cleanup();
    app.insert_resource(PointShadowBudget { max: 4, fade_time: 0.0, ..PointShadowBudget::default() });
    app.init_resource::<Drawn>().init_resource::<Unprepared>().add_systems(Last, render_stand_in);
    app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(1.3, 1.7, 61.6)));
    let boxed = |app: &mut App, lo: Vec3, hi: Vec3| {
        let e = caster(app, 0.5 * (lo + hi));
        app.world_mut().entity_mut(e).insert((Aabb::from_min_max(0.5 * (lo - hi), 0.5 * (hi - lo)), LampShadowMobility::Static));
        e
    };
    let lamp = |app: &mut App, at: Vec3, range: f32, lo: Vec3, hi: Vec3| {
        let model = app.world_mut().spawn(GlobalTransform::IDENTITY).id();
        let mesh = boxed(app, lo, hi);
        app.world_mut().entity_mut(mesh).insert(ChildOf(model));
        let near = PointLight { range, shadow_map_near_z: 0.25, ..Default::default() };
        let light = (near, BudgetedShadow::default(), GlobalTransform::from_translation(at), InheritedVisibility::VISIBLE, ViewVisibility::VISIBLE);
        (app.world_mut().spawn((light, crate::LampFixture(model))).id(), mesh)
    };
    let (candle, candle_model) =
        lamp(&mut app, Vec3::new(-0.12, 1.14, 57.95), 7.32, Vec3::new(-0.24, 0.64, 57.83), Vec3::new(0.0, 1.04, 58.07));
    let (street, lantern) = lamp(&mut app, Vec3::new(3.0, 2.7, 58.3), 29.26, Vec3::new(2.85, 2.0, 58.15), Vec3::new(3.15, 2.71, 58.45));
    let table = boxed(&mut app, Vec3::new(-0.6, 0.0, 57.65), Vec3::new(0.6, 0.75, 58.35));
    let cup = boxed(&mut app, Vec3::new(-0.37, 0.75, 57.88), Vec3::new(-0.29, 0.85, 57.96));
    let book = boxed(&mut app, Vec3::new(-0.2, 0.75, 58.125), Vec3::new(0.0, 0.79, 58.275));
    let bottle = boxed(&mut app, Vec3::new(0.025, 0.75, 58.015), Vec3::new(0.095, 1.0, 58.085));
    let torso = boxed(&mut app, Vec3::new(1.05, 0.85, 58.175), Vec3::new(1.5, 1.55, 58.425));
    set(&mut app, &sf_sky::shadow_atlas::ENABLED, true);
    set(&mut app, &sf_sky::local_shadows::V2, true);

    let down = |app: &App, light: Entity| app.world().get::<CubemapVisibleEntities>(light).expect("a point light").get(3).entities.clone();
    let ready = |app: &App, light: Entity| app.world().get::<ShadowMapCached>(light).is_some_and(|c| c.ready);
    let near = |app: &App, light: Entity| app.world().get::<PointLight>(light).expect("a light").shadow_map_near_z;
    for (texel, want_near) in [(false, 0.25), (true, sf_sky::shadow_atlas::NEAR_M.default_value())] {
        set(&mut app, &sf_sky::shadow_atlas::TEXEL_BIAS, texel);
        for _ in 0..8 {
            app.update();
        }
        let arm = if texel { "A (texel bias)" } else { "B (old)" };
        for light in [candle, street] {
            assert!(ready(&app, light), "{arm}: both lamps hold a ready map");
            assert_eq!(near(&app, light), want_near, "{arm}: the near plane");
        }
        let (c, s) = (down(&app, candle), down(&app, street));
        assert!([table, cup, book, bottle].iter().all(|e| c.contains(e)), "{arm}: the candle's -Y face lists the table and its things: {c:?}");
        assert_eq!(c.contains(&candle_model), !texel, "{arm}: the candle's own model");
        assert!(s.contains(&table) && s.contains(&torso), "{arm}: the street light's -Y face: {s:?}");
        assert_eq!(s.contains(&lantern), !texel, "{arm}: the street light's own lantern");
    }
    // The bottle's top is inside the old near plane from the candle's flame (B clips it, A draws
    // it); the lantern's bottom, 0.70 m under its light, is past it (B draws it): face depths.
    let bottle_top = (Vec3::new(0.025, 1.0, 58.015) - Vec3::new(-0.12, 1.14, 57.95)).abs().max_element();
    assert!(bottle_top < 0.25, "the bottle's top {bottle_top} m from the flame");
}

/// BG-228: a lamp that is lit (shown again, or spawned) comes on with its shadow as soon as its
/// faces are drawn; the timed fade is for a lamp already shining when it gains its slot.
#[test]
fn a_relit_lamp_has_its_shadow_at_once_and_a_shining_one_fades_in() {
    const FRAME_MS: u64 = 10;
    let mut r = room(true);
    r.app.insert_resource(bevy_time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(FRAME_MS)));
    r.app.world_mut().resource_mut::<PointShadowBudget>().fade_time = 0.3;
    let frames_to_full = |r: &mut Room| {
        (1..200).find(|_| {
            r.run(1);
            r.app.world().get::<crate::ShadowSlot>(r.lamp).is_some_and(|s| s.held && s.fade >= 1.0)
        })
    };
    let show = |r: &mut Room, on: bool| {
        let v = if on { InheritedVisibility::VISIBLE } else { InheritedVisibility::HIDDEN };
        *r.app.world_mut().get_mut::<InheritedVisibility>(r.lamp).expect("a lamp") = v;
    };
    r.run(60);

    show(&mut r, false);
    r.run(60);
    assert!(!r.app.world().get::<crate::ShadowSlot>(r.lamp).expect("kept").held, "snuffed: its slot is free");
    show(&mut r, true);
    let relit = frames_to_full(&mut r).expect("the shadow comes back");
    assert!(relit <= 6, "relit: {relit} frames of {FRAME_MS} ms");

    // Relit before its slot was released.
    show(&mut r, false);
    r.run(10);
    show(&mut r, true);
    let again = frames_to_full(&mut r).expect("the shadow comes back");
    assert!(again <= 6, "relit at once: {again} frames");

    // Shining all along: no slot, then one.
    r.app.world_mut().resource_mut::<PointShadowBudget>().max = 0;
    r.run(60);
    r.app.world_mut().resource_mut::<PointShadowBudget>().max = 1;
    let gained = frames_to_full(&mut r).expect("the shadow fades in");
    assert!(gained >= 25, "a shining lamp fades in over 0.3 s: {gained} frames");
}
