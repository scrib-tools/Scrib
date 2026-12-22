//! A long life for the voices, over the real asset server and files out of a made-up mod, some of them broken or
//! missing: whatever was played, nothing stays behind and the next sound still finds a free voice.
//!
//! Stood in for: the sound card. `Device::Off` is a machine without one (no voice ever starts); `Device::On` starts a
//! voice as `bevy_audio` does, once its file is loaded, and ends it a frame later.

use std::time::Duration;

use bevy_app::PostUpdate;
use bevy_asset::{AssetApp, AssetLoadFailedEvent, Assets};
use bevy_audio::PlaybackMode;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use sf_audio::{ContactSample, SoundFile, SoundGroup, Space};
use sf_diag_bevy::Levels;
use sf_vfs::MemSource;

use super::sound::tests::{asset_app, run_until, wav};
use super::*;

const ROUNDS: usize = 120;
const BROKEN: &str = "broken";
const MISSING: &str = "missing";
/// Its bank entry has a path the asset server refuses.
const REFUSED: &str = "refused";
const GOOD: &str = "bell";

#[derive(Clone, Copy, PartialEq)]
enum Device {
    On,
    Off,
}

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

type Unstarted<'a> = (Entity, &'a AudioPlayer<Sound>);

/// The stand-in for `bevy_audio` with a sound card.
fn device(
    sounds: Res<Assets<Sound>>,
    new: Query<Unstarted, Without<AudioSink>>,
    playing: Query<(Entity, &PlaybackSettings), With<AudioSink>>,
    mut commands: Commands,
) {
    for (e, settings) in &playing {
        if matches!(settings.mode, PlaybackMode::Despawn) {
            commands.entity(e).try_despawn();
        }
    }
    for (e, player) in &new {
        if sounds.contains(&player.0) {
            commands.entity(e).try_insert(AudioSink::new(rodio::Player::new().0));
        }
    }
}

/// Error lines the asset server logged for sound files.
#[derive(Resource, Default)]
struct Failures(usize);

fn count_failures(mut failed: MessageReader<AssetLoadFailedEvent<Sound>>, mut failures: ResMut<Failures>) {
    failures.0 += failed.read().count();
}

fn app(card: Device) -> App {
    let good = ["bell", "rain", "storm", "stone"];
    let mut files = MemSource::new("Loud Mod").with("sound/broken.wav", "not audio").with("music/broken.mp3", "not audio");
    for name in good.map(|n| format!("sound/{n}.wav")).into_iter().chain(["music/day.mp3".into(), "music/night.mp3".into()]) {
        files = files.with(&name, wav(64));
    }
    let (mut app, vfs) = asset_app(files);
    let mut bank = SoundBank::default();
    let mut cues = CueBank::default();
    for name in good.into_iter().chain([BROKEN, MISSING]) {
        bank.0.insert(id(name), SoundFile { path: format!("sound/{name}.wav"), volume: 1.0 });
        cues.insert(id(name), SoundGroup::of([id(name)]));
    }
    bank.0.insert(id(REFUSED), SoundFile { path: String::new(), volume: 1.0 });
    cues.insert(id(REFUSED), SoundGroup::of([id(REFUSED)]));
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(500)))
        .add_plugins(SfAudioPlugin { bank, playback: true, vfs: Some(vfs) })
        .insert_resource(AudioCues(cues))
        .init_resource::<Failures>()
        .add_systems(PostUpdate, count_failures);
    if card == Device::On {
        app.add_systems(PostUpdate, device);
    }
    app.finish();
    app.cleanup();
    app.update();
    app
}

fn play(app: &mut App, cue: &str, at: SoundAt) {
    app.world_mut().write_message(PlaySound { cue: id(cue), at });
}

fn count<C: Component>(world: &mut World) -> usize {
    world.query::<&C>().iter(world).count()
}

/// Waits for the files, then some seconds of game time: fades end, players without a sound give up.
fn settle(app: &mut App) {
    app.update(); // the sounds asked for are only messages until here: no player exists yet that could be waited for
    run_until(app, "every file loaded or failed", |app| {
        let world = app.world_mut();
        let ids: Vec<_> = world.query::<&AudioPlayer<Sound>>().iter(world).map(|p| p.0.id()).collect();
        let server = world.resource::<AssetServer>();
        ids.iter().all(|i| !server.load_state(*i).is_loading())
    });
    for _ in 0..12 {
        app.update();
    }
}

