//! Made-up projectiles through the real flights, headless: a wall at z = 10 of a surface the test names. One `update` is one tick.

use std::time::Duration;

use bevy_ecs::message::Messages;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use sf_action::CharacterId;
use sf_audio::SoundFile;
use sf_combat::projectile::{Impacts, Launch, ProjectileSpec};
use sf_combat_bevy::projectile::{ClearProjectiles, LaunchProjectile, ProjectileTokens, SfProjectilePlugin};
use sf_controller::{GroundHit, GroundProbe, ProbeQuery};
use sf_coords::WorldPos;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;
use crate::counts::{of, runs};
use crate::{CueInstance, SfAudioPlugin, Voice};

const WALL_M: f32 = 10.0;

#[derive(Resource, Default)]
struct Wall(SurfaceId);

impl GroundProbe for Wall {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out) {
            let d = (WALL_M - WorldPos::ORIGIN.delta_f32(q.origin).z) / q.dir.z;
            *o = (q.dir.z > 0.0 && (0.0..=q.max).contains(&d)).then(|| GroundHit::new(q.origin.offset(q.dir * d), Vec3::NEG_Z, d, self.0));
        }
    }
}

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn zing() -> FlightSounds {
    let world = [("default", "tock"), ("Zorpstuff", "zorp_clack")].map(|(s, cue)| (s.to_owned(), id(cue)));
    FlightSounds { release: Some(id("twang")), looping: Some(id("whirr")), world: world.into() }
}

/// Straight ahead for `life_s`.
fn dart(life_s: f32) -> ProjectileSpec {
    ProjectileSpec { radius: 0.05, speed: (20.0, 20.0), gravity_scale: 0.0, drag: 0.0, life_s, owner_grace_s: 0.0, impact: Impacts::default() }
}

struct Range {
    app: App,
    shooter: Entity,
}

