//! What the people's splashes cost, counted, and that they are those of the rule that asks the water for everybody. Made-up people
//! over a made-up sea; nothing steps them, they stay where they are put.

use std::time::Duration;

use bevy_app::Last;
use bevy_time::{Fixed, TimePlugin, TimeUpdateStrategy};
use glam::{DVec3, Vec3};
use sf_controller_bevy::{SurfaceId, WaterFloor};
use sf_records::{RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, TunablesPlugin};
use sf_water::{Cascades, SpectrumParams, WaterBody, WaterWorld, WaveTwin, WorldspaceWater};
use sf_world::Worldspace;

use super::*;

const HZ: f64 = 60.0;
const RECORDS: &str = r#"[define(kind: "sf.fx.water", id: "default", value: (splash: [(from_j: 1.0, effect: "a_splash")], max_size: 100.0))]"#;

/// The splashes since the last look: how large, where.
#[derive(Resource, Default)]
struct Seen(Vec<(f32, WorldPos)>);

fn records() -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    assert!(apply_record_file(&mut db, source, RECORDS, RecordFormat::Ron).unwrap().errors.is_empty());
    Arc::new(db)
}

fn seas() -> [WorldspaceId; 2] {
    ["a sea", "another sea"].map(WorldspaceId::new)
}

/// Two open seas at level 0 with a swell, the first the place, and the splashes on 1/60 s ticks.
fn app() -> App {
    let mut world = WaterWorld::new();
    for (seed, id) in (7..).zip(seas()) {
        let mut ws = Worldspace::new(id.as_str());
        (ws.has_terrain, ws.sea_level) = (true, Some(0.0));
        let mut water = WorldspaceWater::new(WaterBody::from_worldspace(&id, &ws).into_iter().collect());
        water.set_waves(Some(WaveTwin::new(&SpectrumParams::default(), &Cascades::default(), seed, 1, 32)));
        world.insert(id, water);
    }
    let frame = Duration::from_secs_f64(1.0 / HZ);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .insert_resource(ActiveWorldspace(Some(seas()[0].clone())))
        .insert_resource(Water { world, time: 0.0 })
        .add_plugins(WaterFxPlugin(Some(records())))
        .init_resource::<Seen>()
        .add_systems(Last, |mut asked: MessageReader<FxRequest>, mut seen: ResMut<Seen>| {
            seen.0.extend(asked.read().map(|r| match r {
                FxRequest::Play(PlayFx { size, at: FxPlace::World(at), .. }) => (*size, *at),
                _ => panic!("a splash is at a place and ends by itself"),
            }));
        });
    let _on = app.add_tunable(&FX_ENABLED);
    crate::shadow_tunables::set_layer(&mut app.world_mut().resource_mut::<Tunables>(), &FX_ENABLED, true, SetBy::User, "test");
    crate::shadow_tunables::set_layer(&mut app.world_mut().resource_mut::<Tunables>(), &FX_WATER, true, SetBy::User, "test");
    app.update();
    app
}

/// The next tick: the sea moves on.
fn tick(app: &mut App, n: u32) {
    app.world_mut().resource_mut::<Water>().world.step(f64::from(n) / HZ);
    app.update();
}

fn at(x: f64, y: f64) -> WorldPos {
    WorldPos::from_f64(DVec3::new(x, y, 3.0))
}

