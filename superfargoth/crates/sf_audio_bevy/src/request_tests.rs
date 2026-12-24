//! Without a cause nothing that answers one runs, and what is heard is the same as when everything runs every frame.

use std::fmt::Write as _;
use std::time::Duration;

use bevy_app::App;
use bevy_asset::AssetApp;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use sf_audio::{ContactSample, ImpactCues, SoundFile, SoundGroup, Space};
use sf_vfs::MemSource;

use super::*;
use crate::counts::{of, runs};
use crate::sound::tests::asset_app;

const FRAME: Duration = Duration::from_micros(16_667);

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn app() -> App {
    let (mut app, _) = asset_app(MemSource::new("Quiet Mod"));
    let bank = SoundBank(["rain", "storm", "bell"].map(|n| (id(n), SoundFile { path: format!("{n}.wav"), volume: 0.5 })).into());
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
        .add_plugins(SfAudioPlugin { bank, playback: false, vfs: None })
        .init_asset::<Sound>();
    let mut step = SoundGroup::of([id("rain"), id("bell")]);
    (step.max_instances, step.volume, step.attenuation) = (3, [0.5, 1.0], Some(Attenuation::new(1.0, 10.0)));
    let world = app.world_mut();
    let mut cues = world.resource_mut::<AudioCues>();
    cues.0.insert(id("step"), step);
    cues.0.insert(id("nothing"), SoundGroup::default());
    world.resource_mut::<ContactAudio>().0.map.insert(None, None, ImpactCues::impact(0.0, id("step")).with_slide(id("storm")));
    world.spawn((SpatialListener::new(0.2), GlobalTransform::default()));
    app.update();
    app
}

/// The seven behind [`requests_wait`]; [`play_cues`] has its own.
fn waiting() -> Vec<bevy_ecs::schedule::InternedSystemSet> {
    vec![
        of(end_silent_voices),
        of(apply_volumes),
        of(ease_outdoor),
        of(route_bus_sounds),
        of(reconcile_ambience),
        of(contacts::play_contacts),
        of(start_emitters),
    ]
}

fn contact(body: u64, speed: f32, slide: f32) -> ContactSound {
    ContactSound(ContactSample { bodies: [Some(body), None], surfaces: [0, 0], impulse: speed, speed, slide, at: [1.0, 0.0, 0.0] })
}

fn step(at: SoundAt) -> PlaySound {
    PlaySound { cue: id("step"), at }
}

/// Runs of the seven and of `play_cues` in the one frame after `cause`.
fn wake(app: &mut App, mut cause: impl FnMut(&mut World)) -> (usize, usize) {
    let mut once = |systems: &[_]| {
        let counted = [systems, &[of(play_cues)]].concat();
        runs(app, &counted, 1, |app, _| cause(app.world_mut()))
    };
    let all = once(&waiting());
    // The seven run as one or not at all.
    (all / 7 * 7, all % 7)
}

fn rests(app: &mut App) -> bool {
    runs(app, &[waiting(), vec![of(play_cues)]].concat(), 100, |_, _| {}) == 0
}

/// Frames until everything rests again.
fn until_rest(app: &mut App) -> usize {
    let busy = runs(app, &waiting(), 1_000, |_, _| {});
    assert!(rests(app));
    busy / 7
}

