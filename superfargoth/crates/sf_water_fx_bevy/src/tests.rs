//! Who sprays, how much, in what light: the parts that need no GPU.
#![allow(clippy::float_cmp, clippy::cast_possible_truncation)] // exact: copied values, zeros; directions

use bevy_app::App;
use bevy_asset::{AssetApp, AssetPlugin, Assets};
use bevy_ecs::prelude::*;
use bevy_hanabi::{EffectAsset, EffectSpawner};
use bevy_light::DirectionalLight;
use bevy_math::{DVec2, DVec3, Vec3, Vec4};
use bevy_transform::components::{GlobalTransform, Transform};
use sf_coords::WorldPos;
use sf_water::network::spray::Spray;
use sf_water::underwater::sun_term;
use sf_water_bevy::{WaterCamera, WaterQuality};

use super::*;

/// 6 m wide, 5 m down, half a cubic metre a second for each metre.
pub(crate) fn fall() -> Spray {
    Spray { at: DVec3::ZERO, along: DVec2::Y, width: 6.0, drop: 5.0, run: 1.5, unit: 0.5, speed: 10.0, time: 1.0 }
}

#[test]
fn rates_follow_the_fall_and_stay_within_the_cap() {
    let set = WaterSpraySettings::default();
    let one = |s: Spray, set: &WaterSpraySettings| plan(&[s], DVec3::ZERO, set)[0];
    let base = one(fall(), &set);
    assert!((base.rates[0] - fall().rate(PER_M[0])).abs() < 1e-9 && (base.rates[1] - fall().rate(PER_M[1])).abs() < 1e-9, "{base:?}");
    assert_eq!(base.grow, [1.0, 1.0]);
    let twice = one(fall(), &WaterSpraySettings { amount: 2.0, ..set });
    assert!((twice.rates[1] - 2.0 * base.rates[1]).abs() < 1e-9);
    // More water than the slabs hold: never past them, wider cards for the rest.
    let big = Spray { width: 60.0, drop: 30.0, unit: 5.0, time: 2.5, ..fall() };
    let plans = one(big, &set);
    assert!(plans.rates[0] * flight(&big) <= f64::from(CAPACITY[0]) && plans.rates[1] * f64::from(set.mist_life_s) <= f64::from(CAPACITY[1]));
    assert_eq!(plans.grow[0], WIDEST);
    // Twenty of them share the cap.
    let many: Vec<Spray> = (0..20).map(|k| Spray { at: DVec3::new(f64::from(k), 0.0, 0.0), ..big }).collect();
    let plans = plan(&many, DVec3::ZERO, &set);
    assert_eq!(plans.iter().map(|p| p.fall).collect::<Vec<_>>(), (0..FALLS).collect::<Vec<_>>(), "the nearest");
    let alive: f64 = plans.iter().map(|p| p.rates[0] * flight(&big) + p.rates[1] * f64::from(set.mist_life_s)).sum();
    assert!((alive - 12_000.0).abs() < 1.0, "{alive}");
    assert!(plan(&many, DVec3::new(0.0, 0.0, 900.0), &set).is_empty() && plan(&many, DVec3::ZERO, &WaterSpraySettings { on: false, ..set }).is_empty());
}

#[test]
fn the_settings_reach_the_cards() {
    let set = WaterSpraySettings::default();
    let of = |set: &WaterSpraySettings| look(Kind::Mist, &fall(), 1.0, set, Vec3::ONE, 1.0, (Vec3::ZERO, Vec4::ZERO));
    let base = of(&set);
    assert_eq!(of(&WaterSpraySettings { size: 2.0, ..set }).size, 2.0 * base.size);
    assert_eq!(of(&WaterSpraySettings { mist_life_s: 8.0, ..set }).life, 8.0);
    assert_eq!(of(&WaterSpraySettings { mist_height: 2.0, ..set }).rise, 2.0 * base.rise);
    let thin = WaterSpraySettings { mist_opacity: 0.02, ..set };
    assert_eq!((of(&thin).alpha, look(Kind::Drops, &fall(), 1.0, &thin, Vec3::ONE, 1.0, (Vec3::ZERO, Vec4::ZERO)).alpha), (0.02, DROP_OPACITY), "the mist's alone");
    // The wind carries the mist out of a still box: the box grows with it.
    let windy = look(Kind::Mist, &fall(), 1.0, &set, Vec3::ONE, 1.0, (Vec3::new(10.0, 0.0, 0.0), Vec4::ZERO));
    assert!(bounds(Kind::Mist, &windy).half_extents.x > bounds(Kind::Mist, &base).half_extents.x + 20.0);
}