/// The game adds its sounds long before `DefaultPlugins` brings the asset server and Bevy's audio: that order plays too.
#[test]
fn sounds_play_when_the_asset_plugins_come_after() {
    #[derive(Resource, Default)]
    struct Started(usize);
    let vfs = std::sync::Arc::new(sf_vfs::Vfs::builder().mount(MemSource::new("Loud Mod").with("sound/bell.wav", wav(64))).build());
    let mut bank = SoundBank::default();
    bank.0.insert(id(GOOD), SoundFile { path: "sound/bell.wav".into(), volume: 1.0 });
    let mut cues = CueBank::default();
    cues.insert(id(GOOD), SoundGroup::of([id(GOOD)]));
    let mut app = App::new();
    app.register_asset_source(bevy_asset::io::AssetSourceId::Default, sf_vfs::bevy::asset_source(vfs.clone()))
        .add_plugins(SfAudioPlugin { bank, playback: true, vfs: Some(SharedVfs::new(vfs)) })
        .insert_resource(AudioCues(cues))
        .init_resource::<Started>()
        .add_plugins((bevy_app::TaskPoolPlugin::default(), TimePlugin, bevy_asset::AssetPlugin::default(), bevy_audio::AudioPlugin::default()))
        .add_systems(PostUpdate, device)
        .add_systems(Update, |new: Query<(), Added<AudioSink>>, mut started: ResMut<Started>| started.0 += new.iter().count());
    app.finish();
    app.cleanup();
    play(&mut app, GOOD, SoundAt::Listener);
    run_until(&mut app, "the sound starts", |app| app.world().resource::<Started>().0 > 0);
}

#[test]
fn a_sound_that_never_starts_gives_its_voice_back() {
    for (cue, card) in [(BROKEN, Device::On), (MISSING, Device::On), (REFUSED, Device::On), (GOOD, Device::Off)] {
        let mut app = app(card);
        for _ in 0..2 * MAX_ONE_SHOTS {
            play(&mut app, cue, SoundAt::Listener);
        }
        app.world_mut().write_message(BusSound::OneShot { sound: id(cue), volume: 1.0, bus: Bus::Weather });
        settle(&mut app);
        assert_eq!(count::<Voice>(app.world_mut()), 0, "{cue}: voices left");
        app.world_mut().resource_mut::<Messages<AudioEvent>>().clear();
        play(&mut app, "stone", SoundAt::Listener);
        app.update();
        let heard: Vec<_> = app.world_mut().resource_mut::<Messages<AudioEvent>>().drain().collect();
        assert!(matches!(heard[..], [AudioEvent::Cue { .. }]), "{cue}: the next sound is dropped: {heard:?}");
    }
}

/// One line in the log, however often the game asks for the sound.
#[test]
fn a_broken_file_is_read_once() {
    for cue in [BROKEN, MISSING] {
        let mut app = app(Device::On);
        for _ in 0..5 {
            play(&mut app, cue, SoundAt::Listener);
            app.world_mut().spawn(LoopEmitter { cue: id(cue) });
            settle(&mut app);
        }
        assert_eq!(app.world().resource::<Failures>().0, 1, "{cue}");
    }
}

fn request(app: &mut App, tag: Option<&str>) {
    app.world_mut().resource_mut::<Music>().0.request(tag);
}

fn tracks(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let server = world.resource::<AssetServer>().clone();
    let mut playing = world.query_filtered::<&AudioPlayer<Sound>, With<MusicVoice>>();
    playing.iter(world).map(|p| server.get_path(p.0.id()).unwrap().to_string()).collect()
}

/// Once every track of a mood proved broken it has none, and a mood without tracks keeps the old music.
#[test]
fn music_goes_on_past_a_broken_track_and_a_mood_without_a_good_one_keeps_the_old() {
    let mut app = app(Device::Off);
    let list = |names: &[&str]| names.iter().map(|n| format!("music/{n}.mp3")).collect();
    app.world_mut().resource_mut::<Music>().0.set_playlist("camp", list(&["broken", "gone", "day"]));
    app.world_mut().resource_mut::<Music>().0.set_playlist("cave", list(&["broken", "gone"]));
    for (tag, wanted) in [("camp", vec!["music/day.mp3"]), ("cave", vec!["music/day.mp3"]), ("camp", vec!["music/day.mp3"])] {
        request(&mut app, Some(tag));
        for _ in 0..3 {
            settle(&mut app);
        }
        assert_eq!(tracks(&mut app), wanted, "{tag}");
    }
}

