//! What a shot sounds like, from the drawn bow on, by made-up records (superfargoth combat-delivery.md "Sounds of a shot"). The engine's
//! half (surfaces, the cap on loops, unknown cues, rest) is tested in `sf_audio_bevy::flight`.

use bevy_ecs::message::Messages;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_audio_bevy::flight::{FlightAudioPlugin, FlightLoop, FlightSound};
use sf_audio_bevy::sf_audio::{SoundBank, SoundFile};
use sf_audio_bevy::{AudioEvent, PlaySound, SfAudioPlugin, SoundAt};
use sf_combat_bevy::HitFeelCue;

use super::*;

pub(crate) const BY_TYPE: &str =
    r#"[define(kind: "sf.audio.flight", id: "arrow", value: (release: "twang", loop: "whirr", world: { "default": "tock" }))]"#;

/// The game's sounds with a few made-up ones, no sound card.
pub(crate) fn add(app: &mut App) {
    let file = |s: &str| (RecordId::new(s), SoundFile { path: format!("{s}.wav"), volume: 1.0 });
    let bank = SoundBank(["twang", "whirr", "tock", "own_twang", "own_tock", "shot_ground"].map(file).into());
    app.add_plugins((SfAudioPlugin { bank, playback: false, vfs: None }, FlightAudioPlugin));
}

/// The records as a dev build has them after `files` were saved, one mod each.
pub(crate) fn save(app: &mut App, files: &[&str]) {
    let mut db = RecordDb::over(app.world().resource::<ItemRecords>().0.clone());
    for (i, text) in files.iter().enumerate() {
        let src = db.add_source(format!("mod{i}"), &[]);
        let outcome = sf_records::apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    app.insert_resource(LiveRecords(Arc::new(db)));
}

pub(crate) fn loops(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&FlightLoop>().iter(world).count()
}

/// An archer; `wall`: 6 m before a wall, else before the fighter.
fn archer(files: &[&str], wall: bool) -> Rig {
    let mut rig = Rig::with(true, "blunt_twig", |app, _| add(app));
    save(&mut rig.app, files);
    if wall {
        let target = rig.target;
        rig.app.world_mut().despawn(target);
        rig.app.insert_resource(Yard(Some(6.0)));
    }
    rig
}

/// A full shot until long after its end: the cues, and the hits that hit feel answers.
fn shot(rig: &mut Rig) -> (Vec<String>, Vec<Entity>) {
    let mut heard = (Vec::new(), Vec::new());
    let mut listen = |rig: &mut Rig, n: usize| {
        for _ in 0..n {
            rig.ticks(1);
            let world = rig.app.world_mut();
            let told = world.resource_mut::<Messages<AudioEvent>>().drain().collect::<Vec<_>>();
            heard.0.extend(told.into_iter().filter_map(|e| if let AudioEvent::Cue { cue, .. } = e { Some(cue.as_str().to_owned()) } else { None }));
            heard.1.extend(world.resource_mut::<Messages<HitFeelCue>>().drain().map(|c| c.defender));
        }
    };
    let body = rig.body;
    rig.app.world_mut().get_mut::<PlayerInput>(body).unwrap().sampler.press(ActionClass::Light);
    listen(rig, 90);
    rig.app.world_mut().get_mut::<PlayerInput>(body).unwrap().sampler.release(ActionClass::Light);
    listen(rig, 110);
    assert_eq!((rig.flying(), loops(&mut rig.app)), (0, 0));
    heard
}

#[test]
fn an_arrow_sounds_by_its_own_record_then_by_its_type_as_last_saved() {
    let mut rig = archer(&[BY_TYPE], true);
    assert_eq!(shot(&mut rig).0, ["twang", "tock"], "its type's");
    let patch = r#"[patch(kind: "sf.audio.flight", id: "arrow", set: { "world.default": "own_tock" })]"#;
    save(&mut rig.app, &[BY_TYPE, patch]);
    assert_eq!(shot(&mut rig).0, ["twang", "own_tock"], "a patch counts at the next shot");
    let own = r#"[define(kind: "sf.audio.flight", id: "blunt_twig", value: (release: "own_twang"))]"#;
    save(&mut rig.app, &[BY_TYPE, own]);
    assert_eq!(shot(&mut rig).0, ["own_twang"], "its own, all of it");
}

#[test]
fn the_release_is_the_shooters_and_the_loop_ends_with_a_clear() {
    let mut rig = archer(&[BY_TYPE], true);
    rig.app.insert_resource(Yard(None));
    rig.app.world_mut().resource_mut::<Messages<PlaySound>>().clear();
    let (mut asked, body) = (Vec::new(), rig.body);
    rig.app.world_mut().get_mut::<PlayerInput>(body).unwrap().sampler.press(ActionClass::Light);
    for i in 0..102 {
        if i == 90 {
            rig.app.world_mut().get_mut::<PlayerInput>(body).unwrap().sampler.release(ActionClass::Light);
        }
        rig.ticks(1);
        asked.extend(rig.app.world_mut().resource_mut::<Messages<PlaySound>>().drain());
    }
    assert_eq!(asked, [PlaySound { cue: RecordId::new("twang"), at: SoundAt::Entity(body) }]);
    assert_eq!((rig.flying(), loops(&mut rig.app)), (1, 1));
    rig.app.world_mut().write_message(ClearProjectiles);
    rig.ticks(1);
    assert_eq!((rig.flying(), loops(&mut rig.app)), (0, 0));
}

/// The struck body is hit feel's: it is told of the hit once (`play_hit_sounds` plays that), and no wall sounds.
#[test]
fn a_hit_on_a_body_is_hit_feels_alone() {
    let mut rig = archer(&[BY_TYPE], false);
    let target = rig.target;
    assert_eq!(shot(&mut rig), (vec!["twang".to_owned()], vec![target]));
    assert!(rig.lost() > 0.0);
}

/// The file as it ships: an arrow is heard where it strikes, its bow by the clip alone, and nothing hums in the air.
#[test]
fn the_shipped_records_let_an_arrow_strike() {
    let mut rig = archer(&[&mw_base::GAME.text("records/flight_sounds.ron")], true);
    assert_eq!(shot(&mut rig).0, ["shot_ground"]);
    assert_eq!(loops(&mut rig.app), 0);
}
