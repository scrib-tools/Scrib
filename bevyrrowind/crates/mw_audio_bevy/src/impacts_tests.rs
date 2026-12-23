//! What things sound like when they hit each other, through the game's own [`crate::add`]: made-up sounds, no sound card. The
//! contacts are told by hand; that a falling body reports one is tested in `sf_audio_bevy` and `mw_exterior_bevy`.

use std::sync::Arc;
use std::time::Duration;

use bevy::MinimalPlugins;
use bevy_app::App;
use bevy_ecs::message::Messages;
use bevy_time::TimeUpdateStrategy;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_audio::{ContactSample, SoundFile};
use sf_audio_bevy::physics::PhysicsAudioPlugin;
use sf_audio_bevy::{AudioBank, AudioEvent, ContactSound};
use sf_controller_bevy::Surfaces;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::TunablesPlugin;
use sf_vfs::Vfs;

fn records(text: &str) -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    sf_audio::register_kinds(&mut db).unwrap();
    let base = db.add_source("test", &[]);
    let outcome = apply_record_file(&mut db, base, text, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    Arc::new(db)
}

fn app(text: &str) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin)).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(500)));
    app.add_message::<sf_anim_bevy::AnimEvent>();
    // A surface the world named before the sounds came: its id stays.
    app.init_resource::<Surfaces>();
    app.world_mut().resource_mut::<Surfaces>().0.id("moss");
    crate::add(&mut app, Some(records(text)), &Arc::new(Vfs::builder().build()));
    for sound in ["thud", "clank", "squelch"] {
        let file = SoundFile { path: format!("{sound}.wav"), volume: 1.0 };
        app.world_mut().resource_mut::<AudioBank>().0.0.insert(RecordId::new(sound), file);
    }
    app.finish();
    app.cleanup();
    app.update();
    app
}

/// Something made of `surface` hits something nameless: what is heard.
fn hit(app: &mut App, surface: &str) -> Vec<String> {
    let id = app.world_mut().resource_mut::<Surfaces>().0.id(surface).0;
    let sample = ContactSample { bodies: [Some(1), None], surfaces: [id, 0], impulse: 5.0, speed: 5.0, slide: 0.0, at: [0.0; 3] };
    app.world_mut().write_message(ContactSound(sample));
    app.update();
    let told = app.world_mut().resource_mut::<Messages<AudioEvent>>().drain().collect::<Vec<_>>();
    told.into_iter().filter_map(|e| if let AudioEvent::Cue { cue, .. } = e { Some(cue.as_str().to_owned()) } else { None }).collect()
}

#[test]
fn the_game_adds_impact_sounds() {
    let mut app = app(
        r#"[
            define(kind: "sf.audio.impact", id: "default", value: (hits: [(0.0, "thud")])),
            define(kind: "sf.audio.impact", id: "gong", value: (hits: [(0.0, "clank")])),
        ]"#,
    );
    assert!(app.is_plugin_added::<PhysicsAudioPlugin>(), "the physics' contacts are heard");
    assert_eq!([hit(&mut app, "gong"), hit(&mut app, "moss"), hit(&mut app, "default")], [["clank"], ["thud"], ["thud"]]);
    // A saved file: another sound, one more surface.
    let saved = r#"[
        define(kind: "sf.audio.impact", id: "gong", value: (hits: [(0.0, "squelch")])),
        define(kind: "sf.audio.impact", id: "moss", value: (hits: [(0.0, "clank")])),
    ]"#;
    app.insert_resource(LiveRecords(records(saved)));
    app.update();
    assert_eq!([hit(&mut app, "gong"), hit(&mut app, "moss")], [["squelch"], ["clank"]]);
    assert!(hit(&mut app, "default").is_empty(), "its record is gone");
}
