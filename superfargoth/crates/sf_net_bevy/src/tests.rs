//! Two games in one process over 127.0.0.1.

use std::net::Ipv4Addr;
use std::time::Duration;

use bevy_math::{Vec2, Vec3};
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use sf_action::{ActionState, BASE_RULES, CharacterId, CharacterParams, Command, RuleKey, RuleSet, SlotInfo, SlotTable};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, SfActionPlugin};
use sf_controller::{GroundHit, GroundProbe, HeightSurface, Locomotion, MoverMode, MoverParams, ProbeQuery, TerrainProbe};
use sf_coords::WorldPos;
use sf_net::{Difference, Module, StageName};
use sf_tunables_bevy::SetBy;

use super::*;

/// Flat ground at y = 0.
struct Plane;

impl HeightSurface for Plane {
    fn height(&self, _p: WorldPos) -> Option<f32> {
        Some(0.0)
    }
    fn normal(&self, _p: WorldPos) -> Option<Vec3> {
        Some(Vec3::Y)
    }
    fn raycast(&self, origin: WorldPos, dir: Vec3, max: f32) -> Option<(f32, Vec3)> {
        let t = -WorldPos::ORIGIN.delta_f32(origin).y / dir.y;
        (dir.y.abs() > 1e-6 && (0.0..=max).contains(&t)).then_some((t, Vec3::Y))
    }
}

#[derive(Resource)]
struct Flat(TerrainProbe<Plane>);

impl GroundProbe for Flat {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        self.0.probe(queries, out);
    }
}

/// Where this machine's player pushes the stick.
#[derive(Resource, Default)]
struct Stick(Vec2);

#[derive(Resource, Default)]
struct Heard(Vec<Happened>);

fn character(id: u64, at: Place) -> impl Bundle {
    (
        ActionCharacter::new(CharacterId(id), ActionState::new(RuleKey::of("loco")), CharacterParams::default()),
        ActionBody::new(Locomotion::new(at.feet, at.yaw), MoverParams::default(), WorldPos::ORIGIN),
        Transform::default(),
    )
}

fn at(x: f32, z: f32) -> Place {
    Place { feet: WorldPos::ORIGIN.offset(Vec3::new(x, 0.0, z)), yaw: 0.0 }
}

