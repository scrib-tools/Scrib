use std::time::Duration;

use bevy_app::App;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use sf_audio::SoundFile;

use super::*;

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

fn app() -> App {
    let mut bank = SoundBank::default();
    for name in ["rain", "storm", "thunder"] {
        bank.0.insert(id(name), SoundFile { path: format!("Sound/{name}.wav"), volume: 0.5 });
    }
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(500)))
        .add_plugins(SfAudioPlugin { bank, playback: false, vfs: None });
    app.update();
    app
}

fn send(app: &mut App, m: BusSound) {
    app.world_mut().write_message(m);
}

fn events(app: &mut App) -> Vec<AudioEvent> {
    app.world_mut().resource_mut::<Messages<AudioEvent>>().drain().collect()
}

fn lp(sound: &str, volume: f32) -> BusSound {
    BusSound::Loop { sound: id(sound), volume, bus: Bus::Weather }
}

fn level(app: &mut App, sound: &str) -> Option<f32> {
    app.world_mut().query::<&Voice>().iter(app.world()).find(|v| v.sound == id(sound)).map(|v| v.level)
}

#[test]
fn clear_rain_thunderstorm_starts_fades_and_stops_loops() {
    let mut app = app();
    // Clear: nothing plays.
    app.update();
    assert!(events(&mut app).is_empty());
    // Rain begins: starts at silence and fades in over FADE_S (500 ms frames).
    send(&mut app, lp("rain", 1.0));
    app.update();
    assert_eq!(events(&mut app), vec![AudioEvent::LoopStart { sound: id("rain"), target: 1.0 }]);
    for _ in 0..4 {
        app.update();
    }
    assert!((level(&mut app, "rain").unwrap() - 1.0).abs() < 1e-5);
    // Thunderstorm: rain fades out while the storm bed fades in (a crossfade).
    send(&mut app, lp("rain", 0.0));
    send(&mut app, lp("storm", 1.0));
    app.update();
    let ev = events(&mut app);
    assert!(ev.contains(&AudioEvent::LoopStop { sound: id("rain") }));
    assert!(ev.contains(&AudioEvent::LoopStart { sound: id("storm"), target: 1.0 }));
    app.update();
    let (r, s) = (level(&mut app, "rain").unwrap(), level(&mut app, "storm").unwrap());
    assert!(r < 1.0 && r > 0.0 && s > 0.0 && s < 1.0, "{r} {s}");
    // Thunder one-shot plays at once at its volume on the weather bus.
    send(&mut app, BusSound::OneShot { sound: id("thunder"), volume: 0.8, bus: Bus::Weather });
    app.update();
    assert!(events(&mut app).contains(&AudioEvent::OneShot { sound: id("thunder"), volume: 0.8, bus: Bus::Weather }));
    for _ in 0..6 {
        app.update();
    }
    // Rain finished fading and was dropped; the storm holds.
    assert_eq!(level(&mut app, "rain"), None);
    assert!((level(&mut app, "storm").unwrap() - 1.0).abs() < 1e-5);
}

#[test]
fn unknown_sound_is_skipped() {
    let mut app = app();
    send(&mut app, lp("nope", 1.0));
    app.update();
    assert!(events(&mut app).is_empty());
    assert_eq!(level(&mut app, "nope"), None);
}

#[test]
fn indoors_eases_the_weather_bus_out_and_back() {
    let mut app = app();
    let gain = |app: &App| app.world().resource::<AudioMixer>().0.bus_gain(Bus::Weather);
    assert!((gain(&app) - 1.0).abs() < 1e-6);
    app.insert_resource(ListenerOutdoors(false));
    app.update();
    assert!(gain(&app) <= 0.0, "a 500 ms frame covers the 0.5 s swing: {}", gain(&app));
    app.insert_resource(ListenerOutdoors(true));
    app.update();
    assert!((gain(&app) - 1.0).abs() < 1e-6);
}

fn cue_events(app: &mut App) -> Vec<RecordId> {
    events(app)
        .into_iter()
        .filter_map(|e| if let AudioEvent::Cue { sound, .. } = e { Some(sound) } else { None })
        .collect()
}

fn play(app: &mut App, cue: &str, at: SoundAt) {
    app.world_mut().write_message(PlaySound { cue: id(cue), at });
}

