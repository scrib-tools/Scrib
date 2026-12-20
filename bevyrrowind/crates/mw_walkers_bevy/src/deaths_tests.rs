//! Deaths that last ([`super`]): a death is recorded once, where the body fell; a body spawned from a dead placement
//! dies again, a living one beside it does not.

use std::sync::{Arc, PoisonError};

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{DVec3, IVec3, Quat, Vec3};
use bevy_transform::components::Transform;
use sf_character::{CharacterState, OutfitKey};
use sf_character_bevy::death::{DEATH_STATE_OWNER, DeathFact, DiedBefore, death_of, mark_died_before, record_death};
use sf_character_bevy::{Character, CharacterBody, CharacterPlacement, OutfitCacheKey, SmoothBodies};
use sf_controller_bevy::{Mover, MoverParams};
use sf_coords::{WorldPos, WorldTransform};
use sf_records::RecordId;
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::{ActivateCx, OverlayReset, PlacementSpawner, SpawnCx, WorldOverlay, WorldspaceRoot};

use super::{lay_out_dead, remember_deaths};
use crate::physics::{Dead, Kill, kills};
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
        .add_systems(Update, ((mark_died_before, lay_out_dead, kills).chain(), remember_deaths));
    now(&mut app, 7_000);
    app
}

#[test]
fn a_death_is_recorded_once_where_the_body_fell() {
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
    let body = app.world_mut().spawn((CharacterPlacement(PlacementId(ID)), mover, ActorSpace(ws()), Transform::IDENTITY)).id();
    app.update();
    assert_eq!(fact(&app, ID), None, "alive: nothing recorded");

    app.world_mut().entity_mut(body).insert(Dead);
    app.update();
    assert_eq!(fact(&app, ID), Some(DeathFact { died_ms: 7_000 }));
    let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap_or_else(PoisonError::into_inner).clone();
    let (space, p) = overlay.placed(PlacementId(ID)).expect("the placement moved to the body");
    assert_eq!(space, &ws());
    assert!(p.transform.pos.delta_f32(at(131.0, 13.0)).length() < 1e-4, "{:?}", p.transform.pos);
    assert!((placement_yaw(p.transform.rotation, Quat::IDENTITY) - 1.0).abs() < 1e-4);
    assert_eq!(p.transform.scale, Vec3::splat(1.1), "its scale kept");
    assert!(overlay.delta(PlacementId(ID)).is_none(), "pinned: no reset brings it back");

    // Dying again later (a body laid out again, a script) keeps the first death.
    app.world_mut().entity_mut(body).remove::<Dead>();
    now(&mut app, 9_000);
    app.update();
    app.world_mut().entity_mut(body).insert(Dead);
    app.update();
    assert_eq!(fact(&app, ID), Some(DeathFact { died_ms: 7_000 }));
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
