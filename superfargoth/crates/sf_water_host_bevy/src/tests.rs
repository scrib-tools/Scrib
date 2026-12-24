//! A made-up world: a cistern, a cellar and a dry attic.

use bevy_time::TimePlugin;
use sf_water::WaterBody;

use super::*;

const LOOK: f32 = 0.25;

fn id(name: &str) -> WorldspaceId {
    WorldspaceId::new(name)
}

/// The host over them, `active` the one one is in.
fn app(active: &str) -> App {
    let place = |name: &str, level| {
        let mut ws = Worldspace::new(name);
        ws.sea_level = level;
        (id(name), ws)
    };
    let all: BTreeMap<_, _> = [place("cistern", Some(2.0)), place("cellar", Some(-3.0)), place("attic", None)].into_iter().collect();
    struct Plain;
    impl WaterSource for Plain {}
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