#[test]
fn cues_pick_variants_cap_instances_and_cull_by_distance() {
    let mut app = app();
    let mut group = sf_audio::SoundGroup::of([id("rain"), id("storm")]);
    group.attenuation = Some(Attenuation::new(1.0, 10.0));
    group.max_instances = 2;
    app.world_mut().resource_mut::<AudioCues>().0.insert(id("step"), group);
    app.world_mut().spawn((SpatialListener::new(0.2), GlobalTransform::default()));
    // Three plays in a frame: the cap of two holds, and variants do not repeat.
    for _ in 0..3 {
        play(&mut app, "step", SoundAt::Point(Vec3::new(2.0, 0.0, 0.0)));
    }
    app.update();
    let played = cue_events(&mut app);
    assert_eq!(played.len(), 2, "{played:?}");
    assert_ne!(played[0], played[1]);
    // Beyond max distance nothing starts (cue cap aside: a new cue id, the plain bank sound).
    play(&mut app, "thunder", SoundAt::Point(Vec3::new(500.0, 0.0, 0.0)));
    app.update();
    assert!(cue_events(&mut app).is_empty());
    // 2D cues ignore distance.
    play(&mut app, "thunder", SoundAt::Listener);
    app.update();
    assert_eq!(cue_events(&mut app), vec![id("thunder")]);
}

/// A line somebody waits for starts out of earshot too: silent, it leaves the music alone, and it is heard from near.
#[test]
fn a_line_out_of_earshot_starts_silent() {
    let mut app = app();
    let mut group = sf_audio::SoundGroup::of([id("rain")]);
    (group.attenuation, group.bus) = (Some(Attenuation::new(1.0, 10.0)), Bus::Voice);
    app.world_mut().resource_mut::<AudioCues>().0.insert(id("line"), group);
    app.world_mut().resource_mut::<AudioDucking>().0.add_rule(sf_audio::DuckRule {
        trigger: sf_audio::DuckTrigger::Bus(Bus::Voice),
        target: Bus::Music,
        depth_db: 8.0,
        attack_s: 0.25,
        release_s: 1.0,
    });
    let ear = app.world_mut().spawn((SpatialListener::new(0.2), GlobalTransform::default())).id();
    let far = Vec3::new(50.0, 0.0, 0.0);
    let speaker = app.world_mut().spawn((Transform::from_translation(far), GlobalTransform::from_translation(far))).id();
    play(&mut app, "line", SoundAt::Entity(speaker));
    app.update();
    assert!(cue_events(&mut app).is_empty(), "any other sound is culled");
    app.world_mut().write_message(PlayLine(PlaySound { cue: id("line"), at: SoundAt::Entity(speaker) }));
    app.update();
    assert_eq!(cue_events(&mut app), vec![id("rain")]);
    let gain = |app: &mut App| {
        let ear = app.world().get::<GlobalTransform>(ear).map(GlobalTransform::translation);
        let mixer = app.world().resource::<AudioMixer>().0.clone();
        let mut voices = app.world_mut().query::<(&Voice, &SpatialVoice, &GlobalTransform)>();
        let (v, s, at) = voices.single(app.world()).unwrap();
        voice_gain(&mixer, v, Some((s, at.translation())), ear)
    };
    let music = |app: &App| app.world().resource::<AudioMixer>().0.bus_gain(Bus::Music);
    assert!(gain(&mut app) <= 0.0 && (music(&app) - 1.0).abs() < 1e-6, "silent, and the music plays on");
    *app.world_mut().get_mut::<GlobalTransform>(ear).unwrap() = GlobalTransform::from_translation(far);
    app.update();
    assert!(gain(&mut app) > 0.0 && music(&app) < 0.9, "heard from near: {}", music(&app));
}

#[test]
fn voice_gain_follows_the_distance_curve() {
    let mixer = Mixer::default();
    let v = Voice { sound: id("x"), bus: Bus::Sfx, base: 0.5, level: 1.0, target: 1.0, looping: false };
    let s = SpatialVoice(Attenuation { min_m: 1.0, max_m: 11.0, rolloff: sf_audio::Rolloff::Linear });
    let ear = Some(Vec3::ZERO);
    assert!((voice_gain(&mixer, &v, None, ear) - 0.5).abs() < 1e-6);
    assert!((voice_gain(&mixer, &v, Some((&s, Vec3::new(6.0, 0.0, 0.0))), ear) - 0.25).abs() < 1e-6);
    assert!(voice_gain(&mixer, &v, Some((&s, Vec3::new(0.0, 0.0, 20.0))), ear).abs() < 1e-6);
    // No listener yet: unattenuated.
    assert!((voice_gain(&mixer, &v, Some((&s, Vec3::new(6.0, 0.0, 0.0))), None) - 0.5).abs() < 1e-6);
}

