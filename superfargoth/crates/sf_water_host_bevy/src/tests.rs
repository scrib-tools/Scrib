//! A made-up world: a cistern, a cellar and a dry attic.

use bevy_time::TimePlugin;
use sf_water::WaterBody;

use super::*;

const LOOK: f32 = 0.25;

fn id(name: &str) -> WorldspaceId {
    WorldspaceId::new(name)
}

struct Plain;
impl WaterSource for Plain {}

/// The host over them, `active` the one one is in.
fn app(active: &str) -> App {
    let place = |name: &str, level| {
        let mut ws = Worldspace::new(name);
        ws.sea_level = level;
        (id(name), ws)
    };
    let all: BTreeMap<_, _> = [place("cistern", Some(2.0)), place("cellar", Some(-3.0)), place("attic", None)].into_iter().collect();
    let mut world = WaterWorld::new();
    let levels = add_interiors(&mut world, &Plain, &all, &id("nowhere"));
    let look = WaterLook { roughness: LOOK, ..WaterLook::default() };
    let pools = levels.into_iter().map(|(ws, level)| (ws, Pool { level, look, bounds: Some([Vec2::ZERO, Vec2::splat(8.0)]) })).collect();
    let mut app = App::new();
    app.add_plugins(TimePlugin).insert_resource(ActiveWorldspace(Some(id(active)))).init_resource::<WorldspaceRegistry>();
    for ws in all.keys() {
        WorldspaceRegistry::ensure_in(app.world_mut(), ws);
    }
    add(&mut app, world, Pools::new(pools));
    app.update();
    app.update();
    app
}

fn go(app: &mut App, to: &str) {
    app.insert_resource(ActiveWorldspace(Some(id(to))));
    app.update();
    app.update();
}

fn shown(app: &mut App) -> Vec<(Entity, WaterSurface, RenderLayers)> {
    app.world_mut().query::<(Entity, &WaterSurface, &RenderLayers)>().iter(app.world()).map(|(e, s, l)| (e, *s, l.clone())).collect()
}

#[test]
fn the_pool_of_the_active_worldspace_is_there_and_no_other() {
    let mut app = app("cistern");
    let [(first, surface, layers)] = shown(&mut app).try_into().expect("one pool");
    assert_eq!((surface.level, surface.look.roughness, surface.bounds), (2.0, LOOK, Some([Vec2::ZERO, Vec2::splat(8.0)])));
    assert_eq!(layers, RenderLayers::layer(app.world().resource::<WorldspaceRegistry>().get(&id("cistern")).expect("it is there").layer));
    assert!(!app.world().resource::<WaterFrame>().enabled, "there is no sea");
    go(&mut app, "cellar");
    let [(second, surface, _)] = shown(&mut app).try_into().expect("one pool");
    assert!(second != first && (surface.level + 3.0).abs() < 1e-6);
    go(&mut app, "attic");
    assert!(shown(&mut app).is_empty(), "the attic is dry");
    go(&mut app, "cistern");
    despawn_world(app.world_mut());
    assert!(shown(&mut app).is_empty());
    app.update();
    assert_eq!(shown(&mut app).len(), 1, "a new world has its own");
}

#[test]
fn the_pool_keeps_its_place_when_the_origin_moves() {
    let mut app = app("cistern");
    app.insert_resource(WaterOrigin(IVec3::new(1, -1, 0)));
    app.update();
    let surface = shown(&mut app)[0].1;
    assert_eq!((surface.level, surface.bounds), (2.0 + sf_coords::GRID_CELL, Some([Vec2::new(-sf_coords::GRID_CELL, 0.0), Vec2::new(8.0 - sf_coords::GRID_CELL, 8.0)])));
}

#[test]
fn a_moving_water_follows_the_fixed_clock() {
    let mut app = app("cistern");
    add_step(&mut app);
    app.insert_resource(bevy_time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)));
    app.update();
    app.update();
    assert!(app.world().resource::<Water>().time > 0.0);
    assert_eq!(app.world().resource::<Water>().world.get(&id("cellar")).map(|w| w.bodies().iter().map(|b: &WaterBody| b.level).collect::<Vec<_>>()), Some(vec![-3.0]));
}

const SEA_LEVEL: f32 = 4.0;

