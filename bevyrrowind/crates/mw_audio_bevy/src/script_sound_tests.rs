//! What scripts play, through the game's own [`crate::add`]: made-up files, no sound card. A voice is its entity, a track its
//! [`AudioEvent`]; the end of a track or a line is told by hand.

use std::sync::Arc;
use std::time::Duration;

use bevy::MinimalPlugins;
use bevy_app::App;
use bevy_asset::{AssetApp, AssetPlugin, AssetServer, Assets, Handle};
use bevy_audio::{AudioPlayer, SpatialListener};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::TimeUpdateStrategy;
use bevy_transform::components::{GlobalTransform, Transform};
use mw_game_core::player::HOST_KEY;
use mw_rpg_bevy::dialogue::{ScriptMusic, ScriptSay};
use sf_ai::PerceptTarget;
use sf_ai::combat::{CombatMethod, CombatTarget};
use sf_ai_bevy::combat::AiCombat;
use sf_audio::{Bus, SoundBank};
use sf_audio_bevy::{AudioBank, AudioDucking, AudioEvent, Music, SfAudioPlugin, Sound, SpatialVoice, Voice};
use sf_character::CharacterState;
use sf_character_bevy::{Character, CharacterPlacement};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_vfs::{MemSource, Vfs};
use sf_world::PlacementId;

const ANNA: ActorKey = ActorKey(7);
const BERT: ActorKey = ActorKey(8);

fn app(on: bool) -> App {
    app_with(on, |_| {})
}

/// [`app`], with `more` added before the first frame.
fn app_with(on: bool, more: impl FnOnce(&mut App)) -> App {
    let files = ["music/explore/calm.mp3", "music/battle/blades.mp3", "music/special/fanfare.mp3", "sound/vo/a.mp3", "sound/vo/b.wav"];
    let src = files.iter().fold(MemSource::new("test"), |src, f| src.with(f, "no sound"));
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    sf_audio::register_kinds(&mut db).unwrap();
    let base = db.add_source("test", &[]);
    apply_record_file(&mut db, base, &mw_base::GAME.text("records/music.ron"), RecordFormat::Ron).unwrap();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin)).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)));
    app.add_message::<sf_anim_bevy::AnimEvent>();
    crate::add(&mut app, Some(Arc::new(db)), &Arc::new(Vfs::builder().mount(src).build()));
    more(&mut app);
    app.finish();
    app.cleanup();
    set(&mut app, "audio.music.battle", "true");
    set(&mut app, "audio.script.enabled", if on { "true" } else { "false" });
    app.update();
    app
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable { name: name.into(), value: value.into(), layer: SetBy::Console, note: None });
}

fn actor(app: &mut App, key: ActorKey) -> Entity {
    let character = Character::Record { kind: "npc".into(), id: RecordId::new("somebody"), state: CharacterState::default() };
    app.world_mut().spawn((character, CharacterPlacement(PlacementId(key.0)), Transform::default(), GlobalTransform::default())).id()
}

fn say(app: &mut App, speaker: Option<ActorKey>, path: &str) {
    app.world_mut().write_message(ScriptSay { speaker, path: path.into(), subtitle: String::new() });
}

fn stream(app: &mut App, path: &str) {
    app.world_mut().write_message(ScriptMusic { path: path.into() });
}

/// The voices that speak: sound, whose child, positional.
fn spoken(app: &mut App) -> Vec<(String, Option<Entity>, bool)> {
    let mut voices = app.world_mut().query::<(&Voice, Option<&ChildOf>, Has<SpatialVoice>)>();
    let voices = voices.iter(app.world()).filter(|(v, ..)| v.bus == Bus::Voice);
    voices.map(|(v, parent, spatial)| (v.sound.as_str().to_owned(), parent.map(ChildOf::parent), spatial)).collect()
}

fn started(app: &mut App) -> Vec<String> {
    let events = app.world_mut().resource_mut::<Messages<AudioEvent>>().drain().collect::<Vec<_>>();
    events.into_iter().filter_map(|e| if let AudioEvent::MusicStart { path } = e { Some(path) } else { None }).collect()
}