#[test]
fn ambience_beds_follow_layers_and_the_door() {
    let mut app = app();
    app.world_mut().resource_mut::<AmbienceLoops>().0.set_layer(
        "cell",
        vec![(id("rain"), 1.0, sf_audio::Space::Outdoor), (id("storm"), 0.5, sf_audio::Space::Indoor)],
    );
    app.update();
    assert_eq!(events(&mut app), vec![AudioEvent::LoopStart { sound: id("rain"), target: 1.0 }]);
    for _ in 0..4 {
        app.update();
    }
    assert!((level(&mut app, "rain").unwrap() - 1.0).abs() < 1e-5);
    // Go inside: the outdoor bed fades out and the indoor bed fades in.
    app.insert_resource(ListenerOutdoors(false));
    app.update();
    let ev = events(&mut app);
    for _ in 0..7 {
        app.update();
    }
    assert!(ev.contains(&AudioEvent::LoopStop { sound: id("rain") }), "{ev:?}");
    assert!(ev.contains(&AudioEvent::LoopStart { sound: id("storm"), target: 0.5 }), "{ev:?}");
    assert_eq!(level(&mut app, "rain"), None);
    assert!((level(&mut app, "storm").unwrap() - 0.5).abs() < 1e-5);
}

#[test]
fn music_requests_start_tracks() {
    let mut app = app();
    {
        let mut music = app.world_mut().resource_mut::<Music>();
        music.0.set_playlist("explore", vec!["Music/a.mp3".into()]);
        music.0.request(Some("explore"));
    }
    app.update();
    assert!(events(&mut app).contains(&AudioEvent::MusicStart { path: "Music/a.mp3".into() }));
    assert_eq!(app.world_mut().query::<&MusicVoice>().iter(app.world()).count(), 1);
    app.world_mut().resource_mut::<Music>().0.request(None);
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(app.world_mut().query::<&MusicVoice>().iter(app.world()).count(), 0);
}

#[test]
fn one_shot_sets_draw_on_the_ambience_bus_outdoors() {
    let mut app = app();
    app.world_mut().resource_mut::<OneShotSets>().0 =
        vec![OneShotSet { key: 7, interval_s: [0.4, 0.6], sounds: vec![(id("thunder"), 1.0)], volume: 0.5 }];
    let mut drawn = 0;
    for _ in 0..8 {
        app.update();
        drawn += events(&mut app).iter().filter(|e| **e == AudioEvent::OneShot { sound: id("thunder"), volume: 0.5, bus: Bus::Ambience }).count();
    }
    assert!(drawn >= 2, "{drawn}");
}

fn contact(body: u64, speed: f32, slide: f32, at: [f32; 3]) -> ContactSound {
    ContactSound(sf_audio::ContactSample { bodies: [Some(body), None], surfaces: [1, 0], impulse: speed * 0.3, speed, slide, at })
}

#[test]
fn contacts_play_hits_scaled_by_speed_and_slide_loops_that_follow() {
    let mut app = app();
    app.world_mut().resource_mut::<ContactAudio>().0.map.insert(
        Some(1),
        None,
        sf_audio::ImpactCues::impact(0.0, id("thunder")).with_slide(id("rain")),
    );
    // A hard hit and a soft one, two bodies: both play, the soft one quieter.
    app.world_mut().write_message(contact(1, 6.0, 0.0, [1.0, 0.0, 0.0]));
    app.world_mut().write_message(contact(2, 0.5, 0.0, [2.0, 0.0, 0.0]));
    app.update();
    assert_eq!(cue_events(&mut app), vec![id("thunder"), id("thunder")]);
    let mut bases: Vec<f32> = app.world_mut().query::<&Voice>().iter(app.world()).map(|v| v.base).collect();
    bases.sort_by(f32::total_cmp);
    assert!((bases[0] - 0.5 * 0.15).abs() < 1e-5 && (bases[1] - 0.5).abs() < 1e-5, "{bases:?}");
    // Resting contacts (g dt) are no hits.
    app.world_mut().write_message(contact(3, 0.16, 0.0, [0.0; 3]));
    app.update();
    assert!(cue_events(&mut app).is_empty());

    // A body slides: one loop voice at the contact, following it.
    app.world_mut().write_message(contact(4, 0.16, 3.0, [1.0, 0.0, 0.0]));
    app.update();
    assert_eq!(cue_events(&mut app), vec![id("rain")]);
    let mut slides = app.world_mut().query::<(&SlideVoice, &Voice, &Transform)>();
    let found: Vec<_> = slides.iter(app.world()).map(|(s, v, t)| (s.0, v.looping, t.translation)).collect();
    assert_eq!(found, vec![(4, true, Vec3::X)]);
    app.world_mut().write_message(contact(4, 0.16, 3.0, [2.0, 0.0, 0.0]));
    app.update();
    let found: Vec<_> = slides.iter(app.world()).map(|(_, v, t)| (v.level, t.translation)).collect();
    assert!(matches!(found[..], [(level, at)] if (level - 1.0).abs() < 1e-6 && at == Vec3::new(2.0, 0.0, 0.0)), "{found:?}");
    // It stops: the loop goes after its hold and fade (500 ms frames here).
    app.update();
    app.update();
    assert!(events(&mut app).contains(&AudioEvent::LoopStop { sound: id("rain") }));
    assert_eq!(slides.iter(app.world()).count(), 0);
}