/// Asked for by name, a missing or broken track ends by itself: the mood's music comes back.
#[test]
fn a_track_that_cannot_load_gives_the_mood_back() {
    let mut app = app(Device::Off);
    app.world_mut().resource_mut::<Music>().0.set_playlist("camp", vec!["music/day.mp3".into()]);
    request(&mut app, Some("camp"));
    settle(&mut app);
    for path in ["music/gone.mp3", "music/broken.mp3"] {
        app.world_mut().resource_mut::<Music>().0.play_now(path);
        app.update();
        assert_eq!(app.world().resource::<Music>().0.playing_now(), Some(path));
        for _ in 0..3 {
            settle(&mut app);
        }
        assert_eq!(app.world().resource::<Music>().0.playing(), Some("camp"), "{path}");
        assert_eq!(tracks(&mut app), ["music/day.mp3"], "{path}");
    }
    app.world_mut().resource_mut::<Music>().0.play_now("music/night.mp3");
    for _ in 0..3 {
        settle(&mut app);
    }
    assert_eq!(tracks(&mut app), ["music/night.mp3"], "a good one plays on");
}

/// One round of a game: steps, thunder, weather, two rooms' beds, a sliding body, camp fires that come and go with
/// their cell, music for each mood; every sort also with a broken and a missing file.
fn round(app: &mut App, i: usize) {
    let odd = i % 2 == 1;
    let loud = |on: bool| if on { 1.0 } else { 0.0 };
    for cue in [GOOD, BROKEN, MISSING] {
        let walker = app.world_mut().spawn((Transform::default(), GlobalTransform::default())).id();
        let fire = app.world_mut().spawn((LoopEmitter { cue: id(cue) }, Transform::default(), GlobalTransform::default())).id();
        play(app, cue, SoundAt::Listener);
        play(app, cue, SoundAt::Point(Vec3::X));
        play(app, cue, SoundAt::Entity(walker));
        app.world_mut().write_message(BusSound::OneShot { sound: id(cue), volume: 1.0, bus: Bus::Weather });
        app.world_mut().write_message(BusSound::Loop { sound: id(cue), volume: loud(odd), bus: Bus::Weather });
        app.update();
        // The walker goes while its sound may still be loading; its cell takes the fire.
        app.world_mut().despawn(walker);
        for k in 0..3u8 {
            let at = [f32::from(k), 0.0, 0.0];
            let sample = ContactSample { bodies: [Some(i as u64), None], surfaces: [1, 0], impulse: 1.0, speed: 3.0, slide: 3.0, at };
            app.world_mut().write_message(ContactSound(sample));
            app.update();
        }
        assert_eq!(count::<SlideVoice>(app.world_mut()), 1, "the body slides");
        app.world_mut().despawn(fire);
    }
    let bed = if odd { ["rain", BROKEN] } else { ["storm", MISSING] };
    app.world_mut().resource_mut::<AmbienceLoops>().0.set_layer("cell", bed.map(|b| (id(b), 1.0, Space::Outdoor)).to_vec());
    app.insert_resource(ListenerOutdoors(!i.is_multiple_of(5)));
    request(app, [Some("camp"), Some("cave"), None][i % 3]);
    settle(app);
}

fn long_life(card: Device) {
    let mut app = app(card);
    app.world_mut().resource_mut::<Music>().0.set_playlist("camp", vec!["music/day.mp3".into(), "music/broken.mp3".into()]);
    app.world_mut().resource_mut::<Music>().0.set_playlist("cave", vec!["music/night.mp3".into(), "music/gone.mp3".into()]);
    let hit = sf_audio::ImpactCues::impact(0.0, id("stone")).with_slide(id("rain"));
    app.world_mut().resource_mut::<ContactAudio>().0.map.insert(Some(1), None, hit);
    let mut levels = Levels::default()
        .name::<Voice>()
        .name::<CueInstance>()
        .name::<SlideVoice>()
        .name::<MusicVoice>()
        .hold("voices", count::<Voice>)
        .hold("cue voices", count::<CueInstance>)
        .hold("slide voices", count::<SlideVoice>)
        .hold("music voices", count::<MusicVoice>)
        .hold("slides", |w| w.resource::<ContactAudio>().0.slide_count())
        .hold("sounds in memory", |w| w.resource::<Assets<Sound>>().len());
    let mut heard = 0;
    for i in 0..ROUNDS {
        round(&mut app, i);
        heard += count::<MusicVoice>(app.world_mut());
        levels.sample(app.world_mut());
        let one_shots = app.world_mut().query::<&Voice>().iter(app.world()).filter(|v| !v.looping).count();
        assert_eq!(one_shots, 0, "round {i}");
    }
    assert!(heard > ROUNDS / 2, "music in two of three rounds: {heard}");
    println!("{}", levels.summary());
    assert_eq!(levels.grown(), [""; 0]);
}

#[test]
fn a_long_life_holds_no_sound_back() {
    long_life(Device::On);
}

#[test]
fn a_long_life_without_a_sound_card_holds_no_sound_back() {
    long_life(Device::Off);
}