fn loaded() -> sf_save_bevy::LoadReport {
    sf_save_bevy::LoadReport {
        path: "a.save".into(),
        meta: sf_save_bevy::sf_save::SaveMeta::default(),
        migrated: Vec::new(),
        dormant: Vec::new(),
        passed_over: Vec::new(),
        skipped: Vec::new(),
        prepare: Duration::ZERO,
        apply: Duration::ZERO,
    }
}

fn music(app: &App) -> (Option<&str>, Option<&str>) {
    let music = &app.world().resource::<Music>().0;
    (music.playing(), music.playing_now())
}

#[test]
fn a_script_say_plays_on_its_speaker() {
    let mut app = app(true);
    let (anna, _) = (actor(&mut app, ANNA), actor(&mut app, BERT));
    say(&mut app, Some(ANNA), "sound/vo/a.mp3");
    app.update();
    assert_eq!(spoken(&mut app), [("voice/vo/a.mp3".into(), Some(anna), true)]);
    let depth = app.world().resource::<AudioDucking>().0.duck_db(Bus::Music);
    assert!(depth > 0.0, "the music steps back: {depth} dB");
    // Her line like any other: no idle chatter starts over it.
    #[cfg(feature = "dev")]
    assert!(app.world().get::<crate::voices::Speaking>(anna).is_some() && app.world().resource::<crate::voices::Director>().0.speaking(ANNA));
    // Nobody by that key is here, and no such file.
    say(&mut app, Some(ActorKey(99)), "sound/vo/a.mp3");
    say(&mut app, Some(BERT), "sound/vo/none.mp3");
    app.update();
    assert_eq!(spoken(&mut app).len(), 1);
}

#[test]
fn the_players_say_is_not_positional() {
    let mut app = app(true);
    say(&mut app, None, "sound/vo/a.mp3");
    app.update();
    assert_eq!(spoken(&mut app), [("voice/vo/a.mp3".into(), None, false)]);
}

#[test]
fn a_wav_name_finds_its_mp3() {
    let mut app = app(true);
    say(&mut app, None, "sound/vo/a.wav");
    stream(&mut app, "music/special/fanfare.wav");
    app.update();
    assert_eq!(app.world().resource::<AudioBank>().0.get(&RecordId::new("voice/vo/a.wav")).expect("known now").path, "sound/vo/a.mp3");
    assert_eq!(music(&app).1, Some("music/special/fanfare.mp3"));
}

#[test]
fn a_second_say_cuts_the_first() {
    let mut app = app(true);
    let (anna, bert) = (actor(&mut app, ANNA), actor(&mut app, BERT));
    say(&mut app, Some(ANNA), "sound/vo/a.mp3");
    app.update();
    say(&mut app, Some(BERT), "sound/vo/b.wav");
    say(&mut app, None, "sound/vo/b.wav");
    app.update();
    // The same file from two at once: a voice each, since a script may wait for either (no cap, as in OpenMW).
    assert_eq!(spoken(&mut app).len(), 3);
    // Her own last line of the frame, over the one she speaks; a missing file cuts nothing.
    for path in ["sound/vo/a.mp3", "sound/vo/b.wav", "sound/vo/none.wav"] {
        say(&mut app, Some(ANNA), path);
    }
    app.world_mut().entity_mut(bert).despawn();
    say(&mut app, None, "sound/vo/a.mp3");
    app.update();
    let mut now = spoken(&mut app);
    now.sort();
    assert_eq!(now, [("voice/vo/a.mp3".into(), None, false), ("voice/vo/b.wav".into(), Some(anna), true)]);
}

