//! The sounds a shooter's clips name, through the game's own [`crate::add`]: made-up sounds, no sound card.

use std::sync::Arc;
use std::time::Duration;

use bevy::MinimalPlugins;
use bevy_app::App;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_time::TimeUpdateStrategy;
use mw_combat::weapon_classes::WeaponClass;
use mw_player_bevy::PlayerClips;
use mw_player_bevy::combat::{ArmedClass, PlayerCombat, StanceClips, Wielded};
use sf_anim::EventEdge;
use sf_anim_bevy::AnimEvent;
use sf_anim_graph::MontageId;
use sf_audio::{SoundFile, SoundGroup};
use sf_audio_bevy::{AudioBank, AudioCues, AudioEvent};
use sf_character_bevy::ViewArms;
use sf_records::RecordId;
use sf_tunables_bevy::TunablesPlugin;
use sf_vfs::Vfs;

use crate::clip_sounds::anim_sounds;
use crate::counts::{of, runs};

/// The game's sounds with the shipped classes, the launchers with their own sheet; `zorp_pull` is a sound of a mod's clip.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin)).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(20)));
    app.add_message::<AnimEvent>();
    crate::add(&mut app, None, &Arc::new(Vfs::builder().build()));
    let clips = PlayerClips::default();
    let sword = sf_combat::load(&mw_combat::SWORD_1H, &|_: &str| Some(0.8)).unwrap();
    let own = |row: &WeaponClass| sf_combat::compile(&clips.files.sheet(&clips.files.movesets[&row.sheet]).unwrap(), &|_| Some(1.4)).unwrap();
    let sheet = |row: &WeaponClass| if row.launcher() { own(row) } else { sword.clone() };
    let classes = clips.files.classes.rows().map(|row| ArmedClass { row: row.clone(), sheet: sheet(row), clips: StanceClips::default() }).collect();
    let world = app.world_mut();
    world.insert_resource(PlayerCombat { sheet: None, classes });
    let pull = RecordId::new("zorp_pull");
    world.resource_mut::<AudioBank>().0.0.insert(pull.clone(), SoundFile { path: "zorp_pull.wav".into(), volume: 1.0 });
    world.resource_mut::<AudioCues>().0.insert(pull.clone(), SoundGroup::of([pull]));
    app.finish();
    app.cleanup();
    app.update();
    app
}

/// A body with a weapon of the class that holds `kind`, its animator below its avatar, and first-person arms beside that.
fn body(app: &mut App, kind: &str) -> [Entity; 3] {
    let class = app.world().resource::<PlayerCombat>().class_of(kind, true);
    let world = app.world_mut();
    let body = world.spawn(Wielded { weapon: None, class }).id();
    let avatar = world.spawn(ChildOf(body)).id();
    let arms = world.spawn((ViewArms { of: avatar, layers: bevy_camera::visibility::RenderLayers::default() }, ChildOf(body))).id();
    [body, world.spawn(ChildOf(avatar)).id(), world.spawn(ChildOf(arms)).id()]
}

fn key(animator: Entity, montage: bool) -> AnimEvent {
    AnimEvent {
        entity: animator,
        id: 0,
        name: Arc::from(mw_anim::events::SOUND),
        payload: Some(Arc::from("Zorp_Pull")),
        edge: EventEdge::Point,
        // Its first frame: the clip has hardly begun to blend in.
        weight: 0.05,
        montage: montage.then_some(MontageId(1)),
    }
}

/// What is heard in the frame after `events`.
fn heard(app: &mut App, events: Vec<AnimEvent>) -> Vec<String> {
    app.world_mut().resource_mut::<Messages<AudioEvent>>().clear();
    app.world_mut().write_message_batch(events);
    app.update();
    let told: Vec<_> = app.world_mut().resource_mut::<Messages<AudioEvent>>().drain().collect();
    told.into_iter().filter_map(|e| if let AudioEvent::Cue { cue, .. } = e { Some(cue.as_str().to_owned()) } else { None }).collect()
}

#[test]
fn a_shooters_clip_sounds_once_and_a_blades_does_not() {
    let mut app = app();
    for kind in ["bow", "crossbow", "thrown"] {
        let [_, animator, arms] = body(&mut app, kind);
        assert_eq!(heard(&mut app, vec![key(animator, true)]), ["zorp_pull"], "{kind}");
        assert_eq!(heard(&mut app, vec![key(animator, true), key(arms, true)]), ["zorp_pull"], "{kind}: with its first-person arms still one");
        assert_eq!(heard(&mut app, vec![key(animator, false)]), [""; 0], "{kind}: a walk's keys are not a move's");
    }
    let [blade, animator, _] = body(&mut app, "long_blade_1h");
    assert_eq!(heard(&mut app, vec![key(animator, true)]), [""; 0], "a blade");
    app.world_mut().entity_mut(blade).remove::<Wielded>();
    assert_eq!(heard(&mut app, vec![key(animator, true)]), [""; 0], "nobody armed");
}

/// The switch `mw.combat.ranged.enabled` off: the bow is of the default class and plays the sword's sheet.
#[test]
fn a_bow_that_strikes_as_a_sword_stays_silent() {
    let mut app = app();
    let [bow, animator, _] = body(&mut app, "bow");
    let class = app.world().resource::<PlayerCombat>().class_of("bow", false);
    app.world_mut().get_mut::<Wielded>(bow).unwrap().class = class;
    assert_eq!(heard(&mut app, vec![key(animator, true)]), [""; 0]);
}

#[test]
fn it_runs_for_an_animators_word_alone() {
    let mut app = app();
    let [_, animator, _] = body(&mut app, "bow");
    app.update();
    assert_eq!(runs(&mut app, &[of(anim_sounds)], 100, |_, _| {}), 0);
    let told = runs(&mut app, &[of(anim_sounds)], 100, |app, i| {
        if i == 3 {
            app.world_mut().write_message(key(animator, true));
        }
    });
    assert_eq!(told, 1);
}
