//! CLO-1 is reachable (scene `level-cloth-lab`): the real level and the shipped kinds, with the game's own cloth plugin. No window, no
//! renderer, no install.

use bevy::time::TimeUpdateStrategy;
use mw_fx_bevy::GameClothPlugin;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{KitActions, ScenekitPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_weather_bevy::{WeatherOverrides, WindPin};
use sf_wind_bevy::sf_wind::Wind;
use sf_wind_bevy::{WindField, WindPlugin};
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;
use sf_world_bevy::big_space::prelude::FloatingOrigin;

use sf_cloth_bevy::{ClothPusher, NearCloths};
use sf_level::{LevelMover, LevelWind, MoverShape, Points};
use sf_physics::CharacterShape;
use sf_physics_bevy::CharacterCapsule;

use super::*;

const LEVEL: &str = "cloth-lab";

fn level() -> Level {
    crate::level::find(LEVEL).expect("the level loads").1
}

/// The level's cloths, shelters and wind under the game's cloth, switched on; the first camera is the origin.
fn show(level: &Level) -> App {
    show_from(level, 0)
}

/// So, from a camera of the level.
fn show_from(level: &Level, camera: usize) -> App {
    let ws = crate::level::worldspace(LEVEL);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), BigSpaceMinimalPlugins, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(16)))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<Shader>()
        .init_asset::<StandardMaterial>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<WeatherOverrides>()
        .add_plugins((WindPlugin::default(), GameClothPlugin(None), sf_cloth_push_bevy::ClothPushPlugin));
    add(&mut app, level, &ws);
    crate::level::wind::add(&mut app, level, &ws);
    crate::level::movers::add(&mut app, level, &ws);
    app.update();
    let entry = WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    // It sees the level's world, as the game's does.
    let sees = bevy::camera::visibility::RenderLayers::layer(entry.layer);
    app.world_mut().spawn((FloatingOrigin, Camera3d::default(), sees, to_grid(WorldPos::from_f64(level.cameras[camera].eye.as_dvec3())), ChildOf(entry.root)));
    app.world_mut().write_message(SetTunable::new("cloth.enabled", "true", SetBy::Console));
    // As the weather does each frame (`sf_weather_bevy`'s `apply_wind`).
    let blows = app.world().resource::<WeatherOverrides>().wind.over(Wind::default());
    app.world_mut().resource_mut::<WindField>().state.wind = blows;
    for _ in 0..3 {
        app.update();
    }
    app
}

fn hanging(app: &mut App) -> usize {
    app.world_mut().query::<&Hung>().iter(app.world()).filter(|h| h.drawn()).count()
}

/// Each line of the file hangs, in the first camera's picture; one more line is one more cloth.
#[test]
fn every_cloth_of_the_level_hangs() {
    let mut level = level();
    let mut app = show(&level);
    assert!(level.cloths.len() >= 6);
    assert_eq!(hanging(&mut app), level.cloths.len());
    let camera = &level.cameras[0];
    let view = Transform::from_translation(camera.eye).looking_at(camera.target, Vec3::Y).compute_affine().inverse();
    for c in &level.cloths {
        // 70 degrees high, 16:9 (`exterior::setup`).
        let seen = view.transform_point3(c.at);
        let high = 35.0_f32.to_radians().tan();
        assert!(seen.z < 0.0 && (seen.y / seen.z).abs() < high && (seen.x / seen.z).abs() < high * 16.0 / 9.0, "{:?} is out of the picture: {seen}", c.name);
    }
    level.cloths.push(LevelCloth { name: None, scale: 2.0, ..level.cloths[0].clone() });
    assert_eq!(hanging(&mut show(&level)), level.cloths.len());
}