#[test]
fn stream_music_beats_a_fight() {
    let mut app = app(true);
    started(&mut app);
    stream(&mut app, "music/special/fanfare.mp3");
    app.update();
    assert_eq!(started(&mut app), ["music/special/fanfare.mp3"]);
    let target = CombatTarget { target: PerceptTarget::Player(HOST_KEY), since_tick: 0 };
    app.world_mut().spawn(AiCombat { target, method: CombatMethod::Engage, goal: WorldPos::default(), ring_m: 1.0, barked: false });
    app.world_mut().spawn(sf_death_bevy::Dead);
    stream(&mut app, "music/special/none.mp3");
    for _ in 0..50 {
        app.update();
        assert!(started(&mut app).is_empty());
    }
    assert_eq!(music(&app), (None, Some("music/special/fanfare.mp3")));
    let song = app.world().resource::<Music>().0.voices().next().expect("the track").0;
    app.world_mut().resource_mut::<Music>().0.finished(song);
    app.update();
    assert_eq!(music(&app).0, Some("death"), "once the track ended");
}

#[test]
fn off_nothing_a_script_plays_is_heard() {
    let mut app = app(false);
    say(&mut app, None, "sound/vo/a.mp3");
    stream(&mut app, "music/special/fanfare.mp3");
    app.update();
    assert!(spoken(&mut app).is_empty());
    assert_eq!(music(&app), (Some("explore"), None));
    // Live, both ways; what came while it was off is not made up for.
    set(&mut app, "audio.script.enabled", "true");
    app.update();
    assert_eq!(music(&app).1, None);
    stream(&mut app, "music/special/fanfare.mp3");
    say(&mut app, None, "sound/vo/a.mp3");
    app.update();
    assert!(music(&app).1.is_some() && spoken(&mut app).len() == 1);
    set(&mut app, "audio.script.enabled", "false");
    app.update();
    app.update();
    assert!(spoken(&mut app).is_empty());
    assert_eq!(music(&app), (Some("explore"), None));
}

/// Another game loaded, and the world left for the main menu.
#[test]
fn the_games_end_ends_them() {
    let mut app = app(true);
    for leave in [false, true] {
        say(&mut app, None, "sound/vo/a.mp3");
        stream(&mut app, "music/special/fanfare.mp3");
        app.update();
        assert!(music(&app).1.is_some() && spoken(&mut app).len() == 1);
        if leave {
            crate::end_script_sounds(app.world_mut());
        } else {
            app.world_mut().write_message(sf_save_bevy::LoadDone(Err(sf_save_bevy::LoadError::NotFound)));
            app.update();
            assert!(music(&app).1.is_some(), "a load that failed ends nothing");
            app.world_mut().write_message(sf_save_bevy::LoadDone(Ok(loaded())));
        }
        app.update();
        assert!(spoken(&mut app).is_empty(), "left: {leave}");
        assert_eq!(music(&app), (Some("explore"), None), "left: {leave}");
    }
}

/// The made-up global script `speech`: Anna says `first`, and when she is done `sound/vo/b.wav`, once.
fn speech(app: &mut App, first: &str) {
    let text = format!(
        "Begin speech\nif ( line == 0 )\nanna->Say \"{first}\" \"\"\nset line to 1\nelseif ( line == 1 )\n\
         if ( anna->SayDone == 1 )\nanna->Say \"vo\\b.wav\" \"\"\nset line to 2\nendif\nendif\nEnd\n"
    );
    mw_rpg_bevy::dialogue::add_script_alone(app, ("speech", &text), "line", (ANNA, "anna"));
}

/// How far `speech` is.
fn line(app: &App) -> Option<f32> {
    app.world().resource::<mw_rpg_bevy::dialogue::Rpg>().state.globals.get(&RecordId::new("line")).copied()
}

/// `SayDone`: a speech of two lines, several script ticks a frame. The second waits for the end of the first.
#[test]
fn a_scripts_next_line_waits_for_the_last() {
    let mut app = app_with(true, |app| speech(app, "vo\\a.mp3"));
    let anna = actor(&mut app, ANNA);
    // The switch is on from the first frame's end; the script starts over with Anna here.
    app.world_mut().resource_mut::<mw_rpg_bevy::dialogue::Rpg>().state.globals.insert(RecordId::new("line"), 0.0);
    for _ in 0..20 {
        app.update();
        assert_eq!(spoken(&mut app), [("voice/vo/a.mp3".into(), Some(anna), true)], "line {:?}", line(&app));
    }
    assert_eq!(line(&app), Some(1.0));
    let voice = app.world_mut().query_filtered::<Entity, With<Voice>>().iter(app.world()).next().unwrap();
    app.world_mut().entity_mut(voice).despawn();
    app.update();
    app.update();
    assert_eq!(spoken(&mut app), [("voice/vo/b.wav".into(), Some(anna), true)]);
    assert_eq!(line(&app), Some(2.0));
}

