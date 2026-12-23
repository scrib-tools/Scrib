//! Deaths that last ([`super`]): a death is recorded once, pinned; a dead body is kept where its rig came to rest; a
//! body spawned from a dead placement dies again once its ground is in, a living one beside it does not.

use std::sync::{Arc, PoisonError};

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, IVec3, Quat, Vec3};
use bevy_transform::components::Transform;
use sf_character::{CharacterState, OutfitKey, Readiness};
use sf_anim::Trs;
use sf_anim_bevy::{PhysicsPose, PoseAtRest};
use sf_character_bevy::death::{CharacterDied, DEATH_STATE_OWNER, DeathFact, DeathPose, DiedBefore, death_of, death_pose_of, mark_died_before, record_death, record_death_pose};
use sf_physics_bevy::{Ragdoll, RagdollAtRest, RagdollMode};
use sf_character_bevy::{Character, CharacterBody, CharacterPlacement, CharacterReadiness, OutfitCacheKey, SmoothBodies};
use sf_controller_bevy::{Mover, MoverParams};
use sf_coords::{WorldPos, WorldTransform};
use sf_records::RecordId;
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::{ActivateCx, OverlayReset, PlacementSpawner, SpawnCx, WorldOverlay, WorldspaceRoot};

use super::{lay_out_dead, remember_death_poses, remember_deaths};
use crate::physics::{DEATH_HANDOFF, Dead, Kill, PhysicsTakeover, RagdollTakeover, TakeoverKind, kills};
use crate::poses::{ActorPoseHook, ResidentActors, placement_yaw};
use crate::walkers::ActorSpace;

const ID: u128 = 42;

/// Placement spawner that spawns nothing (the pose hook's inner one).
struct Nothing;

impl PlacementSpawner for Nothing {
    fn spawn(&self, _world: &mut World, _cx: &SpawnCx<'_>, _placement: &IndexedPlacement) -> u32 {
        0
    }
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("test_exterior")
}

fn at(x: f64, z: f64) -> WorldPos {
    WorldPos::from_f64(DVec3::new(x, 0.0, z))
}

fn now(app: &mut App, ms: u64) {
    app.insert_resource(OverlayReset { now_ms: ms, ..OverlayReset::default() });
}

fn fact(app: &App, id: u128) -> Option<DeathFact> {
    death_of(&app.world().resource::<WorldOverlay>().0.read().unwrap_or_else(PoisonError::into_inner), PlacementId(id))
}

/// The death systems as the physics plugin runs them.
fn app() -> App {
    let mut app = App::new();
    app.init_resource::<WorldOverlay>()
        .init_resource::<ResidentActors>()
        .add_message::<Kill>()
        .add_message::<CharacterDied>()
        .add_systems(Update, ((mark_died_before, lay_out_dead, kills).chain(), remember_deaths, remember_death_poses));
    now(&mut app, 7_000);
    app
}

#[test]
fn a_death_is_recorded_once_and_pinned_with_no_pose_write() {
    let mut app = app();
    let home = Placement {
        id: PlacementId(ID),
        base: RecordRef::new("NPC_", "test_npc"),
        model: None,
        transform: WorldTransform { pos: at(126.0, 10.0), rotation: Quat::IDENTITY, scale: Vec3::splat(1.1) },
        class: PlacementClass::Actor,
        flags: PlacementFlags::empty(),
    };
    let cell_entity = app.world_mut().spawn_empty().id();
    let w = ws();
    let cx = ActivateCx { worldspace: &w, cell: IVec3::ZERO, cell_entity, discard: false };
    ActorPoseHook(Arc::new(Nothing)).activate(app.world_mut(), &cx, &IndexedPlacement { placement: home, radius: 0.5 });
    let mover = Mover::new(at(131.0, 13.0), 1.0, MoverParams::default(), WorldPos::ORIGIN);
    let who = Character::record("NPC_", RecordId::new("test_npc"));
    let body = app.world_mut().spawn((CharacterPlacement(PlacementId(ID)), who, mover, ActorSpace(ws()), Transform::IDENTITY)).id();
    app.update();
    assert_eq!(fact(&app, ID), None, "alive: nothing recorded");
    let sent = |app: &mut App| app.world_mut().resource_mut::<Messages<CharacterDied>>().drain().collect::<Vec<_>>();
    assert!(sent(&mut app).is_empty(), "alive: nobody told");

    app.world_mut().entity_mut(body).insert(Dead);
    app.update();
    assert_eq!(fact(&app, ID), Some(DeathFact { died_ms: 7_000 }));
    assert_eq!(sent(&mut app), [CharacterDied { placement: PlacementId(ID), record: Some(RecordId::new("test_npc")) }]);
    let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap_or_else(PoisonError::into_inner).clone();
    assert!(overlay.placed(PlacementId(ID)).is_none(), "no pose written past the streaming bookkeeping");
    assert!(overlay.delta(PlacementId(ID)).is_none(), "pinned: no reset brings it back");

    // Dying again later (a body laid out again, a script) keeps the first death.
    app.world_mut().entity_mut(body).remove::<Dead>();
    now(&mut app, 9_000);
    app.update();
    app.world_mut().entity_mut(body).insert(Dead);
    app.update();
    assert_eq!(fact(&app, ID), Some(DeathFact { died_ms: 7_000 }));
    assert!(sent(&mut app).is_empty(), "counted once");
}