/// The same flag twice: in the open it has the level's wind, in the corner next to none.
#[test]
fn the_shelter_calms_its_flag() {
    let level = level();
    let mut app = show(&level);
    let (own, kind) = (level.wind.expect("the level's wind"), level.cloths[0].kind.clone());
    let blows = app.world().resource::<WindField>().state.wind;
    assert!((blows.velocity - own.speed * LevelWind::way(own.toward)).length() < 1e-4, "{blows:?}");
    let world = app.world_mut();
    let mut flags: Vec<(usize, Vec3)> = world.query::<(&Line, &GlobalTransform, &Cloth)>().iter(world).filter(|(.., c)| c.kind == RecordId::new(&kind)).map(|(l, at, _)| (l.0, at.translation())).collect();
    flags.sort_unstable_by_key(|f| f.0);
    let field = world.resource::<WindField>();
    let speeds: Vec<f32> = flags.iter().map(|(_, at)| field.sample(*at - Vec3::Y * 0.5, 4.0).length()).collect();
    println!("flags in {speeds:?} m/s");
    assert!(speeds.len() == 2 && speeds[1] < 0.3 * speeds[0], "{speeds:?}");
}

/// The scene switches cloth on, the game has it off, and every row of the panel is bound and moves the wind.
#[test]
fn the_scene_turns_cloth_on_and_the_panel_binds() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-cloth-lab\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("level: \"cloth-lab\"") && scene.contains("\"cloth.enabled=true\"") && scene.contains("\"CLO-1\""));
    assert!(!sf_cloth_bevy::sf_cloth::ENABLED.default_value(), "off in the game");
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = show(&level());
    app.add_plugins(ScenekitPlugin);
    crate::level::kit::add(&mut app, Some(LEVEL));
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let actions = app.world().resource::<KitActions>();
    kit.check_bindings(|t| catalog.id(t).is_some(), |a| actions.has(a)).expect("every row is bound");
    kit.check_options(|o| actions.has_options(o)).expect("every list is there");
    assert!(kit.quick_keys().is_empty());
    let pinned = |app: &App| app.world().resource::<WeatherOverrides>().wind;
    let own = pinned(&app);
    for (row, value) in [("speed", 12.0), ("gusts", 0.0), ("toward", 90.0)] {
        sf_scenekit_bevy::press(app.world_mut(), row, Some(KitValue::Float(value))).expect(row);
    }
    let WindPin { speed_mps, toward, gustiness } = pinned(&app);
    assert_eq!((speed_mps, gustiness), (Some(12.0), Some(0.0)));
    assert!((toward.unwrap() - Vec2::NEG_X).length() < 1e-6);
    sf_scenekit_bevy::press(app.world_mut(), "own", None).expect("own");
    assert_eq!(pinned(&app), own);
}

/// On the day `view` opens on (`--day`'s default) the scene's sun is low and stands behind the row for who looks from the east.
#[test]
fn the_sun_stands_low_behind_the_cloth() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-cloth-lab\"").expect("the scene")..];
    let hour: f64 = scene[scene.find("hour: ").expect("its hour") + 6..].split(',').next().unwrap().parse().expect("a number");
    let sky = sf_sky_bevy::sf_sky::SkySettings::default();
    let sun = sky.evaluate(&sf_sky_bevy::sf_sky::SkyClock::at(172.0, hour, &sky.calendar), &sf_sky_bevy::sf_sky::Weather::default()).sun.direction;
    println!("the sun is at {sun}");
    assert!(sun.x < -0.8 && (0.1..0.35).contains(&sun.y), "{sun}");
}