impl Range {
    fn new() -> Self {
        let file = |s: &str| (id(s), SoundFile { path: format!("{s}.wav"), volume: 1.0 });
        let bank = SoundBank(["twang", "whirr", "tock", "zorp_clack"].map(file).into());
        let mut app = App::new();
        app.add_plugins((TimePlugin, TunablesPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .add_plugins((SfAudioPlugin { bank, playback: false, vfs: None }, FlightAudioPlugin));
        // Without projectiles the bridge does nothing.
        app.update();
        app.add_plugins(SfProjectilePlugin::<Wall>::default()).init_resource::<Wall>().init_resource::<Surfaces>();
        app.world_mut().spawn((SpatialListener::new(0.2), GlobalTransform::default()));
        let shooter = app.world_mut().spawn(GlobalTransform::default()).id();
        app.update();
        Self { app, shooter }
    }

    fn wall_of(&mut self, surface: &str) {
        let surface = self.app.world_mut().resource_mut::<Surfaces>().0.id(surface);
        self.app.insert_resource(Wall(surface));
    }

    /// Lets one go from `x`, 20 m/s towards the wall; its token.
    fn shoot(&mut self, x: f32, life_s: f32, sounds: FlightSounds) -> u64 {
        let token = self.app.world_mut().resource_mut::<ProjectileTokens>().take();
        let spec = dart(life_s);
        let from = WorldPos::ORIGIN.offset(Vec3::X * x);
        self.app.world_mut().write_message(LaunchProjectile(Launch { token, owner: CharacterId(1), spec, from, vel: Vec3::Z * 20.0, burst_m: 0.0 }));
        let by = self.shooter;
        self.app.world_mut().write_message(FlightSound { token, by, sounds });
        token
    }

    /// The next `n` frames: cues, loops started (`+`) and stopped (`-`).
    fn heard(&mut self, n: usize) -> Vec<String> {
        let mut heard = Vec::new();
        for _ in 0..n {
            self.app.update();
            for e in self.app.world_mut().resource_mut::<Messages<AudioEvent>>().drain() {
                match e {
                    AudioEvent::Cue { cue, .. } => heard.push(cue.as_str().to_owned()),
                    AudioEvent::LoopStart { sound, .. } => heard.push(format!("+{}", sound.as_str())),
                    AudioEvent::LoopStop { sound } => heard.push(format!("-{}", sound.as_str())),
                    _ => {}
                }
            }
        }
        heard
    }

    /// The tokens whose loop has a voice.
    fn loops(&mut self) -> Vec<u64> {
        let world = self.app.world_mut();
        let voices: Vec<Entity> = world.query::<(&Voice, &CueInstance, &ChildOf)>().iter(world).filter(|(v, ..)| v.looping).map(|(.., p)| p.parent()).collect();
        let mut tokens: Vec<u64> = voices.into_iter().map(|e| world.get::<FlightLoop>(e).expect("a flight's").token).collect();
        tokens.sort_unstable();
        tokens
    }

    fn set_max(&mut self, max: &str) {
        self.app.world_mut().write_message(SetTunable::new("audio.flight.max_loops", max, SetBy::Console));
    }
}

#[test]
fn it_is_let_go_flies_and_strikes_each_once() {
    for (surface, clack) in [("zorpstuff", "zorp_clack"), ("wax", "tock"), ("default", "tock")] {
        let mut range = Range::new();
        range.wall_of(surface);
        range.shoot(3.0, 10.0, zing());
        range.app.world_mut().resource_mut::<Messages<PlaySound>>().clear();
        assert_eq!(range.heard(1), ["+whirr", "twang"], "{surface}");
        let asked: Vec<PlaySound> = range.app.world_mut().resource_mut::<Messages<PlaySound>>().drain().collect();
        assert_eq!(asked, [PlaySound { cue: id("twang"), at: SoundAt::Entity(range.shooter) }]);
        range.heard(10);
        let world = range.app.world_mut();
        let at = world.query_filtered::<&Transform, With<FlightLoop>>().single(world).unwrap().translation;
        assert!((at.x - 3.0).abs() < 1e-3 && (3.0..4.5).contains(&at.z), "the loop is where it flies: {at}");
        assert_eq!(range.heard(60), ["-whirr", clack], "{surface}");
        assert_eq!(range.loops(), [0; 0]);
    }
}

/// The end is heard where it is, in the listener's frame.
#[test]
fn the_wall_sounds_at_the_point_in_the_origins_frame() {
    let mut range = Range::new();
    let origin = WorldOrigin::new(None, IVec3::new(1, 0, 0));
    let to = origin_relative(origin.cell, WorldPos::ORIGIN.offset(Vec3::new(3.0, 0.0, WALL_M)));
    range.app.insert_resource(origin);
    range.shoot(3.0, 10.0, FlightSounds { release: None, looping: None, ..zing() });
    range.app.world_mut().resource_mut::<Messages<PlaySound>>().clear();
    let asked = (0..60).find_map(|_| {
        range.app.update();
        range.app.world_mut().resource_mut::<Messages<PlaySound>>().drain().next()
    });
    let Some(PlaySound { cue, at: SoundAt::Point(at) }) = asked else { panic!("{asked:?}") };
    assert_eq!(cue, id("tock"));
    assert!(at.distance(to) < 0.5, "{at} is not {to}");
}

/// Out of time, over the cap or cleared: only the loop ends.
#[test]
fn an_end_without_a_wall_is_silent_but_for_the_loop() {
    let mut range = Range::new();
    range.shoot(0.0, 0.1, zing());
    assert_eq!(range.heard(60), ["+whirr", "twang", "-whirr"], "out of time");
    range.shoot(0.0, 10.0, zing());
    assert_eq!(range.heard(3), ["+whirr", "twang"]);
    range.app.world_mut().write_message(ClearProjectiles);
    assert_eq!(range.heard(60), ["-whirr"], "cleared");
    range.app.world_mut().write_message(SetTunable::new("combat.delivery.projectile.max_live", "16", SetBy::Console));
    range.app.update();
    let mute = || FlightSounds { release: None, world: [("default".to_owned(), id("tock"))].into(), looping: None };
    range.shoot(0.0, 10.0, zing());
    (0..16).for_each(|_| _ = range.shoot(0.0, 10.0, mute()));
    assert_eq!(range.heard(5), ["twang"], "pushed out on the tick it left");
}

#[test]
fn the_nearest_loops_are_kept_as_many_as_the_tunable_says() {
    let mut range = Range::new();
    let far_to_near: Vec<u64> = (0..15_u8).rev().map(|i| range.shoot(1.0 + f32::from(i), 10.0, zing())).collect();
    range.heard(1);
    assert_eq!(range.loops(), far_to_near[3..], "the declared 12");
    range.set_max("2");
    range.heard(2);
    assert_eq!(range.loops(), far_to_near[13..], "an override counts at once");
    // One nearer than both takes the place of the farther one.
    let near = range.shoot(0.0, 10.0, zing());
    range.heard(1);
    assert_eq!(range.loops(), [far_to_near[14], near]);
    range.set_max("0");
    range.heard(2);
    assert_eq!(range.loops(), [0; 0]);
}

#[test]
fn a_cue_nobody_has_is_silent_and_said_once() {
    let mut range = Range::new();
    let lost = |s: &str| Some(id(s));
    let sounds = FlightSounds { release: lost("lost_a"), looping: lost("lost_b"), world: [("default".to_owned(), id("lost_c"))].into() };
    range.shoot(0.0, 10.0, sounds.clone());
    assert_eq!(range.heard(60), [""; 0]);
    let mut state = range.app.world().resource::<Sounding>().clone();
    assert_eq!(state.unknown, ["lost_a", "lost_b", "lost_c"].map(id).into());
    // The warning is said where the cue is new to the set.
    let world = range.app.world();
    assert_eq!(state.known(Some(&id("lost_a")), &world.resource::<AudioCues>().0, &world.resource::<AudioBank>().0), None);
    assert_eq!(state.unknown.len(), 3);
}

#[test]
fn nothing_runs_while_nothing_that_sounds_flies() {
    let mut range = Range::new();
    let systems = [of(hear), of(follow)];
    assert_eq!(runs(&mut range.app, &systems, 100, |_, _| {}), 0);
    // A flight nobody gave a sound.
    let token = range.app.world_mut().resource_mut::<ProjectileTokens>().take();
    let launch = Launch { token, owner: CharacterId(1), spec: dart(9.0), from: WorldPos::ORIGIN, vel: Vec3::Z * 20.0, burst_m: 0.0 };
    range.app.world_mut().write_message(LaunchProjectile(launch));
    assert_eq!(runs(&mut range.app, &systems, 60, |_, _| {}), 0);
    range.shoot(0.0, 10.0, zing());
    let flown = runs(&mut range.app, &systems, 60, |_, _| {});
    assert!((50..=70).contains(&flown), "both, for the half second it flies: {flown}");
    assert_eq!(runs(&mut range.app, &systems, 100, |_, _| {}), 0, "and rests again");
}