#[test]
fn lit_by_the_sun_and_dark_without_it() {
    let sun = Vec3::splat(100_000.0);
    let high = Vec3::new(0.0, 0.8, 0.6);
    let front = light_of(&[(sun, high)], &[], Vec3::ZERO, 0.25, high);
    let behind = light_of(&[(sun, high)], &[], Vec3::ZERO, 0.25, -high);
    let wall = sun_term(sun, Vec3::Y);
    eprintln!("sun behind the eye {:.2}, behind the fall {:.2} of a white wall", front.x / wall.x, behind.x / wall.x);
    assert!(behind.x > 1.5 * front.x && front.x > 0.3 * wall.x);
    assert_eq!(light_of(&[(sun, Vec3::new(0.0, -0.3, 0.95))], &[], Vec3::ZERO, 0.25, high), Vec3::ZERO, "a sun that has set");
    assert_eq!(light_of(&[], &[], Vec3::splat(2.0), 0.25, high), Vec3::splat(2.0));
}

/// What the land keeps from the fall is the sun's own light, light by light; the sky's stays. Asked again only once a light has turned.
#[test]
fn shade_takes_the_sun_and_leaves_the_sky() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    let (sun, toward) = (Vec3::splat(100_000.0), Vec3::new(0.0, 0.6, 0.8));
    let sky = Vec3::splat(3_000.0);
    let lit = light_of(&[(sun, toward)], &[1.0], sky, 0.25, Vec3::Z).x;
    let half = light_of(&[(sun, toward)], &[0.5], sky, 0.25, Vec3::Z).x;
    let shade = light_of(&[(sun, toward)], &[0.0], sky, 0.25, Vec3::Z).x;
    eprintln!("lit {lit:.0}, half {half:.0}, in shade {shade:.0}");
    assert!((shade - (sky.x + 0.25 * sun_term(sun, toward).x)).abs() < 1.0 && shade < 0.7 * lit && (half - f32::midpoint(lit, shade)).abs() < 1.0);
    assert_eq!(light_of(&[(Vec3::ZERO, toward)], &[0.0], sky, 0.25, Vec3::Z), light_of(&[(Vec3::ZERO, toward)], &[1.0], sky, 0.25, Vec3::Z), "night");

    let wall: ShadeFn = std::sync::Arc::new(|toward, _| {
        ASKED.fetch_add(1, Ordering::Relaxed);
        if toward.y > 0.5 { 1.0 } else { 0.0 }
    });
    let march = ShadeMarch { reach_m: 600.0, steps: 40 };
    let at = |up: f32| Vec3::new(0.0, up.sin(), up.cos());
    let mut shaded = Shaded::default();
    let mut ask = |sun_up: f32, march| (shaded.of(&wall, march, &[(sun, at(sun_up)), (sun, at(1.0))]), ASKED.load(Ordering::Relaxed));
    assert_eq!(ask(0.7, march), (vec![1.0, 1.0], 2));
    assert_eq!(ask(0.7001, march), (vec![1.0, 1.0], 2), "the sun has hardly moved");
    assert_eq!(ask(0.4, march), (vec![0.0, 1.0], 3), "behind the wall, the other light is not");
    assert_eq!(ask(0.4, ShadeMarch { steps: 10, ..march }).1, 5, "another setting asks again");
}

#[test]
fn it_looks_downstream() {
    for along in [DVec2::X, DVec2::Y, DVec2::new(-0.6, -0.8)] {
        let z = facing(along) * Vec3::Z;
        assert!((z - Vec3::new(along.x as f32, 0.0, along.y as f32)).length() < 1e-5, "{along}: {z}");
    }
}

fn no_fog() -> TranslucentFog {
    TranslucentFog { volume: Handle::default(), params: sf_render_order_bevy::NO_FOG }
}

