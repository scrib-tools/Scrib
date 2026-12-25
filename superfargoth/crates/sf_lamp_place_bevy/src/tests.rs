//! Lamps over made-up ground, roofs and walls: what the rays find, and the day gate that reads it.

use std::time::Duration;

use bevy_app::App;
use bevy_camera::Camera3d;
use bevy_camera::visibility::{InheritedVisibility, ViewVisibility};
use bevy_ecs::prelude::*;
use bevy_light::PointLight;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::{GlobalTransform, Transform};
use glam::Vec3;
use sf_controller::{GroundHit, GroundProbe, ProbeQuery};
use sf_coords::WorldPos;
use sf_sky::lamp_sight::DayAccess;
use sf_sky::{SkyClock, SkySettings, Weather};
use sf_sky_bevy::{
    BudgetedShadow, CurrentSky, LampsAskingPlace, NoLightProxy, PointShadowBudget, PointShadowPlugin, ShadowContrastGate, ShadowPlace, ShadowQualityPlugin, ShadowSlot,
    SkyCamera,
};
use sf_tunables::{Def, Type};
use sf_tunables_bevy::{Tunables, TunablesPlugin};
use sf_world::WorldspaceId;
use sf_world_bevy::{WorldspaceRoot, to_grid};

use crate::{LampPlacePlugin, LampPlaceSettings, PLACE_PER_FRAME, PLACE_REACH, PLACE_REFRESH, PLACE_SPREAD, TUNABLES, place_of};

/// Boxes as `(min, max)`, metres.
#[derive(Resource, Clone)]
struct Boxes(Vec<(Vec3, Vec3)>);

impl GroundProbe for Boxes {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, out) in queries.iter().zip(out) {
            let from = q.origin.to_f64().as_vec3();
            let nearest = self.0.iter().filter_map(|&(min, max)| {
                let (a, b) = ((min - from) / q.dir, (max - from) / q.dir);
                let (enter, leave) = (a.min(b).max_element(), a.max(b).min_element());
                (enter <= leave && leave >= 0.0).then_some(enter.max(0.0)).filter(|d| *d <= q.max)
            });
            *out = nearest.reduce(f32::min).map(|d| GroundHit::new(q.origin.offset(q.dir * d), Vec3::Y, d, sf_controller::SurfaceId::DEFAULT));
        }
    }
}

fn slab(at: Vec3, size: Vec3) -> (Vec3, Vec3) {
    (at - 0.5 * size, at + 0.5 * size)
}

fn ground() -> (Vec3, Vec3) {
    slab(Vec3::new(0.0, -0.5, 0.0), Vec3::new(200.0, 1.0, 200.0))
}

/// A roof without walls, 6 m wide, 4 m up, over `x`.
fn roof(x: f32) -> (Vec3, Vec3) {
    slab(Vec3::new(x, 4.0, 0.0), Vec3::new(6.0, 0.2, 6.0))
}

fn at(x: f32, y: f32) -> WorldPos {
    WorldPos::from_f64(Vec3::new(x, y, 0.0).as_dvec3())
}

/// High and a little to one side, as at noon.
const SUN: Vec3 = Vec3::new(0.196_116_14, 0.980_580_7, 0.0);

#[test]
fn a_lamp_in_the_open_has_all_the_day_and_one_under_a_roof_does_not() {
    let world = Boxes(vec![ground(), roof(20.0)]);
    let s = LampPlaceSettings::default();
    let open = place_of(&world, at(0.0, 5.0), 15.0, Some(SUN), &s).expect("ground under it");
    assert!((open.nearest_m - 5.0).abs() < 1e-3, "{open:?}");
    assert_eq!(open.day, DayAccess { beam: true, sky: 1.0 });
    let covered = place_of(&world, at(20.0, 3.0), 15.0, Some(SUN), &s).expect("ground under it");
    assert!(!covered.day.beam && covered.day.sky < 0.9, "{covered:?}");
    // The sun below the horizon reaches nobody.
    assert!(!place_of(&world, at(0.0, 5.0), 15.0, None, &s).expect("ground").day.beam);
    assert_eq!(place_of(&world, at(0.0, 50.0), 15.0, Some(SUN), &s), None, "nothing in its range for a shadow to fall on");
}

/// What a lamp does not light says nothing about its shadows, and its own lantern hides nothing.
#[test]
fn only_places_the_lamp_reaches_count() {
    let s = LampPlaceSettings::default();
    // A wall 1 m beside the lamp: the ground behind it is dark, but not lit by the lamp either.
    let wall = slab(Vec3::new(1.0, 2.0, 0.0), Vec3::new(0.2, 4.0, 40.0));
    let behind_roof = slab(Vec3::new(3.0, 4.0, 0.0), Vec3::new(3.0, 0.2, 40.0));
    let sun = Vec3::new(-SUN.x, SUN.y, 0.0);
    let place = place_of(&Boxes(vec![ground(), wall, behind_roof]), at(0.0, 3.0), 15.0, Some(sun), &s).expect("place");
    assert!(place.day.beam, "{place:?}");
    assert!((place.nearest_m - 0.9).abs() < 1e-3, "the wall is nearer than the ground: {place:?}");
    // The same roof with the wall gone: its shade is in the lamp's light.
    let shade = place_of(&Boxes(vec![ground(), slab(Vec3::new(1.5, 2.8, 0.0), Vec3::new(1.4, 0.1, 40.0))]), at(0.0, 3.0), 15.0, Some(sun), &s);
    assert!(!shade.expect("place").day.beam);
}