/// CLO-3 is reachable: the scene has the lights behind the cloth on, the game off, and three cameras look through a cloth, as the wind has it,
/// straight at the sun, with no post in the way.
#[test]
fn three_cameras_look_through_the_cloth_at_the_sun() {
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = &scenes[scenes.find("name: \"level-cloth-lab\"").expect("the scene")..];
    let scene = &scene[..scene.find("\n        ),").expect("its end")];
    assert!(scene.contains("\"cloth.through.enabled=true\"") && scene.contains("\"CLO-3\""));
    assert!(!sf_cloth_bevy::sf_cloth::THROUGH.default_value(), "off in the game");
    let sky = sf_sky_bevy::sf_sky::SkySettings::default();
    let sun = sky.evaluate(&sf_sky_bevy::sf_sky::SkyClock::at(172.0, 18.5, &sky.calendar), &sf_sky_bevy::sf_sky::Weather::default()).sun.direction;
    let level = level();
    for name in ["flag", "banner", "sail"] {
        let c = level.cameras.iter().find(|c| c.name == format!("sun behind the {name}")).expect("the camera");
        let off = (c.target - c.eye).normalize().angle_between(sun).to_degrees();
        println!("{name}: {off:.2} degrees beside the sun");
        assert!(off < 3.0, "{name}: {off}");
        // From the eye to the sun there is no post, bar or wall.
        for step in 1..=400_u16 {
            let at = c.eye + sun * (f32::from(step) * 0.05);
            for o in level.objects.iter().filter(|o| !matches!(o.shape, sf_level::Shape::Ground { .. })) {
                let (width, length) = o.shape.footprint();
                let half = 0.5 * Vec3::new(width, o.shape.height(), length);
                let from = o.rotation().inverse() * (at - o.at) - Vec3::Y * half.y;
                assert!((from.abs() - half).max_element() > 0.0, "{name}: {:?} at {} stands before the sun", o.name, o.at);
            }
        }
        // The sail is stretched: the line meets its sheet. The other two swing, and near the camera they are simulated.
        if name == "sail" {
            let cloth = level.cloths.iter().find(|c| c.name.as_deref() == Some(name)).expect(name);
            let at = c.eye + sun * ((cloth.at.x - c.eye.x) / sun.x);
            assert!((cloth.at.z - 3.5..cloth.at.z).contains(&at.z) && (cloth.at.y - 3.0..cloth.at.y).contains(&at.y), "past the sail: {at}");
            continue;
        }
        let mut app = settled(&level, &c.name);
        let hung = find_cloth(&mut app, name);
        let mut frames = 0;
        for _ in 0..600 {
            app.update();
            let (cloth, across) = points(&app, hung);
            frames += usize::from((0..cloth.len() - across).filter(|i| (i + 1) % across != 0).any(|i| {
                let square = [i, i + 1, i + across, i + across + 1].map(|k| cloth[k]);
                [[square[0], square[1], square[2]], [square[1], square[3], square[2]]].into_iter().any(|t| through(c.eye, c.eye + sun * 20.0, t))
            }));
        }
        println!("{name}: before the sun in {frames} frames of 600");
        assert!(frames > 200, "{name}: {frames}");
    }
}

fn find_cloth(app: &mut App, name: &str) -> (Entity, Vec3) {
    let world = app.world_mut();
    let i = world.resource::<Cloths>().0.iter().position(|c| c.name.as_deref() == Some(name)).expect(name);
    let (entity, _) = world.query::<(Entity, &Line)>().iter(world).find(|(_, l)| l.0 == i).expect("it hangs");
    (entity, world.resource::<Cloths>().0[i].at)
}

/// The points of a near cloth in the level, row by row, and how many are across.
fn points(app: &App, (cloth, corner): (Entity, Vec3)) -> (Vec<Vec3>, usize) {
    let (sim, weight) = app.world().resource::<NearCloths>().of(cloth).expect("it is near");
    assert!(weight > 0.99, "drawn as it is simulated: {weight}");
    (sim.positions().iter().map(|p| *p + corner).collect(), sim.points()[0])
}

/// Whether the way from `a` to `b` goes through the triangle.
fn through(a: Vec3, b: Vec3, corners: [Vec3; 3]) -> bool {
    let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    let (from, to) = (normal.dot(a - corners[0]), normal.dot(b - corners[0]));
    if from * to > 0.0 || (from - to).abs() < 1e-12 {
        return false;
    }
    let at = a.lerp(b, from / (from - to));
    (0..3).all(|k| (corners[(k + 1) % 3] - corners[k]).cross(at - corners[k]).dot(normal) >= 0.0)
}

/// Whether the line from tip to tip of what goes from `a` to `b` meets the cloth.
fn meets(mover: &LevelMover, a: Vec3, b: Vec3, (cloth, across): &(Vec<Vec3>, usize)) -> bool {
    let tip = mover.ends()[1] + mover.radius() * mover.ends()[1].normalize_or_zero();
    let [low, high] = [-tip, tip];
    (0..=16_u8).map(|k| low.lerp(high, f32::from(k) / 16.0)).any(|on| {
        (0..cloth.len() - across).filter(|i| (i + 1) % across != 0).any(|i| {
            let square = [i, i + 1, i + across, i + across + 1].map(|k| cloth[k]);
            [[square[0], square[1], square[2]], [square[1], square[3], square[2]]].into_iter().any(|t| through(a + on, b + on, t))
        })
    })
}

