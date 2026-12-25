//! `shadow.lamp.enabled`: every lamp's shadow goes, then nothing of the chain runs; back on, they are drawn anew.
//! `Last` stands in for the render world, as in `local_shadows_tests.rs`.

use bevy::MinimalPlugins;
use bevy_app::Last;
use bevy_camera::Camera3d;
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::{CubemapVisibleEntities, InheritedVisibility, ViewVisibility};
use bevy_math::Vec3;
use bevy_mesh::Mesh3d;
use bevy_pbr::AtlasPointShadowReport;
use bevy_transform::components::GlobalTransform;
use sf_tunables::Type;
use sf_tunables_bevy::Tunables;

use super::*;
use crate::lamp_cache::LampShadowMobility;
use crate::{LampShadowAtlasReports, PointShadowPlugin};

/// Frames in which the chain ran.
#[derive(Resource, Default)]
struct Ran(usize);

const REACH: ShadowReach = ShadowReach { unshadowed: 3.0, shadowed: 10.0 };

fn confirm(lamps: Query<(Entity, Ref<AtlasPointShadowMap>)>, mut reports: ResMut<LampShadowAtlasReports>) {
    for (lamp, map) in lamps.iter().filter(|(_, map)| map.is_changed() && map.draw_faces != 0) {
        let live = map.draw_to_live;
        let report = AtlasPointShadowReport { plan: map.plan, confirmed: map.draw_faces & !live, confirmed_live: map.draw_faces & live, lost: false };
        reports.0.push((lamp, report));
    }
}

fn lamp(app: &mut App, at: Vec3) -> Entity {
    let shown = (InheritedVisibility::VISIBLE, ViewVisibility::VISIBLE);
    app.world_mut()
        .spawn((PointLight { range: 7.0, ..Default::default() }, REACH, BudgetedShadow::default(), GlobalTransform::from_translation(at), shown))
        .id()
}

fn wall(app: &mut App, at: Vec3) -> Entity {
    let bounds = Aabb::from_min_max(Vec3::splat(-0.5), Vec3::splat(0.5));
    let shown = (InheritedVisibility::VISIBLE, ViewVisibility::default());
    app.world_mut().spawn((Mesh3d::default(), bounds, GlobalTransform::from_translation(at), shown, LampShadowMobility::Static)).id()
}

/// Two lamps and a wall beside the first, slots for both that fade over three frames.
fn room() -> (App, [Entity; 2], Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_plugins(PointShadowPlugin);
    app.finish();
    app.cleanup();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)));
    app.insert_resource(PointShadowBudget { max: 2, fade_time: 0.3, ..PointShadowBudget::default() });
    app.init_resource::<Ran>().add_systems(Last, confirm);
    app.add_systems(PostUpdate, (|mut ran: ResMut<Ran>| ran.0 += 1).run_if(awake).after(LampShadowTurn));
    app.world_mut().spawn((Camera3d::default(), GlobalTransform::from_xyz(0.0, 0.0, -5.0)));
    let lamps = [Vec3::ZERO, Vec3::new(0.0, 0.0, 4.0)].map(|at| lamp(&mut app, at));
    let wall = wall(&mut app, Vec3::X * 3.0);
    run(&mut app, 20);
    (app, lamps, wall)
}

/// How many of `frames` the chain ran in.
fn run(app: &mut App, frames: usize) -> usize {
    app.world_mut().resource_mut::<Ran>().0 = 0;
    for _ in 0..frames {
        app.update();
    }
    app.world().resource::<Ran>().0
}

fn switch(app: &mut App, on: bool) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id_of(&ENABLED).expect("registered");
    tunables.set(id.untyped(), on.to_value()).expect("a bool");
}

fn shadow(app: &App, lamp: Entity) -> (bool, f32, bool) {
    let lamp = app.world().entity(lamp);
    let slot = lamp.get::<ShadowSlot>().copied().unwrap_or_default();
    (slot.held, slot.fade, lamp.contains::<AtlasPointShadowMap>())
}

/// It shines as far as `reach` (which the budget writes within a tenth of a millimetre).
fn shines(app: &App, lamp: Entity, reach: f32) -> bool {
    (app.world().get::<PointLight>(lamp).expect("a light").range - reach).abs() < 1e-3
}

#[test]
fn off_the_shadows_fade_then_nothing_runs_and_on_they_are_drawn_anew() {
    let (mut app, lamps, wall) = room();
    assert_eq!(lamps.map(|l| shadow(&app, l)), [(true, 1.0, true); 2]);

    // Twice: the second time finds all as it was.
    for round in 0..2 {
        switch(&mut app, false);
        app.update();
        let fade = shadow(&app, lamps[0]).1;
        assert!(fade > 0.0 && fade < 1.0, "it fades like a light that loses its slot: {fade}");
        run(&mut app, 10);
        assert_eq!(lamps.map(|l| shadow(&app, l)), [(false, 0.0, false); 2]);
        assert!(lamps.iter().all(|l| shines(&app, *l, REACH.unshadowed)));
        assert_eq!(run(&mut app, 50), 0, "nothing of the chain runs");

        // One that streams in shines without a shadow; the wall moves to another side of the first lamp.
        let late = lamp(&mut app, Vec3::new(0.0, 0.0, 40.0));
        let side = if round == 0 { Vec3::NEG_X } else { Vec3::X } * 3.0;
        *app.world_mut().get_mut::<GlobalTransform>(wall).unwrap() = GlobalTransform::from_translation(side);
        assert_eq!(run(&mut app, 5), 0);
        assert!(!shadow(&app, late).0 && shines(&app, late, REACH.unshadowed));

        switch(&mut app, true);
        run(&mut app, 20);
        assert_eq!(lamps.map(|l| shadow(&app, l)), [(true, 1.0, true); 2]);
        assert!(lamps.iter().all(|l| shines(&app, *l, REACH.shadowed)));
        let lists = app.world().get::<CubemapVisibleEntities>(lamps[0]).unwrap();
        let faces: Vec<bool> = (0..2).map(|f| lists.get(f).entities.contains(&wall)).collect();
        assert!(faces[usize::from(round == 0)], "the wall casts from where it stands now: {faces:?}");
    }
}

/// A preset without lamp shadows (`shadow.lamp.count` 0) costs as little as the switch.
#[test]
fn a_budget_of_none_sleeps_too() {
    let (mut app, lamps, _) = room();
    app.world_mut().resource_mut::<PointShadowBudget>().max = 0;
    run(&mut app, 10);
    assert_eq!(run(&mut app, 50), 0);
    assert_eq!(shadow(&app, lamps[0]), (false, 0.0, false));
    switch(&mut app, false);
    app.world_mut().resource_mut::<PointShadowBudget>().max = 2;
    assert_eq!(run(&mut app, 10), 0, "a count does not bring back what is switched off");
    switch(&mut app, true);
    run(&mut app, 20);
    assert_eq!(shadow(&app, lamps[0]), (true, 1.0, true));
}

/// Switched back on in the middle of the fade: nothing slept, nothing is lost.
#[test]
fn on_again_while_it_fades() {
    let (mut app, lamps, _) = room();
    switch(&mut app, false);
    app.update();
    switch(&mut app, true);
    assert_eq!(run(&mut app, 10), 10);
    assert_eq!(shadow(&app, lamps[0]), (true, 1.0, true));
}