#[test]
fn volumes_reach_the_mixer_and_voices() {
    let mut app = app();
    {
        let mut volumes = app.world_mut().resource_mut::<AudioVolumes>();
        volumes.0.set_level(Bus::Ambience, 0.5);
        volumes.0.set_muted(Bus::Music, true);
    }
    app.update();
    let mixer = app.world().resource::<AudioMixer>().0.clone();
    assert!((mixer.bus_gain(Bus::Ambience) - sf_audio::slider_to_gain(0.5)).abs() < 1e-7);
    assert!((mixer.bus_gain(Bus::Weather) - sf_audio::slider_to_gain(0.5)).abs() < 1e-7, "weather under ambience");
    assert!(mixer.bus_gain(Bus::Music) <= 0.0);
    assert!((mixer.bus_gain(Bus::Sfx) - 1.0).abs() < 1e-7);
}

#[test]
fn speech_ducks_the_music_bus_and_releases() {
    let mut app = app();
    app.world_mut().resource_mut::<AudioDucking>().0.add_rule(sf_audio::DuckRule {
        trigger: sf_audio::DuckTrigger::Bus(Bus::Voice),
        target: Bus::Music,
        depth_db: 8.0,
        attack_s: 0.25,
        release_s: 1.0,
    });
    let music = |app: &App| app.world().resource::<AudioMixer>().0.bus_gain(Bus::Music);
    app.update();
    assert!((music(&app) - 1.0).abs() < 1e-7, "nothing speaks");
    // A line of speech (a voice on the Voice bus): full duck within one 500 ms frame.
    let line = app
        .world_mut()
        .spawn(Voice { sound: id("rain"), bus: Bus::Voice, base: 1.0, level: 1.0, target: 1.0, looping: false })
        .id();
    app.update();
    assert!((music(&app) - sf_audio::db_to_gain(-8.0)).abs() < 1e-6, "{}", music(&app));
    // The line ends: released over 1 s (two frames).
    app.world_mut().despawn(line);
    app.update();
    assert!((music(&app) - sf_audio::db_to_gain(-4.0)).abs() < 1e-5, "{}", music(&app));
    app.update();
    assert!((music(&app) - 1.0).abs() < 1e-7);
}

/// A hit, frames in which nothing touches, the next hit as hard: heard again once the cooldown is over, not before.
#[test]
fn a_bounce_sounds_again_after_the_cooldown() {
    let mut app = app();
    app.world_mut().resource_mut::<ContactAudio>().0.map.insert(None, None, sf_audio::ImpactCues::impact(0.0, id("thunder")));
    app.world_mut().resource_mut::<ContactAudio>().0.params.cooldown_s = 1.2;
    let mut hit = |silent: usize| {
        for _ in 0..silent {
            app.update();
        }
        app.world_mut().write_message(contact(1, 4.0, 0.0, [0.0; 3]));
        app.update();
        cue_events(&mut app).len()
    };
    // Frames of half a second.
    assert_eq!([hit(0), hit(0), hit(2)], [1, 0, 1]);
}

/// What the player sets reaches the impacts: louder things only, and how many of them.
#[test]
fn overrides_reach_the_impacts() {
    use sf_tunables_bevy::{SetBy, SetTunable};
    let mut app = App::new();
    let bank = SoundBank([(id("thunder"), SoundFile { path: "thunder.wav".into(), volume: 0.5 })].into());
    app.add_plugins((TimePlugin, sf_tunables_bevy::TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(500)))
        .add_plugins(SfAudioPlugin { bank, playback: false, vfs: None });
    app.update();
    app.world_mut().resource_mut::<ContactAudio>().0.map.insert(None, None, sf_audio::ImpactCues::impact(0.0, id("thunder")));
    let heard = |app: &mut App, first: u64| {
        for body in first..first + 4 {
            app.world_mut().write_message(contact(body, 2.0, 0.0, [0.0; 3]));
        }
        app.update();
        cue_events(app).len()
    };
    let most = heard(&mut app, 1);
    let set = |app: &mut App, name: &str, value: &str| {
        app.world_mut().write_message(SetTunable { name: name.into(), value: value.into(), layer: SetBy::Console, note: None });
        app.update();
    };
    set(&mut app, "audio.impact.max_per_tick", "1");
    let one = heard(&mut app, 11);
    set(&mut app, "audio.impact.min_speed_mps", "3");
    assert_eq!((most > 1, one, heard(&mut app, 21)), (true, 1, 0));
    assert!(!app.world().resource::<ImpactsOn>().0, "off by itself");
    set(&mut app, "audio.impact.enabled", "true");
    assert!(app.world().resource::<ImpactsOn>().0);
}