#[test]
fn a_body_that_died_before_spawns_dead_and_a_living_one_does_not() {
    const LIVING: u128 = 43;
    const NEWER: u128 = 44;
    let mut app = app();
    {
        let overlay = app.world().resource::<WorldOverlay>();
        let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        assert!(record_death(&mut overlay, PlacementId(ID), DeathFact { died_ms: 3_000 }));
        assert!(!record_death(&mut overlay, PlacementId(ID), DeathFact { died_ms: 5_000 }), "the first death stays");
        // A layout this build does not know (a newer save) still reads as dead.
        overlay.set_state(PlacementId(NEWER), DEATH_STATE_OWNER, vec![9, 1, 2]);
    }
    assert_eq!(fact(&app, NEWER), Some(DeathFact::default()));
    let world = app.world_mut();
    let root = world.spawn((WorldspaceRoot { id: ws(), layer: 0 }, Transform::IDENTITY)).id();
    let (cell, local) = sf_world_bevy::to_grid(at(10.0, 10.0));
    let cell = world.spawn((cell, Transform::IDENTITY, ChildOf(root))).id();
    let spawn = |world: &mut World, id: u128| {
        let body = world.spawn(Transform::IDENTITY).id();
        let key = OutfitCacheKey { skeleton: "meshes/base_anim.nif".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
        let dressed = CharacterBody { body, skeleton: key.skeleton.clone(), key, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
        let character = Character::Record { kind: mw_actors::NPC_KIND.into(), id: RecordId::new("test_npc"), state: CharacterState::default() };
        world.spawn((character, dressed, CharacterPlacement(PlacementId(id)), local, ChildOf(cell))).id()
    };
    let dead = spawn(world, ID);
    let living = spawn(world, LIVING);
    for _ in 0..3 {
        app.update();
    }
    let world = app.world();
    assert_eq!(world.get::<DiedBefore>(dead), Some(&DiedBefore(DeathFact { died_ms: 3_000 })));
    assert!(world.get::<Dead>(dead).is_some(), "laid out dead");
    assert!(world.get::<DiedBefore>(living).is_none() && world.get::<Dead>(living).is_none(), "the living one lives");
    assert_eq!(fact(&app, ID), Some(DeathFact { died_ms: 3_000 }), "the old death's time kept");
    assert_eq!(fact(&app, LIVING), None);
}

#[test]
fn one_who_died_with_a_weapon_out_has_it_out_when_spawned_again() {
    const PUT_AWAY: u128 = 43;
    const WALKER: u128 = 44;
    let mut app = app();
    let who = |app: &mut App, id: u128| app.world_mut().spawn((Character::record("NPC_", RecordId::new("test_npc")), CharacterPlacement(PlacementId(id)))).id();
    for (id, had) in [(ID, Some(Readiness::Drawn)), (PUT_AWAY, Some(Readiness::Sheathed)), (WALKER, None)] {
        let body = who(&mut app, id);
        app.world_mut().entity_mut(body).insert(Dead);
        if let Some(had) = had {
            app.world_mut().entity_mut(body).insert(CharacterReadiness(had));
        }
        app.update();
        app.world_mut().despawn(body);
    }
    // Spawned again it dies again, with its weapon put away by then: the first death is what counts, however often it comes back.
    for time in 1..=2 {
        for (id, out) in [(ID, true), (PUT_AWAY, false), (WALKER, false)] {
            let body = who(&mut app, id);
            app.update();
            let shown = app.world().get::<CharacterReadiness>(body).is_some_and(|r| r.0 == Readiness::Drawn);
            assert_eq!(shown, out, "{id}, time {time}");
            app.world_mut().entity_mut(body).insert((Dead, CharacterReadiness(Readiness::Sheathed)));
            app.update();
            app.world_mut().despawn(body);
        }
    }
}

/// A dressed body of placement `id` under a cell entity at `cell_pos` (root -> cell -> body -> rig); the rig at `rig`
/// (relative to the body). Returns (body, rig).
fn dressed_body(world: &mut World, id: u128, cell_pos: WorldPos, body_at: Vec3, rig: Vec3) -> (Entity, Entity) {
    let root = world.spawn((WorldspaceRoot { id: ws(), layer: 0 }, Transform::IDENTITY)).id();
    let (coord, local) = sf_world_bevy::to_grid(cell_pos);
    let cell = world.spawn((coord, local, ChildOf(root))).id();
    let body = world.spawn(Transform::IDENTITY).id();
    let key = OutfitCacheKey { skeleton: "meshes/base_anim.nif".into(), outfit: OutfitKey(0), lod: 0, shape: 0, bodies: SmoothBodies::default(), roles: false };
    let dressed = CharacterBody { body, skeleton: key.skeleton.clone(), key, outfit: Arc::default(), meshes: Vec::new(), cloth_joints: Vec::new() };
    let character = Character::Record { kind: mw_actors::NPC_KIND.into(), id: RecordId::new("test_npc"), state: CharacterState::default() };
    let root_e = world.spawn((character, dressed, CharacterPlacement(PlacementId(id)), Transform::from_translation(body_at), ChildOf(cell))).id();
    world.entity_mut(body).insert((Transform::from_translation(rig).with_rotation(Quat::from_rotation_y(0.5)), ChildOf(root_e)));
    (root_e, body)
}

#[test]
fn a_corpse_is_kept_where_its_rig_came_to_rest_at_its_cells_unload() {
    let mut app = app();
    let home = Placement {
        id: PlacementId(ID),
        base: RecordRef::new("NPC_", "test_npc"),
        model: None,
        transform: WorldTransform { pos: at(10.0, 10.0), rotation: Quat::IDENTITY, scale: Vec3::ONE },
        class: PlacementClass::Actor,
        flags: PlacementFlags::empty(),
    };
    let cell_entity = app.world_mut().spawn_empty().id();
    let w = ws();
    let cx = ActivateCx { worldspace: &w, cell: IVec3::ZERO, cell_entity, discard: false };
    let indexed = IndexedPlacement { placement: home, radius: 0.5 };
    ActorPoseHook(Arc::new(Nothing)).activate(app.world_mut(), &cx, &indexed);
    // A fighter's corpse (no mover): it fell where it stood (10, 10), the ragdoll slid it 4 m down a slope.
    let (body, _) = dressed_body(app.world_mut(), ID, at(10.0, 10.0), Vec3::ZERO, Vec3::new(4.0, -2.0, 0.0));
    app.world_mut().entity_mut(body).insert((Dead, ActorSpace(ws())));
    app.update();
    ActorPoseHook(Arc::new(Nothing)).deactivate(app.world_mut(), &cx, &indexed);
    let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap_or_else(PoisonError::into_inner).clone();
    let (_, p) = overlay.placed(PlacementId(ID)).expect("kept at the unload");
    let rest = WorldPos::from_f64(DVec3::new(14.0, -2.0, 10.0));
    assert!(p.transform.pos.delta_f32(rest).length() < 1e-4, "where it came to rest: {:?}", p.transform.pos);
    assert!((placement_yaw(p.transform.rotation, Quat::IDENTITY) - 0.5).abs() < 1e-4, "facing as the rig lies");
    assert_eq!(fact(&app, ID), Some(DeathFact { died_ms: 7_000 }));
}

#[test]
fn a_body_spawned_dead_waits_for_its_ground() {
    use sf_terrain_bevy::TerrainHeightsMap;

    let mut app = app();
    // The walkers' ground with terrain heights known for the worldspace but none resident yet.
    app.init_resource::<crate::walkers::MwGround>().insert_resource(crate::walkers::GroundOnPhysics(false));
    let mut heights = TerrainHeightsMap::default();
    heights.0.entry(ws()).or_default();
    app.insert_resource(heights);
    record_death(&mut app.world().resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner), PlacementId(ID), DeathFact { died_ms: 3_000 });
    let (body, _) = dressed_body(app.world_mut(), ID, at(10.0, 10.0), Vec3::ZERO, Vec3::ZERO);
    for _ in 0..3 {
        app.update();
    }
    assert!(app.world().get::<DiedBefore>(body).is_some());
    assert!(app.world().get::<Dead>(body).is_none(), "not laid out over ground still streaming in");
    app.world_mut().resource_mut::<TerrainHeightsMap>().0.clear();
    app.update();
    assert!(app.world().get::<Dead>(body).is_some(), "laid out once its ground is in");
}

// --- Rest pose (BG-343) ----------------------------------------------------------------------------------------------

struct Walk(sf_anim::Clip);

impl sf_anim_graph::CompileSource for Walk {
    fn clip(&mut self, reference: &str) -> Result<(sf_bake::ProductKey, sf_anim::Clip), String> {
        Ok((sf_bake::ProductKey::new("anim.cook", reference), self.0.clone()))
    }
    fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
        Err("none".into())
    }
}

