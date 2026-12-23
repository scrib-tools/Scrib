//! The music through the game's own [`crate::add`]: made-up tracks and moods, no sound card. A track starts as an
//! [`AudioEvent`]; its end is told by hand.

use std::sync::Arc;
use std::time::Duration;

use bevy::MinimalPlugins;
use bevy_app::App;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_time::TimeUpdateStrategy;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_game_core::player::HOST_KEY;
use sf_ai::PerceptTarget;
use sf_ai::combat::{CombatMethod, CombatTarget};
use sf_ai_bevy::combat::AiCombat;
use sf_audio_bevy::{AudioEvent, Music, MusicVoice};
use sf_controller_bevy::{Dormant, Held};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_vfs::{MemSource, Vfs};

/// Seconds a frame.
const FRAME_S: f32 = 1.0;

fn mood(id: &str, value: &str) -> String {
    format!("define(kind: \"sf.audio.music\", id: \"{id}\", value: ({value})),")
}

/// The shipped file with `more` moods.
fn records(more: &str) -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    sf_audio::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for text in [mw_base::GAME.text("records/music.ron"), format!("[{more}]")] {
        let outcome = apply_record_file(&mut db, src, &text, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    Arc::new(db)
}

fn app(on: bool) -> App {
    let files = ["explore/calm1", "explore/calm2", "battle/blades1", "battle/blades2", "special/mw_death", "tavern/fiddle"];
    let src = files.iter().fold(MemSource::new("test"), |src, f| src.with(&format!("music/{f}.mp3"), "no sound"));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin)).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(FRAME_S)));
    app.add_message::<sf_anim_bevy::AnimEvent>();
    crate::add(&mut app, Some(records("")), &Arc::new(Vfs::builder().mount(src).build()));
    app.finish();
    app.cleanup();
    set(&mut app, "audio.music.battle", if on { "true" } else { "false" });
    app.update();
    app
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable { name: name.into(), value: value.into(), layer: SetBy::Console, note: None });
}

fn fighter(app: &mut App, target: PerceptTarget) -> Entity {
    let target = CombatTarget { target, since_tick: 0 };
    app.world_mut().spawn(AiCombat { target, method: CombatMethod::Engage, goal: WorldPos::default(), ring_m: 1.0, barked: false }).id()
}

const PLAYER: PerceptTarget = PerceptTarget::Player(HOST_KEY);

fn seconds(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn playing(app: &App) -> Option<&str> {
    app.world().resource::<Music>().0.playing()
}

/// The tracks started since the last call.
fn started(app: &mut App) -> Vec<String> {
    let events = app.world_mut().resource_mut::<Messages<AudioEvent>>().drain().collect::<Vec<_>>();
    events.into_iter().filter_map(|e| if let AudioEvent::MusicStart { path } = e { Some(path) } else { None }).collect()
}

/// The newest track reaches its end.
fn track_ends(app: &mut App) {
    let newest = app.world_mut().query::<&MusicVoice>().iter(app.world()).map(|v| v.0).max().expect("a track plays");
    app.world_mut().resource_mut::<Music>().0.finished(newest);
}

#[test]
fn a_fight_starts_and_ends_battle_music() {
    let mut app = app(true);
    assert_eq!(playing(&app), Some("explore"));
    started(&mut app);
    let foe = fighter(&mut app, PLAYER);
    app.update();
    assert_eq!(playing(&app), Some("battle"));
    assert!(started(&mut app)[0].starts_with("music/battle/"));
    app.world_mut().entity_mut(foe).remove::<AiCombat>();
    seconds(&mut app, 4);
    assert_eq!(playing(&app), Some("battle"), "held");
    seconds(&mut app, 3);
    assert_eq!(playing(&app), Some("explore"));
}

#[test]
fn off_nothing_but_the_explore_music_plays() {
    let mut app = app(false);
    fighter(&mut app, PLAYER);
    app.world_mut().spawn(sf_death_bevy::Dead);
    seconds(&mut app, 3);
    assert_eq!(playing(&app), Some("explore"));
    // Live, both ways.
    set(&mut app, "audio.music.battle", "true");
    app.update();
    assert_eq!(playing(&app), Some("death"));
    set(&mut app, "audio.music.battle", "false");
    app.update();
    assert_eq!(playing(&app), Some("explore"));
}

/// They keep their [`AiCombat`]: nobody decides for them any more.
#[test]
fn a_dead_or_dormant_enemy_ends_it() {
    for dormant in [true, false] {
        let mut app = app(true);
        let foe = fighter(&mut app, PLAYER);
        app.update();
        assert_eq!(playing(&app), Some("battle"));
        if dormant {
            app.world_mut().entity_mut(foe).insert(Dormant);
        } else {
            app.world_mut().entity_mut(foe).insert(Held); // what a corpse gets
        }
        seconds(&mut app, 7);
        assert_eq!(playing(&app), Some("explore"), "dormant: {dormant}");
        assert!(app.world().get::<AiCombat>(foe).is_some());
    }
}

#[test]
fn npcs_fighting_each_other_do_not() {
    let mut app = app(true);
    fighter(&mut app, PerceptTarget::Actor(ActorKey(7)));
    seconds(&mut app, 2);
    assert_eq!(playing(&app), Some("explore"));
}

#[test]
fn player_death_plays_once() {
    let mut app = app(true);
    fighter(&mut app, PLAYER);
    app.world_mut().spawn(sf_death_bevy::Dead);
    started(&mut app);
    app.update();
    assert_eq!(started(&mut app), ["music/special/mw_death.mp3"], "over the fight's");
    track_ends(&mut app);
    let mut next = Vec::new();
    for _ in 0..10 {
        app.update();
        next.extend(started(&mut app));
    }
    assert!(next.len() == 1 && next[0].starts_with("music/battle/"), "{next:?}");
}

/// One more mood is one more record, taken while the game runs.
#[test]
fn a_record_adds_a_mood() {
    let mut app = app(true);
    app.insert_resource(LiveRecords(records(&mood("inn", "folders: [\"music/tavern\"], priority: 5"))));
    started(&mut app);
    app.update();
    assert_eq!(playing(&app), Some("inn"));
    assert_eq!(started(&mut app), ["music/tavern/fiddle.mp3"]);
    fighter(&mut app, PLAYER);
    app.update();
    assert_eq!(playing(&app), Some("battle"), "its priority is higher");
}

#[test]
fn the_hold_is_live() {
    let mut app = app(true);
    set(&mut app, "audio.music.battle_hold_s", "0");
    set(&mut app, "audio.music.crossfade_s", "8");
    let foe = fighter(&mut app, PLAYER);
    app.update();
    assert_eq!(playing(&app), Some("battle"));
    app.world_mut().despawn(foe);
    app.update();
    assert_eq!(playing(&app), Some("explore"), "no hold");
    let newest = app.world().resource::<Music>().0.voices().last().expect("a voice").1;
    assert!((newest - FRAME_S / 8.0).abs() < 1e-3, "the slow crossfade: {newest}");
}