/// The level from its camera `name`, with the panel, once its cloths have swung for 20 s. The 10 s after that have no strong gust: in one
/// the banner may fly over the head of who walks through.
fn settled(level: &Level, camera: &str) -> App {
    let mut app = show_from(level, level.cameras.iter().position(|c| c.name == camera).expect("the camera"));
    app.add_plugins(ScenekitPlugin);
    crate::level::kit::add(&mut app, Some(LEVEL));
    for _ in 0..1250 {
        app.update();
    }
    app
}

const FRAME_S: f32 = 0.016;

/// Every mover of the file is a button of the panel, and pressed it goes through a cloth and moves it; nothing is left of it at the end.
/// Through the banner go a thrown ball, a thin shaft as fast as an arrow and someone who walks.
#[test]
fn the_panel_sends_each_mover_through_the_cloth() {
    let level = level();
    let shot = |name: &str, camera: &str, line: usize| {
        let mover = &level.movers[line];
        let (mut app, mut calm) = (settled(&level, camera), settled(&level, camera));
        let there = |app: &mut App| app.world_mut().query::<&ClothPusher>().iter(app.world()).count();
        let (cloth, still) = (find_cloth(&mut app, name), find_cloth(&mut calm, name));
        let (rests, _) = points(&calm, still);
        let (low, high) = rests.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
        let said = sf_scenekit_bevy::press(app.world_mut(), "send", Some(KitValue::Index(line))).expect("the row");
        assert!(said.contains(&mover.name) && !said.contains("no cloth"), "{said}");
        assert_eq!(there(&mut app), 1);
        let (mut met, mut farthest, mut frames) = (0, 0.0_f32, 0_u16);
        while there(&mut app) > 0 {
            let before = points(&calm, still);
            app.update();
            calm.update();
            let age = FRAME_S * f32::from(frames);
            met += usize::from(meets(mover, mover.at((age - FRAME_S).max(0.0)), mover.at(age), &before));
            let (pushed, calm) = (points(&app, cloth).0, points(&calm, still).0);
            farthest = pushed.iter().zip(&calm).map(|(a, b)| a.distance(*b)).fold(farthest, f32::max);
            frames += 1;
            assert!(f32::from(frames) * FRAME_S < mover.seconds() + 0.1, "{} stays", mover.name);
        }
        println!("{name} hangs from {low:.2} to {high:.2}; {}: meets it in {met} frames of {frames}, moves it {farthest:.3} m", mover.name);
        let names: Vec<String> = app.world_mut().query::<&Name>().iter(app.world()).map(|n| n.as_str().to_owned()).filter(|n| n.starts_with("mover")).collect();
        assert!(names.is_empty(), "left behind: {names:?}");
        (met, farthest)
    };
    let mut kinds = [false; 3];
    for (line, mover) in level.movers.iter().enumerate() {
        let (name, camera) = if mover.name.contains("flag") { ("flag", "flag") } else { ("banner", "banner") };
        let (met, farthest) = shot(name, camera, line);
        assert!(met > 0, "{} misses the {name}", mover.name);
        assert!(farthest > 0.02, "{} moves the {name} by {farthest} m only", mover.name);
        if name == "banner" {
            kinds[0] |= matches!(mover.shape, MoverShape::Ball { .. });
            kinds[1] |= matches!(mover.shape, MoverShape::Capsule { radius, points: Points::Along, .. } if radius <= 0.01) && mover.speed >= 50.0;
            kinds[2] |= matches!(mover.shape, MoverShape::Capsule { length, points: Points::Upright, .. } if (1.5..2.1).contains(&length)) && mover.speed < 2.5;
        }
    }
    assert_eq!(kinds, [true; 3], "a ball, an arrow and a walker through the banner");
}