/// An app with one sea at [`SEA_LEVEL`] in "coast", under a wind of 10 m/s along +x; `active` the place one is in.
fn at_sea(active: &str) -> App {
    let place = SeaPlace { worldspace: id("coast"), level: SEA_LEVEL };
    let wind = sf_water::WindInput { speed: 10.0, toward: Vec2::X };
    let (params, bodies) = sea_parts(&Plain, &place, wind);
    let sea = Sea { place, params, cascades: sf_water::Cascades::default(), seed: 3, shore: sf_water::ShoreSettings::default() };
    let mut world = WaterWorld::new();
    world.insert(id("coast"), sea.water(bodies));
    let mut app = App::new();
    app.add_plugins(TimePlugin).insert_resource(ActiveWorldspace(Some(id(active)))).init_resource::<WorldspaceRegistry>();
    WorldspaceRegistry::ensure_in(app.world_mut(), &id("coast"));
    add(&mut app, world, Pools::default());
    add_step(&mut app);
    add_sea(&mut app, sea, None);
    app.insert_resource(bevy_time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)));
    app
}

fn height(app: &App) -> f64 {
    let at = sf_coords::WorldPos::new(IVec3::ZERO, bevy_math::Vec3::new(5.0, 0.0, 7.0));
    app.world().resource::<Water>().world.sample(&id("coast"), at).expect("it is sea").height
}

#[test]
fn the_sea_has_one_surface_and_moves_and_a_new_world_has_its_own() {
    let mut app = at_sea("coast");
    let heights: Vec<f64> = (0..60).map(|_| { app.update(); height(&app) }).collect();
    let (lo, hi) = heights.iter().fold((f64::MAX, f64::MIN), |(a, b), h| (a.min(*h), b.max(*h)));
    assert!(hi - lo > 0.05 && lo > 0.0 && hi < 8.0, "a swell about its level: {lo:.2} .. {hi:.2}");
    let frame = app.world().resource::<WaterFrame>();
    assert!(frame.enabled && (frame.level - SEA_LEVEL).abs() < 1e-6);
    let seas = |app: &mut App| app.world_mut().query::<&OceanSurface>().iter(app.world()).count();
    assert_eq!(seas(&mut app), 1);
    despawn_world(app.world_mut());
    assert_eq!(seas(&mut app), 0);
    app.update();
    assert_eq!(seas(&mut app), 1);
    let mut inland = at_sea("cellar");
    inland.update();
    assert!(!inland.world().resource::<WaterFrame>().enabled, "elsewhere it is not drawn");
}

/// The bake runs beside the game; what it finds reaches the query, the drawn waves and the optics by area, and its system ends.
#[test]
fn a_shore_reaches_the_query_the_waves_and_the_optics() {
    let mut app = at_sea("coast");
    let hi = bevy_math::DVec2::splat(200.0);
    // Land where x > 100, a beach of 1:10 before it.
    let mask = sf_water::WetMask::from_ground(-hi, hi, 5.0, f64::from(SEA_LEVEL), |p| Some(f64::from(SEA_LEVEL) + (p.x - 100.0) * 0.1));
    let optics: ShoreOptics = Box::new(|field| Some(sf_water::OpticsMap { width: field.width, height: 1, cell: field.texel, origin: field.origin, index: vec![0; field.width] }));
    add_shore(&mut app, std::sync::Arc::new(mask), sf_water::ShoreSettings::default(), Some(optics));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while app.world().contains_resource::<sea::ShoreBake>() && std::time::Instant::now() < end {
        std::thread::sleep(std::time::Duration::from_millis(10));
        app.update();
    }
    let world = app.world();
    assert!(!world.contains_resource::<sea::ShoreBake>(), "it has ended");
    let field = world.resource::<sf_water_bevy::WaterShoreInput>().field.clone().expect("the drawn waves have it");
    assert!(world.resource::<Water>().world.get(&id("coast")).is_some_and(|w| w.shore().is_some()), "the query has it");
    assert_eq!(world.resource::<sf_water_bevy::WaterRegionsInput>().map.as_ref().map(|m| m.width), Some(field.width));
    let ((near, _), (far, _)) = (field.sample(90.0, 0.0), field.sample(-100.0, 0.0));
    assert!(near < far, "{near} m and {far} m from the shore");
}
