//! A made-up world with made-up animals, headless.

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy_math::{DVec2, DVec3};
use sf_coords::WorldPos;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_wildlife::place::Spot;
use sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins;
use sf_world_bevy::to_grid;

use super::*;

const FILE: &str = r#"
format = 1

[[kind]]
name = "puffback"
mind = "grazer"
tags = ["small"]
fears = ["person"]
herds_per_km2 = 60.0
herd = [3, 5]
awake = [0.0, 0.0]
walk_mps = 1.0
run_mps = 7.0
notice_m = 15.0
safe_m = 30.0
roam_m = 20.0
leash_m = 60.0
spread_m = 4.0
thirst_h = 5.0
climb_deg = 40.0
look = { height_m = 0.8, length_m = 1.2, color = [0.5, 0.4, 0.3] }
"#;

struct Plain;

impl Land for Plain {
    fn height(&self, _: DVec2) -> Option<f64> {
        Some(2.0)
    }
    fn wet(&self, _: DVec2) -> bool {
        false
    }
}

impl Habitat for Plain {
    fn spot(&self, _: DVec2) -> Option<Spot> {
        Some(Spot::default())
    }
}

fn wildlife(by_hand: &str, wild: bool) -> Wildlife {
    Wildlife {
        worldspace: WorldspaceId::new("made-up"),
        file: Arc::new(WildlifeFile::parse(&format!("{FILE}{by_hand}")).unwrap()),
        minds: Arc::new(Minds::shipped().unwrap()),
        land: Arc::new(Plain),
        wild: wild.then(|| (7, Arc::new(Plain) as Arc<dyn Habitat + Send + Sync>)),
        day_ms: level::day_ms(24.0),
    }
}

const ONE_HERD: &str = "[[herd]]\nkind = \"puffback\"\nat = [0.0, -40.0]\ncount = 4\n";

/// The world, switched on, with somebody at its middle.
fn app(w: Wildlife) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, BigSpaceMinimalPlugins, TunablesPlugin, WildlifePlugin)).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    let entry = WorldspaceRegistry::ensure_in(app.world_mut(), &w.worldspace);
    let person = app.world_mut().spawn((FloatingOrigin, to_grid(WorldPos::from_f64(DVec3::ZERO)), ChildOf(entry.root))).id();
    app.insert_resource(w);
    set(&mut app, "wildlife.enabled", "true");
    (app, person)
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    run(app, 1.0);
}

fn run(app: &mut App, seconds: f32) {
    let ticks = Duration::from_secs_f32(seconds).as_millis().div_ceil(50);
    for _ in 0..ticks {
        app.update();
    }
}

fn go(app: &mut App, who: Entity, x: f64, z: f64) {
    app.world_mut().entity_mut(who).insert(to_grid(WorldPos::from_f64(DVec3::new(x, 0.0, z))));
}

/// Where each animal stands.
fn animals(app: &mut App) -> Vec<DVec3> {
    let all: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<WildAnimal>>().iter(app.world()).collect();
    all.into_iter().map(|e| app.world_mut().run_system_cached_with(|In(e): In<Entity>, at: WorldPosOf| at.get(e), e).unwrap().unwrap().to_f64()).collect()
}

fn nearest(app: &mut App) -> f64 {
    animals(app).iter().map(|p| p.x.hypot(p.z)).fold(f64::INFINITY, f64::min)
}

#[test]
fn a_herd_stands_on_the_ground_walks_and_flees_from_whom_it_fears() {
    let (mut app, person) = app(wildlife(ONE_HERD, false));
    let first = animals(&mut app);
    assert_eq!(first.len(), 4);
    assert!(first.iter().all(|p| (p.y - 2.0).abs() < 1e-3), "on the ground: {first:?}");
    run(&mut app, 30.0);
    assert_ne!(animals(&mut app), first, "they walk about");
    assert_eq!(app.world().resource::<WildlifeStats>().fleeing, 0, "nobody is marked yet");

    app.world_mut().entity_mut(person).insert(Noticed(vec!["person".to_owned()]));
    let middle = animals(&mut app).iter().sum::<DVec3>() / 4.0;
    go(&mut app, person, middle.x + 8.0, middle.z);
    run(&mut app, 1.0);
    assert_eq!(app.world().resource::<WildlifeStats>().fleeing, 1);
    run(&mut app, 8.0);
    let far = animals(&mut app).iter().map(|p| (p.x - middle.x - 8.0).hypot(p.z - middle.z)).fold(f64::INFINITY, f64::min);
    assert!(far > 20.0, "they ran: {far}");
}