/// They touch nothing solid on their way: no post, no bar, not the floor.
#[test]
fn the_movers_ways_are_clear() {
    let level = level();
    for mover in &level.movers {
        let steps = (mover.from.distance(mover.to) / 0.02).ceil();
        let mut t = 0.0;
        while t <= steps {
            let at = mover.from.lerp(mover.to, t / steps);
            t += 1.0;
            for on in (0..=16_u8).map(|k| at + mover.ends()[0].lerp(mover.ends()[1], f32::from(k) / 16.0)) {
                assert!(on.y - mover.radius() >= -1e-4, "{} is in the floor", mover.name);
                for o in level.objects.iter().filter(|o| !matches!(o.shape, sf_level::Shape::Ground { .. })) {
                    let (width, length) = o.shape.footprint();
                    let half = 0.5 * Vec3::new(width, o.shape.height(), length);
                    let from = o.rotation().inverse() * (on - o.at) - Vec3::Y * half.y;
                    let away = (from.abs() - half).max(Vec3::ZERO).length();
                    assert!(away > mover.radius() + 0.02, "{} at {on} is {away} m from {:?} at {}", mover.name, o.name, o.at);
                }
            }
        }
    }
}

/// Several fly at once, the same one too, and one more line in the file is one more button without anything else.
#[test]
fn movers_fly_together_and_one_more_line_is_one_more_button() {
    let mut level = level();
    level.movers.push(LevelMover { name: "one more".to_owned(), ..level.movers[0].clone() });
    let mut app = show(&level);
    app.add_plugins(ScenekitPlugin);
    crate::level::kit::add(&mut app, Some(LEVEL));
    let kit: Kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let row = sf_scenekit_bevy::resolved(app.world(), kit.row("send").expect("the row"));
    let sf_scenekit_bevy::sf_scenekit::Row::Choice { options, .. } = row else { panic!("a choice") };
    assert_eq!(options, level.movers.iter().map(|m| m.name.clone()).collect::<Vec<_>>());
    let last = options.len() - 1;
    for line in [last, last, 0] {
        sf_scenekit_bevy::press(app.world_mut(), "send", Some(KitValue::Index(line))).expect("sent");
        app.update();
    }
    let world = app.world_mut();
    assert_eq!(world.query::<&ClothPusher>().iter(world).count(), 3);
    // From the overview no cloth swings by itself: the panel says so instead of a silent miss.
    let said = sf_scenekit_bevy::press(world, "send", Some(KitValue::Index(0))).expect("sent");
    assert!(said.contains("no cloth"), "{said}");
    assert!(sf_scenekit_bevy::press(world, "send", Some(KitValue::Index(99))).is_ok_and(|s| s.starts_with("nothing")));
}

/// A body with a capsule in the physics, as the player's, pushes the banner it walks through; without its capsule (no-clip) it does not.
#[test]
fn a_body_with_a_capsule_pushes_the_banner() {
    let level = level();
    let feet = |i: u16| Vec3::new(-2.0 + 0.024 * f32::from(i), 0.0, 6.5);
    let walk = |solid: bool| {
        let mut app = settled(&level, "banner");
        let root = app.world().resource::<WorldspaceRegistry>().get(&crate::level::worldspace(LEVEL)).expect("the world").root;
        let capsule = CharacterCapsule {
            feet: WorldPos::from_f64(feet(0).as_dvec3()),
            lead: Vec3::ZERO,
            shape: CharacterShape { radius: 0.3, height: 1.8 },
            intent: Vec3::ZERO,
        };
        let body = app.world_mut().spawn((to_grid(capsule.feet), capsule, ChildOf(root))).id();
        app.update();
        let pusher = *app.world().get::<ClothPusher>(body).expect("it pushes");
        assert!((pusher.ends[0].y - 0.3).abs() < 1e-6 && (pusher.ends[1].y - 1.5).abs() < 1e-6 && (pusher.radius - 0.3).abs() < 1e-6);
        if !solid {
            app.world_mut().entity_mut(body).remove::<CharacterCapsule>();
        }
        for i in 0..125 {
            app.world_mut().get_mut::<Transform>(body).unwrap().translation = feet(i);
            app.update();
        }
        assert_eq!(app.world().get::<ClothPusher>(body).is_some(), solid);
        let banner = find_cloth(&mut app, "banner");
        points(&app, banner).0
    };
    let (pushed, free) = (walk(true), walk(false));
    let farthest = pushed.iter().zip(&free).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
    println!("a body moves the banner {farthest:.3} m");
    assert!(farthest > 0.05, "{farthest}");
}