/// A speaker too far away to be heard speaks all the same, line by line; the player who walks up hears the rest.
#[test]
fn a_speech_out_of_earshot_takes_its_time() {
    let mut app = app_with(true, |app| speech(app, "vo\\a.mp3"));
    let far = Vec3::new(500.0, 0.0, 0.0);
    app.world_mut().spawn((SpatialListener::new(0.2), GlobalTransform::default()));
    let anna = actor(&mut app, ANNA);
    app.world_mut().entity_mut(anna).insert((Transform::from_translation(far), GlobalTransform::from_translation(far)));
    app.world_mut().resource_mut::<mw_rpg_bevy::dialogue::Rpg>().state.globals.insert(RecordId::new("line"), 0.0);
    for _ in 0..20 {
        app.update();
        assert_eq!(spoken(&mut app), [("voice/vo/a.mp3".into(), Some(anna), true)], "line {:?}", line(&app));
    }
    assert_eq!(line(&app), Some(1.0));
    assert!(app.world().resource::<AudioDucking>().0.duck_db(Bus::Music) <= 0.0, "nobody hears it: the music does not step back");
}

/// A voice that never ends (a lost sound device) holds its script for `audio.script.line_max_s`, no longer.
#[test]
fn a_voice_that_never_ends_lets_the_script_go_on() {
    let mut app = app_with(true, |app| speech(app, "vo\\a.mp3"));
    set(&mut app, "audio.script.line_max_s", "3");
    let anna = actor(&mut app, ANNA);
    app.world_mut().resource_mut::<mw_rpg_bevy::dialogue::Rpg>().state.globals.insert(RecordId::new("line"), 0.0);
    // 100 ms a frame.
    for _ in 0..25 {
        app.update();
    }
    assert_eq!(line(&app), Some(1.0), "still waits");
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(line(&app), Some(2.0));
    assert_eq!(spoken(&mut app), [("voice/vo/b.wav".into(), Some(anna), true)]);
}