/// On the game's grid: the effects come with their fall as children without a cell, follow it when the camera crosses cells, and the
/// quality, the reach and a fall that goes take them away.
#[test]
fn effects_follow_their_fall_on_the_grid() {
    use sf_world_bevy::big_space::prelude::*;
    let mut app = App::new();
    app.add_plugins((bevy_app::TaskPoolPlugin::default(), AssetPlugin::default(), sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins, BigSpaceStationaryPlugin));
    app.init_asset::<EffectAsset>().init_resource::<WaterSpraySettings>().insert_resource(no_fog()).insert_resource(WaterQuality::High).add_systems(Update, spray);
    let root = app.world_mut().spawn(BigSpaceRootBundle { grid: sf_world_bevy::world_grid(), ..Default::default() }).id();
    let at = |p: DVec3| sf_world_bevy::to_grid(WorldPos::from_f64(p));
    let camera = app.world_mut().spawn((WaterCamera, FloatingOrigin, at(DVec3::new(40_000.0, 2.0, 10.0)), ChildOf(root))).id();
    let (cell, transform) = at(DVec3::new(40_020.0, 0.0, 0.0));
    let place = (cell, transform.with_rotation(facing(DVec2::X)), Stationary, ChildOf(root));
    let shape = fall();
    let fall = app.world_mut().spawn((FallSpray(shape), place)).id();
    app.world_mut().spawn((DirectionalLight::default(), Transform::default()));
    for _ in 0..3 {
        app.update();
    }
    let seen = |app: &mut App| -> Vec<(GlobalTransform, f32)> {
        app.world_mut().query::<(&Cards, &GlobalTransform, &EffectSpawner)>().iter(app.world()).map(|(_, t, e)| (*t, e.settings.count().range()[0])).collect()
    };
    let check = |app: &mut App| {
        let parent = *app.world().get::<GlobalTransform>(fall).unwrap();
        let cards = seen(app);
        assert_eq!(cards.len(), 2);
        for (t, _) in &cards {
            assert!(t.translation().distance(parent.translation()) < 1e-3 && (t.rotation() * Vec3::Z).distance(Vec3::X) < 1e-4, "{t:?} {parent:?}");
        }
        parent.translation()
    };
    let before = check(&mut app);
    let mut rates: Vec<f32> = seen(&mut app).iter().map(|c| c.1).collect();
    rates.sort_by(f32::total_cmp);
    assert!((f64::from(rates[0]) - shape.rate(PER_M[1])).abs() < 1e-3 && (f64::from(rates[1]) - shape.rate(PER_M[0])).abs() < 0.1, "{rates:?}");
    // The camera goes far enough for another origin cell, the fall still in reach.
    app.world_mut().entity_mut(camera).insert(at(DVec3::new(40_140.0, 2.0, 10.0)));
    for _ in 0..3 {
        app.update();
    }
    let after = check(&mut app);
    eprintln!("the fall in render space: {before:.1} then {after:.1}");
    assert!(before.distance(after) > 1.0, "no origin shift happened");
    app.insert_resource(WaterQuality::Low);
    app.update();
    assert!(seen(&mut app).is_empty(), "none on Low");
    app.insert_resource(WaterQuality::Medium);
    app.update();
    assert_eq!(seen(&mut app).len(), 2);
    app.world_mut().despawn(fall);
    app.update();
    assert!(seen(&mut app).is_empty());
    assert_eq!(app.world().resource::<Assets<EffectAsset>>().len(), 2, "one asset a kind");
}

/// BG-577: a told sky takes the place of the guessed share of the sun, it does not come on top.
#[test]
fn a_told_sky_replaces_the_share_of_the_sun() {
    use sf_render_order_bevy::SkyIrradiance;
    let told = SkyIrradiance(Some(Vec3::splat(std::f32::consts::PI)));
    let (ambient, share) = SkyIrradiance::or_share(Some(&told), Vec3::ONE, 0.25);
    assert!((ambient - Vec3::splat(2.0)).abs().max_element() < 1e-5 && share == 0.0);
    assert_eq!(SkyIrradiance::or_share(Some(&SkyIrradiance(None)), Vec3::ONE, 0.25), (Vec3::ONE, 0.25));
    assert_eq!(SkyIrradiance::or_share(None, Vec3::ONE, 0.25), (Vec3::ONE, 0.25));
}