/// A strong lamp, lumens: a radius of 5 m at 8000 lm per m2 of it.
const STRONG: f32 = 200_000.0;

/// The game's own way: the budget, its gate at noon, and this plugin. Two equal warm lamps, one in the open, one under a
/// roof; `by_sight` through its tunable, as the panel sets it.
fn noon_app(by_sight: bool, lumens: f32) -> (App, [Entity; 2]) {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, ShadowQualityPlugin, PointShadowPlugin, LampPlacePlugin::<Boxes>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)))
        .insert_resource(Boxes(vec![ground(), roof(20.0)]));
    let settings = SkySettings::default();
    app.insert_resource(CurrentSky(settings.evaluate(&SkyClock::at(172.0, 12.0, &settings.calendar), &Weather::default())));
    set(&mut app, &sf_sky_bevy::LAMP_COUNT, 4);
    set(&mut app, &sf_sky_bevy::LAMP_FADE, [100.0, 200.0]);
    // Bevy's own cube maps: the atlas waits for a render world before a shadow shows.
    set(&mut app, &sf_sky::shadow_atlas::ENABLED, false);
    set(&mut app, &sf_sky_bevy::DAY_GATE_BY_SIGHT, by_sight);
    let camera = (Camera3d::default(), SkyCamera::default(), GlobalTransform::from_xyz(10.0, 2.0, 0.0));
    app.world_mut().spawn(camera);
    let root = app.world_mut().spawn((WorldspaceRoot { id: WorldspaceId::new("made_up"), layer: 0 }, Transform::IDENTITY)).id();
    let lamps = [0.0, 20.0].map(|x| {
        let place = Transform::from_xyz(x, 3.0, 0.0);
        let light = PointLight { intensity: lumens, range: 15.0, ..Default::default() };
        let shown = (InheritedVisibility::VISIBLE, ViewVisibility::VISIBLE);
        app.world_mut().spawn((light, BudgetedShadow::default(), NoLightProxy, to_grid(at(x, 3.0)).0, place, GlobalTransform::from(place), shown, ChildOf(root))).id()
    });
    (app, lamps)
}

fn set<T: Type + Sync>(app: &mut App, def: &Def<T>, value: T) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id_of(def).unwrap_or_else(|e| panic!("{e}"));
    tunables.set(id.untyped(), value.to_value()).unwrap_or_else(|e| panic!("{e}"));
}

fn shadowed(app: &App, lamp: Entity) -> bool {
    app.world().get::<ShadowSlot>(lamp).is_some_and(|s| s.held && s.fade > 0.0)
}

/// At noon the lamp under the roof keeps its shadow and the one in the sun does not, with the same light in both.
#[test]
fn at_noon_a_lamp_under_a_roof_keeps_its_shadow() {
    let (mut app, [open, covered]) = noon_app(true, STRONG);
    for _ in 0..12 {
        app.update();
    }
    let place = app.world().get::<ShadowPlace>(covered).expect("looked at").0;
    assert!(!place.day.beam, "{place:?}");
    assert!(shadowed(&app, covered), "an eye sees it there: {place:?}");
    assert!(!shadowed(&app, open), "the sun drowns it");
    // The roof goes (a house streams out): the next look finds the sun, the shadow fades.
    app.insert_resource(Boxes(vec![ground()]));
    for _ in 0..40 {
        app.update();
    }
    assert!(!shadowed(&app, covered));
}

/// A roof is no reason by itself: enough of the sky comes in under one without walls to drown a weak lamp's shadow.
#[test]
fn a_weak_lamp_under_an_open_roof_is_drowned_by_the_sky() {
    let (mut app, [_, covered]) = noon_app(true, 0.15 * STRONG);
    for _ in 0..12 {
        app.update();
    }
    assert!(!app.world().get::<ShadowPlace>(covered).expect("looked at").0.day.beam);
    assert!(!shadowed(&app, covered));
}

/// Off (the default) nobody asks and no ray is cast.
#[test]
fn off_it_looks_at_nothing() {
    let (mut app, lamps) = noon_app(false, STRONG);
    for _ in 0..6 {
        app.update();
    }
    assert!(app.world().resource::<LampsAskingPlace>().0.is_empty());
    assert!(lamps.iter().all(|e| app.world().get::<ShadowPlace>(*e).is_none()));
    assert!(!ShadowContrastGate::default().by_sight && app.world().resource::<PointShadowBudget>().contrast_gate.enabled);
}

/// Every tunable reaches the settings, live.
#[test]
fn tunables_change_the_settings() {
    let (mut app, _) = noon_app(true, STRONG);
    app.update();
    set(&mut app, &PLACE_REFRESH, 5.0);
    set(&mut app, &PLACE_PER_FRAME, 7);
    set(&mut app, &PLACE_REACH, 9.0);
    set(&mut app, &PLACE_SPREAD, 0.5);
    app.update();
    assert_eq!(*app.world().resource::<LampPlaceSettings>(), LampPlaceSettings { refresh_s: 5.0, per_frame: 7, reach_m: 9.0, spread_m: 0.5 });
    assert_eq!(TUNABLES.len(), 4);
}