/// What the game's own loader makes of a file.
fn load(name: &str, bytes: Vec<u8>) -> Sound {
    let vfs = Arc::new(Vfs::builder().mount(MemSource::new("test").with(name, bytes)).build());
    let mut app = App::new();
    app.register_asset_source(bevy_asset::io::AssetSourceId::Default, sf_vfs::bevy::asset_source(vfs));
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.add_plugins(SfAudioPlugin { bank: SoundBank::default(), playback: true, vfs: None });
    app.finish();
    app.cleanup();
    let sound: Handle<Sound> = app.world().resource::<AssetServer>().load(name.to_owned());
    for _ in 0..10_000 {
        app.update();
        if let Some(sound) = app.world().resource::<Assets<Sound>>().get(&sound) {
            return sound.clone();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("{name} did not load");
}

/// `frames` silent frames of an mp3, 128 kbit/s at 44.1 kHz: 26 ms each. No table of contents.
fn mp3(frames: usize) -> Vec<u8> {
    let mut frame = vec![0xFF, 0xFB, 0x90, 0x00];
    frame.resize(417, 0);
    frame.repeat(frames)
}

/// With a file that says how long it is, a voice that never ends holds its script that long and `audio.script.overtime_s`.
#[test]
fn a_lines_length_is_its_files() {
    let sound = load("sound/vo/a.mp3", mp3(100));
    let length = sound.length().expect("known").as_secs_f32();
    assert!((length - 2.61).abs() < 0.1, "{length} s");
    let mut app = app_with(true, |app| speech(app, "vo\\a.mp3"));
    set(&mut app, "audio.script.overtime_s", "1");
    // The files without an asset server: nothing here takes a voice that never starts away.
    let mut sounds = Assets::<Sound>::default();
    let player = AudioPlayer(sounds.add(sound));
    app.insert_resource(sounds);
    actor(&mut app, ANNA);
    app.world_mut().resource_mut::<mw_rpg_bevy::dialogue::Rpg>().state.globals.insert(RecordId::new("line"), 0.0);
    app.update();
    let voice = app.world_mut().query_filtered::<Entity, With<Voice>>().single(app.world()).unwrap();
    app.world_mut().entity_mut(voice).insert(player);
    for _ in 0..31 {
        app.update();
    }
    assert_eq!(line(&app), Some(1.0), "still waits after 3.2 s");
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(line(&app), Some(2.0), "not `line_max_s`, 120 s");
}

/// A line nobody will hear holds no script: the switch off, no such file, the speaker not here.
#[test]
fn a_script_never_waits_for_a_line_that_does_not_play() {
    for (on, first, here) in [(false, "vo\\a.mp3", true), (true, "vo\\none.mp3", true), (true, "vo\\a.mp3", false)] {
        let mut app = app_with(on, |app| speech(app, first));
        if here {
            actor(&mut app, ANNA);
        }
        app.world_mut().resource_mut::<mw_rpg_bevy::dialogue::Rpg>().state.globals.insert(RecordId::new("line"), 0.0);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(line(&app), Some(2.0), "on {on}, {first}, here {here}");
    }
}

/// Without a script's sound none of the systems runs; each cause wakes all four in its own frame, a line as long as it plays.
#[test]
fn at_rest_nothing_runs_and_each_cause_wakes_it_at_once() {
    use crate::counts::runs;
    let mut app = app(true);
    actor(&mut app, ANNA);
    let systems = crate::script_sound::resting();
    let all = systems.len();
    let rest = |app: &mut App| assert_eq!(runs(app, &systems, 100, |_, _| {}), 0);
    // `all` in the frame of `cause`, nothing after it.
    let once = |app: &mut App, cause: &dyn Fn(&mut App)| {
        assert_eq!(runs(app, &systems, 1, |app, _| cause(app)), all);
        rest(app);
    };
    // The frame that tells everybody a line could be waited for has been.
    assert_eq!(app.world().resource::<mw_rpg_bevy::dialogue::ScriptLines>().0.as_ref().map(std::collections::BTreeSet::len), Some(0));
    rest(&mut app);
    once(&mut app, &|app| stream(app, "music/special/fanfare.mp3"));
    assert_eq!(music(&app).1, Some("music/special/fanfare.mp3"));
    once(&mut app, &|app| {
        app.world_mut().write_message(sf_save_bevy::LoadDone(Ok(loaded())));
    });
    assert_eq!(music(&app).1, None);
    once(&mut app, &|app| say(app, Some(ANNA), "sound/vo/none.mp3"));
    once(&mut app, &|app| set(app, "audio.script.enabled", "false"));
    assert_eq!(app.world().resource::<mw_rpg_bevy::dialogue::ScriptLines>().0, None);
    once(&mut app, &|app| set(app, "audio.script.enabled", "true"));

    assert_eq!(runs(&mut app, &systems, 1, |app, _| say(app, Some(ANNA), "sound/vo/a.mp3")), all);
    assert_eq!(runs(&mut app, &systems, 20, |_, _| {}), 20 * all, "while she speaks");
    let voice = app.world_mut().query_filtered::<(Entity, &Voice), With<ChildOf>>().iter(app.world()).find(|(_, v)| v.bus == Bus::Voice).unwrap().0;
    app.world_mut().despawn(voice);
    assert_eq!(runs(&mut app, &systems, 1, |_, _| {}), all, "the scripts are told that she is done");
    assert_eq!(app.world().resource::<mw_rpg_bevy::dialogue::ScriptLines>().0.as_ref().map(std::collections::BTreeSet::len), Some(0));
    rest(&mut app);
}