/// A hundred ticks with fifty people on a pier, in the shallows or swimming: nobody asks the water anything (the sea's waves, worked out by the first
/// who asks in a step, stay undone). One who falls asks each tick they fall and once more on the tick after.
#[test]
fn nobody_asks_the_water_while_nobody_falls() {
    let mut app = app();
    let mut people = Vec::new();
    for (i, y) in (0..50).zip([4.0, -0.3, -1.5].into_iter().cycle()) {
        let mut m = Mover::new(at(f64::from(i), y), 0.0, MoverParams::default(), WorldPos::ORIGIN);
        m.loco.vertical_speed = 0.0;
        if i % 3 == 2 {
            m.loco.mode = MoverMode::Swim { surface: 1.5 };
        }
        people.push(if i % 10 == 0 { app.world_mut().spawn(ActionBody::new(m.loco, m.params, WorldPos::ORIGIN)).id() } else { app.world_mut().spawn(m).id() });
    }
    let steps = |app: &App| app.world().resource::<Water>().world.get(&seas()[0]).unwrap().wave_steps();
    for n in 0..100 {
        tick(&mut app, n);
    }
    assert_eq!(steps(&app), 0, "nobody falls");
    let falls = people[1];
    let mut m = Mover::new(at(1.0, 30.0), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    m.loco.vertical_speed = -5.0;
    app.world_mut().entity_mut(falls).insert(m);
    for n in 100..110 {
        tick(&mut app, n);
    }
    assert_eq!(steps(&app), 10, "one falls for ten ticks");
    app.world_mut().get_mut::<Mover>(falls).unwrap().loco.vertical_speed = 0.0;
    for n in 110..200 {
        tick(&mut app, n);
    }
    assert_eq!(steps(&app), 11, "they land: once more");
    assert!(app.world().resource::<Seen>().0.is_empty());
}

/// Ten thousand ticks of people put over, into and out of two seas, falling, standing, flying, asleep: every splash is one of the rule that remembers
/// and asks for everybody.
#[test]
fn splashes_are_those_of_asking_for_everybody() {
    let mut app = app();
    let db = records();
    let mut people: Vec<Entity> = Vec::new();
    for i in 0..10 {
        let m = Mover::new(at(f64::from(i), 3.0), 0.0, MoverParams::default(), WorldPos::ORIGIN);
        let body = ActionBody::new(m.loco.clone(), m.params, WorldPos::ORIGIN);
        people.push(match i {
            0..6 => app.world_mut().spawn(m).id(),
            6..8 => app.world_mut().spawn(body).id(),
            _ => app.world_mut().spawn((m, body)).id(),
        });
    }
    let mut seed = 7_u32;
    let mut roll = |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) % n
    };
    // Everybody with dry feet after the last tick, and in which sea.
    let mut dry: HashMap<Entity, (WorldPos, f32)> = HashMap::new();
    let (mut place, mut total) = (seas()[0].clone(), 0);
    let dt = app.world().resource::<Time<Fixed>>().timestep().as_secs_f32();
    for n in 0..10_000 {
        for _ in 0..roll(4) {
            let (e, what, led) = (people[roll(10) as usize], roll(20), roll(2) == 0);
            let (y, fall) = ([3.0, 0.4, 0.05, -0.02, -0.2, -2.0][roll(6) as usize], [0.0, 0.0, 2.0, 15.0, 49.0][roll(5) as usize]);
            if what == 0 {
                app.world_mut().entity_mut(e).insert(Dormant);
            } else if what < 3 {
                app.world_mut().entity_mut(e).remove::<Dormant>();
            }
            let world = app.world_mut();
            let change = |loco: &mut Locomotion| match what {
                3 => loco.mode = MoverMode::Fly { hover: None },
                4..6 => loco.mode = MoverMode::Ground,
                6 => loco.mode = MoverMode::Swim { surface: 1.0 },
                7 => loco.traversing = !loco.traversing,
                8 => loco.water_floor = if loco.water_floor.is_some() { None } else { Some(WaterFloor { height: 0.0, normal: Vec3::Y, surface: SurfaceId::DEFAULT }) },
                9..11 => loco.position = at(loco.position.to_f64().x, y),
                // A fall begins, and ends in the water.
                11..14 => {
                    let falls = loco.vertical_speed < 0.0 && loco.position.to_f64().y > 0.0;
                    loco.position = at(loco.position.to_f64().x, if falls { -0.1 } else { 0.3 });
                    loco.vertical_speed = -15.0;
                }
                14.. => loco.vertical_speed = -fall,
                _ => {}
            };
            if (led || world.get::<Mover>(e).is_none())
                && let Some(mut b) = world.get_mut::<ActionBody>(e)
            {
                change(&mut b.loco);
                continue;
            }
            change(&mut world.get_mut::<Mover>(e).unwrap().loco);
        }
        let now = &seas()[usize::from(roll(200) < 100 && n % 50 > 25)];
        app.insert_resource(ActiveWorldspace(Some(now.clone())));
        app.world_mut().resource_mut::<Water>().world.step(f64::from(n) / HZ);
        // The rule of old, over the same sea.
        let was = std::mem::take(&mut dry);
        let same = *now == place;
        place = now.clone();
        let mut want = Vec::new();
        for &e in &people {
            let world = app.world();
            let (loco, params) = match (world.get::<ActionBody>(e), world.get::<Mover>(e)) {
                (Some(b), _) => (&b.loco, &b.params),
                (None, Some(m)) if world.get::<Dormant>(e).is_none() => (&m.loco, &m.params),
                _ => continue,
            };
            if matches!(loco.mode, MoverMode::Fly { .. }) {
                continue;
            }
            let feet = loco.position;
            let surface = world.resource::<Water>().world.sample(now, feet).filter(|s| loco.water_floor.is_none() && s.height > feet.to_f64().y);
            let Some(surface) = surface else {
                dry.insert(e, (feet, falling(loco)));
                continue;
            };
            let Some(&(from, fall)) = was.get(&e).filter(|(_, fall)| same && *fall > 0.0) else { continue };
            if -from.delta_f32(feet).y > 2.0 * (fall + params.gravity * dt) * dt {
                continue;
            }
            if let Some((_, size)) = WaterFx::of(&db).unwrap().splash(fall_energy_j(person_mass(params), fall.min(fall + surface.velocity.y))) {
                want.push((size, WorldPos::from_f64(feet.to_f64().with_y(surface.height))));
            }
        }
        app.update();
        let mut got = std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0);
        let order = |a: &(f32, WorldPos), b: &(f32, WorldPos)| a.1.to_f64().x.total_cmp(&b.1.to_f64().x);
        got.sort_by(order);
        want.sort_by(order);
        assert_eq!(got, want, "tick {n}");
        total += got.len();
    }
    println!("{total} splashes");
    assert!(total > 30, "the scenario reaches the rule: {total}");
}