#[test]
fn without_a_cause_nothing_runs_and_each_cause_is_answered_in_its_own_frame() {
    let mut app = app();
    assert!(rests(&mut app));
    let heard = |app: &mut App| app.world_mut().resource_mut::<Messages<AudioEvent>>().drain().count();
    // Cues: only what plays them.
    assert_eq!(wake(&mut app, |w| _ = w.write_message(step(SoundAt::Listener))), (0, 1));
    assert_eq!(heard(&mut app), 1);
    assert!(rests(&mut app));
    assert_eq!(wake(&mut app, |w| _ = w.write_message(PlaySoundScaled { play: step(SoundAt::Listener), volume: 0.5 })), (0, 1));
    assert_eq!(wake(&mut app, |w| _ = w.write_message(PlayLine(step(SoundAt::Listener)))), (0, 1));
    assert_eq!(heard(&mut app), 2);
    assert!(rests(&mut app));
    // A bus sound; a hit, whose cue plays in the same frame.
    assert_eq!(wake(&mut app, |w| _ = w.write_message(BusSound::OneShot { sound: id("bell"), volume: 1.0, bus: Bus::Weather })), (7, 0));
    assert_eq!(heard(&mut app), 1);
    assert!(rests(&mut app));
    let voices = app.world().resource::<AudioCues>().0.groups[&id("step")].max_instances;
    app.world_mut().resource_mut::<AudioCues>().0.groups.get_mut(&id("step")).unwrap().max_instances = voices + 1;
    assert_eq!(wake(&mut app, |w| _ = w.write_message(contact(1, 5.0, 0.0))), (7, 1));
    assert_eq!(heard(&mut app), 1);
    assert!(rests(&mut app));
    // A slide: until it has faded out.
    assert_eq!(wake(&mut app, |w| _ = w.write_message(contact(2, 0.0, 5.0))), (7, 0));
    let frames = until_rest(&mut app);
    assert!((2..200).contains(&frames), "{frames}");
    assert_eq!(app.world_mut().query::<&SlideVoice>().iter(app.world()).count(), 0);
    // Volumes, the run's mute, the door (as long as the exposure eases).
    assert_eq!(wake(&mut app, |w| w.resource_mut::<AudioVolumes>().0.set_level(Bus::Sfx, 0.5)), (7, 0));
    assert!(rests(&mut app));
    assert_eq!(wake(&mut app, |w| w.insert_resource(SessionMute(true))), (7, 0));
    assert!(rests(&mut app) && app.world().resource::<AudioMixer>().0.bus_gain(Bus::Sfx) <= 0.0);
    assert_eq!(wake(&mut app, |w| w.insert_resource(ListenerOutdoors(false))), (7, 0));
    let frames = until_rest(&mut app);
    assert!((10..60).contains(&frames), "{frames}: half a second");
    assert!(app.world().resource::<AudioMixer>().0.outdoor <= 0.0);
    // A bed: while it is wanted, and one frame more to let it go.
    assert_eq!(wake(&mut app, |w| w.resource_mut::<AmbienceLoops>().0.set_layer("cell", vec![(id("rain"), 1.0, Space::Any)])), (7, 0));
    assert_eq!(runs(&mut app, &waiting(), 100, |_, _| {}), 700);
    assert_eq!(wake(&mut app, |w| w.resource_mut::<AmbienceLoops>().0.clear_layer("cell")), (7, 0));
    assert!(rests(&mut app));
    // An emitter, once; a voice without a sink, until it is gone.
    assert_eq!(wake(&mut app, |w| _ = w.spawn(LoopEmitter { cue: id("storm") })), (7, 0));
    assert_eq!(app.world_mut().query::<(&Voice, &ChildOf)>().iter(app.world()).count(), 1);
    assert!(rests(&mut app));
    let before = app.world_mut().query::<&Voice>().iter(app.world()).count();
    assert_eq!(wake(&mut app, |w| _ = w.spawn((voice(false), AudioPlayer::<Sound>(Handle::default())))), (7, 0));
    assert!(rests(&mut app) && app.world_mut().query::<&Voice>().iter(app.world()).count() == before, "ended");
}

fn voice(looping: bool) -> Voice {
    Voice { sound: id("bell"), bus: Bus::Voice, base: 1.0, level: 1.0, target: 1.0, looping }
}

/// All that is heard, logged or kept for the next frame.
fn heard(app: &mut App) -> String {
    let world = app.world_mut();
    let mut out = format!("{:?}", world.resource_mut::<Messages<AudioEvent>>().drain().collect::<Vec<_>>());
    let mut voices: Vec<String> = world
        .query::<(&Voice, Option<&Transform>, Option<&SpatialVoice>, Option<&CueInstance>, Option<&SlideVoice>, Has<AmbienceBed>)>()
        .iter(world)
        .map(|v| format!("{v:?}"))
        .collect();
    voices.sort();
    let music: Vec<_> = world.resource::<Music>().0.voices().collect();
    let tracks = world.query::<&MusicVoice>().iter(world).count();
    write!(out, "{voices:?} {:?} {:?} {music:?} {tracks}", world.resource::<AudioMixer>(), world.resource::<AudioDucking>()).unwrap();
    out
}

/// The contacts' clock, which nobody else asks for.
fn clock(app: &App) -> f64 {
    let impacts = format!("{:?}", app.world().resource::<ContactAudio>().0);
    impacts.split("now_s: ").nth(1).and_then(|s| s.split(',').next()).unwrap().parse().unwrap()
}

