//! What does not run while nothing changes: systems for the arms, the stage, held things and cloth wait for their cause.

use std::any::TypeId;

use bevy::ecs::change_detection::Tick;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::ecs::system::System;
use bevy::prelude::*;

use super::*;
use crate::cloth::{self, ClothJoint, ClothSettings, ClothStats};
use crate::stage::{StageCopy, sync_stage_copies};
use crate::{OnStage, held, pick, roles, stage_double, view_arms};

fn kind<M>(system: impl IntoSystem<(), (), M>) -> TypeId {
    IntoSystem::into_system(system).system_type()
}

fn last_runs(app: &App, label: impl ScheduleLabel, of: &[TypeId]) -> Vec<Tick> {
    let systems = app.get_schedule(label).unwrap().systems().unwrap();
    let runs: Vec<Tick> = systems.filter(|(_, s)| of.contains(&(***s).system_type())).map(|(_, s)| s.get_last_run()).collect();
    assert_eq!(runs.len(), of.len(), "every system asked for is found");
    runs
}

/// How often systems of `of` started in `frames` frames.
fn starts(app: &mut App, label: impl ScheduleLabel + Clone, of: &[TypeId], frames: usize) -> usize {
    let mut count = 0;
    for _ in 0..frames {
        let before = last_runs(app, label.clone(), of);
        app.update();
        count += last_runs(app, label.clone(), of).iter().zip(&before).filter(|(now, was)| now != was).count();
    }
    count
}

fn stage_systems() -> [TypeId; 4] {
    [kind(stage_double::build_doubles), kind(sync_stage_copies), kind(stage_double::follow_sources), kind(pick::prepare_picks)]
}

/// A dressed character, its build long through.
fn dressed() -> (App, Entity) {
    let mut app = app();
    let root = app.world_mut().spawn((npc(CharacterState::default()), Transform::default(), Visibility::default())).id();
    run_until(&mut app, |w| w.get::<CharacterBody>(root).is_some());
    for _ in 0..5 {
        app.update();
    }
    (app, root)
}

#[test]
fn a_dressed_character_at_rest_starts_only_what_looks_for_changes() {
    let (mut app, _) = dressed();
    let update = [
        kind(crate::apply_settings),
        kind(held::sync_held),
        kind(view_arms::request_arms),
        kind(view_arms::finish_arms),
        kind(view_arms::sync_arms_props),
    ];
    assert_eq!(starts(&mut app, Update, &update, 100), 0);
    let post = [
        kind(cloth::apply_cloth_settings),
        kind(cloth::attach_cloth),
        kind(cloth::write_cloth_joints),
        kind(view_arms::pose_arms),
        kind(roles::follow_view_copies),
    ];
    assert_eq!(starts(&mut app, PostUpdate, &post, 100), 0);
    assert_eq!(starts(&mut app, PostUpdate, &stage_systems(), 100), 0);

    app.world_mut().resource_mut::<ClothSettings>().simulate = false;
    assert_eq!(starts(&mut app, PostUpdate, &post, 10), 1, "a switch is applied once");
}

#[test]
fn the_stages_systems_run_while_somebody_is_on_it_and_once_more_to_clear_it() {
    let (mut app, root) = dressed();
    let copies = |app: &mut App| app.world_mut().query_filtered::<(), With<StageCopy>>().iter(app.world()).count();
    app.world_mut().entity_mut(root).insert(OnStage(sf_view_bevy::stage_layers()));
    assert_eq!(starts(&mut app, PostUpdate, &stage_systems(), 10), 4 * 10);
    assert!(copies(&mut app) > 0);
    app.world_mut().entity_mut(root).remove::<OnStage>();
    assert_eq!(starts(&mut app, PostUpdate, &stage_systems(), 100), 4, "one frame clears the stage, then nothing");
    assert_eq!(copies(&mut app), 0);
}

#[test]
fn the_cloth_counters_return_to_zero_when_the_last_cloth_goes() {
    let (mut app, root) = dressed();
    let write = [kind(cloth::write_cloth_joints)];
    let joint = app.world_mut().spawn((ClothJoint { body: root, cloth: 0, particle: 0 }, Transform::default())).id();
    assert_eq!(starts(&mut app, PostUpdate, &write, 10), 10);
    app.world_mut().despawn(joint);
    // As the last frame with cloth left them.
    *app.world_mut().resource_mut::<ClothStats>() = ClothStats { parts: 1, simulated: 1, op_us: 5.0 };
    assert_eq!(starts(&mut app, PostUpdate, &write, 100), 1);
    let stats = app.world().resource::<ClothStats>();
    assert_eq!((stats.parts, stats.simulated), (0, 0));
}

/// The host keeps the arms dressed in third person too: only following the character goes on then, no building.
#[test]
fn dressed_arms_start_nothing_that_builds() {
    let mut app = app();
    let root = app.world_mut().spawn((Transform::default(), Visibility::default())).id();
    let spec = Character::Record { kind: "player".into(), id: RecordId::new("me"), state: CharacterState::default() };
    let of = app.world_mut().spawn((spec, Transform::default(), Visibility::default(), ChildOf(root))).id();
    let arms = app.world_mut().spawn((crate::ViewArms { of, layers: bevy::camera::visibility::RenderLayers::layer(62) }, ChildOf(root))).id();
    run_until(&mut app, |w| w.get::<crate::ArmsBody>(arms).is_some());
    for _ in 0..5 {
        app.update();
    }
    let finish = [kind(view_arms::finish_arms)];
    assert_eq!(starts(&mut app, Update, &finish, 100), 0);
    assert_eq!(starts(&mut app, Update, &[kind(view_arms::request_arms), kind(view_arms::sync_arms_props)], 10), 20);
    let worn = CharacterState { worn: Some(vec![]), ..CharacterState::default() };
    *app.world_mut().get_mut::<Character>(of).unwrap() = Character::Record { kind: "player".into(), id: RecordId::new("me"), state: worn };
    assert!(starts(&mut app, Update, &finish, 5) > 0, "a change of clothes builds again");
}