fn app() -> App {
    let slots = ["loco.move", "air.fall"].into_iter().fold(SlotTable::new(), |t, s| t.with(s, SlotInfo::looping()));
    let mut app = App::new();
    app.add_plugins((TimePlugin, SfActionPlugin::<Flat>::default(), NetPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Flat(TerrainProbe(Plane)))
        .insert_resource(ActionRules { rules: RuleSet::from_ron(&BASE_RULES).expect("base rules"), slots: Box::new(slots) })
        .init_resource::<Stick>()
        .init_resource::<Heard>()
        .add_systems(FixedUpdate, (|stick: Res<Stick>, mut own: Query<&mut ActionCharacter, With<OwnBody>>| {
            for mut c in &mut own {
                c.command = Command { stick: stick.0, ..Command::default() };
            }
        }).in_set(ActionSystems::Command))
        .add_systems(Last, |mut news: MessageReader<Happened>, mut heard: ResMut<Heard>| heard.0.extend(news.read().cloned()));
    app.add_observer(|add: On<Add<Arrival>>, arrivals: Query<(&Arrival, &Person)>, mut commands: Commands| {
        let (arrival, person) = arrivals.get(add.entity).unwrap();
        commands.entity(add.entity).insert(character(100 + u64::from(person.player.index()), arrival.0));
    });
    app.world_mut().spawn((character(1, at(0.0, 0.0)), OwnBody));
    app
}

fn stage(hash: u64) -> Stage {
    Stage { build: "1".into(), content: vec![Module { name: "base".into(), version: "1".into(), hash }], level: StageName { name: "flat".into(), hash: 1 } }
}

fn hello(name: &str, key: u128, hash: u64) -> Hello {
    Hello { stage: stage(hash), name: name.into(), key: PlayerKey(key) }
}

fn hosting() -> (App, SocketAddr) {
    let mut app = app();
    let config = HostConfig { port: 0, name: "Ann".into(), key: PlayerKey(1), stage: stage(7), starts: vec![at(0.0, 0.0), at(4.0, 0.0)], near: None };
    let port = host(app.world_mut(), config).expect("a free port");
    (app, (Ipv4Addr::LOCALHOST, port).into())
}

fn run(apps: &mut [&mut App], frames: usize) {
    for _ in 0..frames {
        for app in &mut *apps {
            app.update();
        }
    }
}

fn own(app: &mut App) -> Vec3 {
    let mut q = app.world_mut().query_filtered::<&ActionBody, With<OwnBody>>();
    WorldPos::ORIGIN.delta_f32(q.single(app.world()).unwrap().loco.position)
}

/// Everybody else, by name, where they are drawn.
fn others(app: &mut App) -> Vec<(String, Vec3)> {
    let mut q = app.world_mut().query::<(&Person, &Transform)>();
    q.iter(app.world()).map(|(p, t)| (p.name.clone(), t.translation)).collect()
}

fn heard(app: &mut App) -> Vec<Happened> {
    std::mem::take(&mut app.world_mut().resource_mut::<Heard>().0)
}

fn session(app: &App) -> Session {
    *app.world().resource::<Session>()
}

#[test]
fn both_walk_see_each_other_and_who_comes_back_is_where_they_were() {
    let (mut ann, address) = hosting();
    let mut ben = app();
    join(ben.world_mut(), address, hello("Ben", 2, 7)).unwrap();
    assert_eq!(session(&ben), Session::Joining);
    run(&mut [&mut ann, &mut ben], 60);
    let two = PlayerId::new(1).unwrap();
    assert_eq!((session(&ann), session(&ben)), (Session::Hosting, Session::Joined(two)));
    assert_eq!((heard(&mut ann), heard(&mut ben)), (vec![Happened::Came { name: "Ben".into() }], vec![Happened::Joined]));
    assert!(own(&mut ben).distance(Vec3::new(4.0, 0.0, 0.0)) < 0.01, "{}", own(&mut ben));

    // Ann goes one way, Ben another; each sees the other go, without a leap.
    ann.world_mut().resource_mut::<Stick>().0 = Vec2::NEG_Y;
    ben.world_mut().resource_mut::<Stick>().0 = Vec2::Y;
    let mut last = [others(&mut ann)[0].1, others(&mut ben)[0].1];
    let mut most = 0.0_f32;
    for _ in 0..180 {
        run(&mut [&mut ann, &mut ben], 1);
        let now = [others(&mut ann)[0].1, others(&mut ben)[0].1];
        most = most.max(now[0].distance(last[0])).max(now[1].distance(last[1]));
        last = now;
    }
    for app in [&mut ann, &mut ben] {
        app.world_mut().resource_mut::<Stick>().0 = Vec2::ZERO;
    }
    run(&mut [&mut ann, &mut ben], 120);
    let (a, b) = (own(&mut ann), own(&mut ben));
    assert!(a.z < -5.0 && b.z > 5.0 && a.distance(b) > 10.0, "{a} {b}");
    assert!(most < 0.2, "drawn {most} m in one frame");
    assert_eq!((others(&mut ann)[0].0.as_str(), others(&mut ben)[0].0.as_str()), ("Ben", "Ann"));
    assert!(others(&mut ann)[0].1.distance(b) < 0.12, "Ann sees Ben at {}, he is at {b}", others(&mut ann)[0].1);
    assert!(others(&mut ben)[0].1.distance(a) < 0.02, "Ben sees Ann at {}, she is at {a}", others(&mut ben)[0].1);

    leave(ben.world_mut());
    run(&mut [&mut ann, &mut ben], 5);
    assert_eq!((session(&ann), session(&ben)), (Session::Hosting, Session::Alone));
    assert_eq!(heard(&mut ann), [Happened::Left { name: "Ben".into() }]);
    assert!(others(&mut ann).is_empty() && others(&mut ben).is_empty());

    // Another process of the same player's.
    let mut ben = app();
    join(ben.world_mut(), address, hello("Ben", 2, 7)).unwrap();
    run(&mut [&mut ann, &mut ben], 60);
    assert_eq!(heard(&mut ann), [Happened::Came { name: "Ben".into() }]);
    let back = own(&mut ben);
    assert!(back.distance(b) < 0.12, "back at {back}, was at {b}");

    // The host closes: the guest hears it, and stays where it is, alone.
    heard(&mut ben);
    ann.world_mut().write_message(AppExit::Success);
    run(&mut [&mut ann, &mut ben], 5);
    assert_eq!((session(&ann), session(&ben)), (Session::Alone, Session::Alone));
    assert_eq!(heard(&mut ben), [Happened::Ended]);
}

#[test]
fn a_guest_is_told_who_swims_and_who_does_not_any_more() {
    let (mut ann, address) = hosting();
    let mut ben = app();
    join(ben.world_mut(), address, hello("Ben", 2, 7)).unwrap();
    run(&mut [&mut ann, &mut ben], 60);
    for (mode, swims) in [(MoverMode::Swim { surface: 1.5 }, true), (MoverMode::Ground, false)] {
        let world = ann.world_mut();
        world.query_filtered::<&mut ActionBody, With<OwnBody>>().single_mut(world).unwrap().loco.mode = mode;
        run(&mut [&mut ann, &mut ben], 30);
        let world = ben.world_mut();
        let seen = world.query::<&Shown>().single(world).unwrap().0;
        assert_eq!(seen.swims, swims, "{mode:?}");
    }
}

#[test]
fn three_see_each_other_and_hear_who_came_and_went() {
    let (mut ann, address) = hosting();
    let (mut ben, mut cleo) = (app(), app());
    join(ben.world_mut(), address, hello("Ben", 2, 7)).unwrap();
    run(&mut [&mut ann, &mut ben], 30);
    join(cleo.world_mut(), address, hello("Cleo", 3, 7)).unwrap();
    run(&mut [&mut ann, &mut ben, &mut cleo], 60);
    let names = |app: &mut App| {
        let mut names: Vec<_> = others(app).into_iter().map(|(n, _)| n).collect();
        names.sort();
        names
    };
    assert_eq!((names(&mut ann), names(&mut ben), names(&mut cleo)), (vec!["Ben".into(), "Cleo".into()], vec!["Ann".into(), "Cleo".into()], vec!["Ann".into(), "Ben".into()]));
    heard(&mut ben);
    leave(cleo.world_mut());
    run(&mut [&mut ann, &mut ben], 10);
    assert_eq!(heard(&mut ben), [Happened::Left { name: "Cleo".into() }]);
    assert_eq!(names(&mut ben), ["Ann"]);
}

#[test]
fn who_has_other_mods_hears_which_and_stays_out() {
    let (mut ann, address) = hosting();
    let mut ben = app();
    join(ben.world_mut(), address, hello("Ben", 2, 8)).unwrap();
    run(&mut [&mut ann, &mut ben], 60);
    assert_eq!(heard(&mut ben), [Happened::Refused(Refusal::Content(vec![Difference::Files("base".into())]))]);
    assert_eq!((session(&ben), others(&mut ann).len(), heard(&mut ann).len()), (Session::Alone, 0, 0));
}

#[test]
fn a_knock_nobody_hears_ends_after_the_set_silence() {
    // Bound and never read.
    let deaf = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mut ben = app();
    let id = ben.world().resource::<Tunables>().id_of(&SILENCE_S).unwrap();
    ben.world_mut().resource_mut::<Tunables>().write(id, 2, SetBy::Console).unwrap();
    join(ben.world_mut(), deaf.local_addr().unwrap(), hello("Ben", 2, 7)).unwrap();
    run(&mut [&mut ben], 60);
    assert_eq!((session(&ben), heard(&mut ben)), (Session::Joining, vec![]));
    run(&mut [&mut ben], 120);
    assert_eq!((session(&ben), heard(&mut ben)), (Session::Alone, vec![Happened::NoAnswer]));
}

#[test]
fn a_host_that_falls_silent_is_lost() {
    let (mut ann, address) = hosting();
    let mut ben = app();
    join(ben.world_mut(), address, hello("Ben", 2, 7)).unwrap();
    run(&mut [&mut ann, &mut ben], 60);
    heard(&mut ben);
    run(&mut [&mut ben], 7 * 60);
    assert_eq!((session(&ben), heard(&mut ben)), (Session::Alone, vec![Happened::Lost]));
}

/// Four ports next to each other for this test alone; nobody else on the network plays this made-up game. They lie below the
/// ones a system hands out by itself (Linux from 32768, Windows from 49152): from those, the games' own sockets and the tests
/// beside this one took a neighbour, and the second game had no ear.
fn near(game: &str) -> NearConfig {
    use std::sync::atomic::{AtomicU16, Ordering};
    static NEXT: AtomicU16 = AtomicU16::new(0);
    // Another run of the tests on this computer begins elsewhere and plays another game, also one started right after this.
    let run = std::process::id();
    let begin = u16::try_from(run % 250 * 8).expect("small");
    let first = std::iter::repeat_with(|| 20_000 + (begin + NEXT.fetch_add(1, Ordering::Relaxed)) % 2000 * 4)
        .take(2000)
        .find(|&first| {
            let all: Vec<_> = (first..=first + 3).map(|port| std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))).collect();
            all.iter().all(Result::is_ok)
        })
        .expect("four free ports");
    NearConfig { game: format!("{game}-{run}-{first}"), ports: first..=first + 3 }
}