/// One thing of a random frame, the same in both apps.
fn act(world: &mut World, what: u64, x: u64) {
    let body = x % 4;
    let at = [SoundAt::Listener, SoundAt::Point(Vec3::X), SoundAt::Point(Vec3::X * 50.0)][usize::try_from(x % 3).unwrap()];
    let loud = [0.0, 0.5, 1.0][usize::try_from(x / 4 % 3).unwrap()];
    let sound = [id("rain"), id("storm"), id("bell")][usize::try_from(x / 16 % 3).unwrap()].clone();
    match what {
        0 => _ = world.write_message(BusSound::Loop { sound, volume: loud, bus: Bus::Weather }),
        1 => _ = world.write_message(BusSound::OneShot { sound, volume: loud, bus: Bus::Sfx }),
        2 => _ = world.write_message(step(at)),
        3 => _ = world.write_message(PlayLine(step(at))),
        4 => _ = world.write_message(contact(body, 5.0, 0.0)),
        5 => _ = world.write_message(contact(body, 0.0, loud * 6.0)),
        6 => world.resource_mut::<AudioVolumes>().0.set_level(Bus::Sfx, loud),
        7 => world.insert_resource(SessionMute(x.is_multiple_of(2))),
        8 => world.insert_resource(ListenerOutdoors(x.is_multiple_of(2))),
        9 => world.resource_mut::<AmbienceLoops>().0.set_layer("cell", vec![(sound, loud, [Space::Outdoor, Space::Indoor][usize::try_from(x % 2).unwrap()])]),
        10 => world.resource_mut::<AmbienceLoops>().0.clear_layer("cell"),
        11 => _ = world.spawn(LoopEmitter { cue: sound }),
        12 => {
            if let Some(e) = world.query_filtered::<Entity, With<LoopEmitter>>().iter(world).next() {
                world.despawn(e);
            }
        }
        13 => _ = world.spawn((voice(false), AudioPlayer::<Sound>(Handle::default()))),
        14 => world.resource_mut::<Music>().0.request([None, Some("calm")][usize::try_from(x % 2).unwrap()]),
        15 => world.resource_mut::<OneShotSets>().0 = vec![OneShotSet { key: body, interval_s: [0.2, 1.0], sounds: vec![(sound, 1.0)], volume: loud }],
        // What nobody ends without a sound card.
        _ => {
            let done: Vec<_> = world.query::<(Entity, &Voice)>().iter(world).filter(|(_, v)| !v.looping).map(|(e, _)| e).collect();
            for e in done {
                world.despawn(e);
            }
        }
    }
}

/// Requests that ask for nothing: everything runs.
fn stir(world: &mut World) {
    world.write_message(BusSound::Loop { sound: id("nobody"), volume: 0.0, bus: Bus::Ui });
    world.write_message(PlaySound { cue: id("nothing"), at: SoundAt::Listener });
}

/// Any causes in any order, long and short frames: event for event, voice for voice, with the same clock.
#[test]
fn what_is_heard_is_the_same_as_when_everything_runs_every_frame() {
    let (mut rests, mut always) = (app(), app());
    for app in [&mut rests, &mut always] {
        app.world_mut().resource_mut::<Music>().0.set_playlist("calm", vec!["a.mp3".into(), "b.mp3".into()]);
        app.world_mut().resource_mut::<AudioDucking>().0.add_rule(sf_audio::DuckRule {
            trigger: sf_audio::DuckTrigger::Bus(Bus::Voice),
            target: Bus::Music,
            depth_db: 8.0,
            attack_s: 0.1,
            release_s: 0.5,
        });
    }
    let mut dice = 0x9E37_79B9_7F4A_7C15_u64;
    let mut roll = |n: u64| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        dice % n
    };
    let systems = [waiting(), vec![of(play_cues)]].concat();
    let (mut slept, mut events, mut seconds) = (0, 0, clock(&rests));
    for i in 0..6_000_u32 {
        let dt = Duration::from_micros(if roll(50) == 0 { 400_000 } else { 4_000 + roll(30_000) });
        // Quiet stretches between busy ones.
        let acts: Vec<_> = (0..if i / 300 % 2 == 0 { roll(3) / 2 } else { u64::from(roll(150) == 0) }).map(|_| (roll(17), roll(1_000))).collect();
        for app in [&mut rests, &mut always] {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(dt));
            for &(what, x) in &acts {
                act(app.world_mut(), what, x);
            }
        }
        assert_eq!(runs(&mut always, &systems, 1, |app, _| stir(app.world_mut())), systems.len());
        slept += u32::from(runs(&mut rests, &systems, 1, |_, _| {}) == 0);
        // Every frame moved it, whatever ran.
        seconds += f64::from(rests.world().resource::<Time<Real>>().delta_secs());
        assert_eq!([clock(&rests), clock(&always)].map(f64::to_bits), [seconds.to_bits(); 2], "frame {i}");
        let (now, all) = (heard(&mut rests), heard(&mut always));
        assert_eq!(now, all, "frame {i}: {acts:?}");
        events += u32::from(!now.starts_with("[]"));
    }
    assert!((500..5_500).contains(&slept) && events > 200, "{slept} {events}: both kinds of frames");
}