#[test]
fn far_herds_are_gone_and_the_same_ones_are_there_on_return() {
    let (mut app, person) = app(wildlife("", true));
    let homes = |app: &App| app.world().resource::<Herds>().living.values().map(|l| l.herd.home.clone()).collect::<Vec<_>>();
    let here = homes(&app);
    assert!(!here.is_empty());
    assert!(here.iter().all(|h| h.at.length() <= 250.0), "{here:?}");
    go(&mut app, person, 5000.0, 0.0);
    run(&mut app, 1.0);
    let there = homes(&app);
    assert!(!there.is_empty() && there.iter().all(|h| !here.contains(h)), "others live there");
    assert_eq!(animals(&mut app).len(), there.iter().map(|h| h.count as usize).sum::<usize>(), "the far ones have no body");
    go(&mut app, person, 0.0, 0.0);
    run(&mut app, 1.0);
    assert_eq!(homes(&app), here);
}

#[test]
fn off_nothing_stands_and_a_cap_keeps_the_nearest_herds_whole() {
    let (mut app, _) = app(wildlife("", true));
    let all = animals(&mut app).len();
    let near = nearest(&mut app);
    set(&mut app, "wildlife.enabled", "false");
    assert_eq!((animals(&mut app).len(), *app.world().resource::<WildlifeStats>()), (0, WildlifeStats::default()));
    set(&mut app, "wildlife.max_animals", "6");
    set(&mut app, "wildlife.enabled", "true");
    let some = animals(&mut app).len();
    assert!((3..=6).contains(&some) && some < all, "{some} of {all}");
    assert!((nearest(&mut app) - near).abs() < 10.0, "the nearest herd is among them");
}

#[test]
fn a_world_that_is_left_takes_its_animals_along() {
    let (mut app, _) = app(wildlife(ONE_HERD, false));
    app.world_mut().remove_resource::<Wildlife>();
    run(&mut app, 1.0);
    assert!(animals(&mut app).is_empty());
    app.insert_resource(wildlife(ONE_HERD, false));
    run(&mut app, 1.0);
    let all: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<WildAnimal>>().iter(app.world()).collect();
    assert_eq!(all.len(), 4);
    for e in all {
        app.world_mut().despawn(e);
    }
    run(&mut app, 1.0);
    assert_eq!(animals(&mut app).len(), 4, "despawned from outside, they come anew");
}

#[test]
fn legs_swing_while_it_walks_and_hang_when_it_stands() {
    let (mut app, person) = app(wildlife(ONE_HERD, false));
    app.world_mut().entity_mut(person).insert(Noticed(vec!["person".to_owned()]));
    let swing = |app: &mut App| {
        app.world_mut().query::<(&Name, &Transform)>().iter(app.world()).filter(|(n, _)| n.as_str() == "hip").map(|(_, t)| t.rotation.to_euler(EulerRot::XYZ).0.abs()).fold(0.0, f32::max)
    };
    let middle = animals(&mut app).iter().sum::<DVec3>() / 4.0;
    go(&mut app, person, middle.x + 8.0, middle.z);
    let mut most = 0.0_f32;
    for _ in 0..40 {
        app.update();
        most = most.max(swing(&mut app));
    }
    assert!(most > 0.2, "{most}");
    assert!(most <= 28.1_f32.to_radians());
    set(&mut app, "wildlife.swing_deg", "0");
    run(&mut app, 0.1);
    assert!(swing(&mut app) < 1e-4, "the tunable is read");
}