/// The fixture biped walking: an animator to lay out.
fn asset() -> Arc<sf_anim_bevy::AnimAsset> {
    use sf_anim::fixtures::{biped, gait};
    let skeleton = biped();
    let src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let clip = sf_anim::cook_clip(&skeleton, &src, &sf_anim::ClipRules::default(), &sf_anim::CookSettings::default()).unwrap();
    let ron = r#"(nodes: {"walk": Clip(clip: "walk")}, layers: [(node: "walk")])"#;
    let graph = sf_anim_graph::compile_str("walk", ron, &skeleton, &mut Walk(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(sf_anim_bevy::AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// A lying pose for `joints` joints (made up: each joint turned and moved its own way), taken on the fixture biped.
fn lying(joints: usize) -> DeathPose {
    let joints = (0..joints)
        .map(|j| {
            let f = f32::from(u16::try_from(j).unwrap_or(u16::MAX));
            Trs { translation: Vec3::new(0.01 * f, 0.1, -0.02 * f), rotation: Quat::from_rotation_x(0.1 * f).mul_quat(Quat::from_rotation_z(-0.05 * f)), scale: Vec3::ONE }
        })
        .collect();
    DeathPose { skeleton: asset().skeleton.id().0, rig_scale: Vec3::splat(0.97), joints }
}

/// A dressed body of placement [`ID`] with an animator on its rig (returns root, rig).
fn animated_body(app: &mut App) -> (Entity, Entity) {
    let (root, rig) = dressed_body(app.world_mut(), ID, at(10.0, 10.0), Vec3::ZERO, Vec3::ZERO);
    app.world_mut().entity_mut(rig).insert(sf_anim_bevy::Animator::new(asset()));
    (root, rig)
}

fn joints() -> usize {
    asset().skeleton.len()
}

fn keep(app: &App, pose: &DeathPose) {
    let mut overlay = app.world().resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner);
    record_death(&mut overlay, PlacementId(ID), DeathFact { died_ms: 3_000 });
    record_death_pose(&mut overlay, PlacementId(ID), pose);
}

/// The kept pose as the save brings it back (encoded and decoded: rotations within the quantisation).
fn as_loaded(pose: &DeathPose) -> DeathPose {
    DeathPose::decode(&pose.encode()).expect("own layout")
}

#[test]
fn a_corpse_that_kept_its_rest_pose_shows_it_at_once_and_lies_down_still_once_its_ground_is_in() {
    use sf_terrain_bevy::TerrainHeightsMap;

    let mut app = app();
    app.init_resource::<crate::walkers::MwGround>().insert_resource(crate::walkers::GroundOnPhysics(false));
    let mut heights = TerrainHeightsMap::default();
    heights.0.entry(ws()).or_default();
    app.insert_resource(heights);
    let pose = lying(joints());
    keep(&app, &pose);
    let (root, rig) = animated_body(&mut app);
    app.update();
    let loaded = as_loaded(&pose);
    let world = app.world();
    let shown = world.get::<PhysicsPose>(rig).expect("the kept pose shows before the ground is in");
    assert_eq!((shown.pose.as_slice(), shown.weight), (loaded.joints.as_slice(), 1.0));
    assert!(world.get::<PoseAtRest>(rig).is_some());
    assert_eq!(world.get::<Transform>(rig).map(|t| t.scale), Some(Vec3::splat(0.97)), "the rig's scale as it lay");
    assert!(world.get::<Dead>(root).is_none() && world.get::<Ragdoll>(rig).is_none(), "no physics over ground still streaming in");

    app.world_mut().resource_mut::<TerrainHeightsMap>().0.clear();
    app.update();
    let world = app.world();
    assert!(world.get::<Dead>(root).is_some(), "laid out dead");
    let ragdoll = world.get::<Ragdoll>(rig).expect("no takeover layer: the limp ragdoll");
    assert!(ragdoll.delay == 0.0 && ragdoll.mode == RagdollMode::Death { crumple: false }, "no death clip, no crumple: {ragdoll:?}");
    assert!(world.get::<RagdollAtRest>(rig).is_some(), "spawned asleep in the kept pose");
    assert_eq!(world.get::<PhysicsPose>(rig).map(|p| p.pose.clone()), Some(loaded.joints), "the pose untouched");
}

#[test]
fn a_takeover_layer_takes_a_kept_pose_corpse_lying_still_and_an_old_save_still_crumples() {
    let mut app = app();
    let asked: Arc<std::sync::Mutex<Vec<TakeoverKind>>> = Arc::default();
    let log = asked.clone();
    app.insert_resource(RagdollTakeover(Arc::new(move |t: &PhysicsTakeover, _: &mut Commands| {
        log.lock().unwrap_or_else(PoisonError::into_inner).push(t.kind);
        t.kind == TakeoverKind::Rest
    })));
    keep(&app, &lying(joints()));
    let (root, rig) = animated_body(&mut app);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(*asked.lock().unwrap_or_else(PoisonError::into_inner), [TakeoverKind::Rest], "asked once, lying still");
    assert!(app.world().get::<Dead>(root).is_some());
    assert!(app.world().get::<Ragdoll>(rig).is_none(), "the layer holds it: no ragdoll");

    // An older save (the fact, no pose), a pose for another joint count, or for another skeleton of the same count
    // (a mod that reordered or renamed joints): the death as before, no kept pose shown.
    let other = DeathPose { skeleton: !asset().skeleton.id().0, ..lying(joints()) };
    for kept in [None, Some(lying(joints() + 1)), Some(other)] {
        let mut app = super::tests::app();
        {
            let mut overlay = app.world().resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner);
            record_death(&mut overlay, PlacementId(ID), DeathFact { died_ms: 3_000 });
            if let Some(pose) = &kept {
                record_death_pose(&mut overlay, PlacementId(ID), pose);
            }
        }
        let (root, rig) = animated_body(&mut app);
        for _ in 0..3 {
            app.update();
        }
        assert!(app.world().get::<Dead>(root).is_some());
        assert!(app.world().get::<PhysicsPose>(rig).is_none(), "nothing kept shown");
        let ragdoll = app.world().get::<Ragdoll>(rig).expect("the death clip, then the limp ragdoll");
        assert!(ragdoll.delay == DEATH_HANDOFF && ragdoll.mode == RagdollMode::Death { crumple: true }, "{ragdoll:?}");
    }
}

#[test]
fn a_corpse_keeps_its_pose_while_it_lies_still_and_forgets_it_when_it_moves() {
    let mut app = app();
    record_death(&mut app.world().resource::<WorldOverlay>().0.write().unwrap_or_else(PoisonError::into_inner), PlacementId(ID), DeathFact { died_ms: 3_000 });
    let (root, rig) = animated_body(&mut app);
    let pose = lying(joints());
    app.world_mut().entity_mut(root).insert(Dead);
    app.world_mut().entity_mut(rig).insert((PhysicsPose { pose: pose.joints.clone(), weight: 1.0, weights: Vec::new() }, Transform::from_scale(Vec3::splat(0.97))));
    app.update();
    let kept = |app: &App| death_pose_of(&app.world().resource::<WorldOverlay>().0.read().unwrap_or_else(PoisonError::into_inner), PlacementId(ID));
    assert_eq!(kept(&app), None, "still falling: nothing kept");
    app.world_mut().entity_mut(rig).insert(PoseAtRest);
    app.update();
    assert_eq!(kept(&app), Some(as_loaded(&pose)), "at rest: kept");
    app.world_mut().entity_mut(rig).remove::<PoseAtRest>();
    app.update();
    assert_eq!(kept(&app), None, "moved again (a drag): forgotten");
    assert!(death_of(&app.world().resource::<WorldOverlay>().0.read().unwrap_or_else(PoisonError::into_inner), PlacementId(ID)).is_some(), "still dead");
}