fn seen(app: &App) -> Vec<(String, u8)> {
    app.world().resource::<NearGames>().0.iter().map(|g| (g.notice.name.clone(), g.notice.here)).collect()
}

#[test]
fn an_open_game_is_found_joined_from_the_list_and_gone_when_it_closes() {
    let near = near("near");
    let open = |name: &str, near: &NearConfig| {
        let mut app = app();
        let config = HostConfig { port: 0, name: name.into(), key: PlayerKey(1), stage: stage(7), starts: vec![at(0.0, 0.0), at(4.0, 0.0)], near: Some(near.clone()) };
        host(app.world_mut(), config).expect("a free port");
        app
    };
    let (mut ann, mut cleo) = (open("Ann", &near), open("Cleo", &near));
    let mut other = open("Dan", &NearConfig { game: "another game".into(), ..near.clone() });
    let mut ben = app();
    look_near(ben.world_mut(), near).expect("a network");
    run(&mut [&mut ben, &mut ann, &mut cleo, &mut other], 10);
    assert_eq!(seen(&ben), [("Ann".to_owned(), 1), ("Cleo".to_owned(), 1)], "two on one computer, and not the other game");

    let address = ben.world().resource::<NearGames>().0[0].address;
    let mut dora = app();
    join(dora.world_mut(), address, hello("Dora", 2, 7)).expect("a network");
    // Real time here is the frames' own: a second and more, for the next question.
    run(&mut [&mut dora, &mut ann, &mut cleo, &mut ben], 90);
    assert!(matches!(dora.world().resource::<Session>(), Session::Joined(_)));
    assert_eq!(seen(&ben)[0], ("Ann".to_owned(), 2));

    drop(ann);
    run(&mut [&mut cleo, &mut ben], 300);
    assert_eq!(seen(&ben), [("Cleo".to_owned(), 1)]);
    look_away(ben.world_mut());
    assert_eq!(seen(&ben), []);
}

#[test]
fn how_long_a_silent_game_stays_on_the_list_is_the_tunables() {
    let near = near("forget");
    let (mut ann, mut ben) = (app(), app());
    let config = HostConfig { port: 0, name: "Ann".into(), key: PlayerKey(1), stage: stage(7), starts: vec![], near: Some(near.clone()) };
    host(ann.world_mut(), config).expect("a free port");
    look_near(ben.world_mut(), near).expect("a network");
    run(&mut [&mut ben, &mut ann], 10);
    assert_eq!(seen(&ben).len(), 1);
    let mut tunables = ben.world_mut().resource_mut::<Tunables>();
    let forget = tunables.id_of(&sf_net::tunables::NEAR_FORGET_S).expect("registered");
    tunables.write(forget, 0.5_f32, SetBy::Console).expect("in range");
    drop(ann);
    run(&mut [&mut ben], 40);
    assert_eq!(seen(&ben), []);
}
