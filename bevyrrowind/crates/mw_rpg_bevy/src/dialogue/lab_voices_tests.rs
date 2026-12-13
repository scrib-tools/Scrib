//! The reachability proof of owner check DJ-7 on the real install: every talk-lab NPC is a record
//! with a voiced Hello, Thief and Attack line on the compiled Voice rules; the lab keys make the NPC
//! nearest the player (and only it) say them, subtitle shown; a second press inside the concept gap
//! says nothing.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::{GlobalTransform, Transform};
use mw_game_core::player::PlayerBody;
use mw_install::MorrowindInstall;
use sf_character::CharacterState;
use sf_character_bevy::Character;
use sf_records::RecordDb;
use sf_rpg::ActorKey;
use sf_rpg::barks::{BarkCue, BarkLine, BarkUrgency};
use sf_rpg::rules::DialogueTick;
use sf_ui_bevy::Toasts;
use tes3::esp::Npc;

use super::{ATTACK, THIEF, cue_of};
use crate::dialogue::barks::GREET;
use crate::dialogue::checks::LabCommand;
use crate::dialogue::{Rpg, barks, id, key};

const HZ: f64 = 60.0;

/// The `Random100` roll the test stands on (any value Main can set that most lines accept).
const RANDOM100: f32 = 50.0;

/// The level file's actors and spawns.
static TALK_LAB: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("levels/talk-lab.ron"));

#[derive(Resource, Default)]
struct Heard(Vec<BarkLine>);

fn hear(mut lines: MessageReader<BarkLine>, mut heard: ResMut<Heard>) {
    heard.0.extend(lines.read().cloned());
}

/// The level's cast: (record id, spawn position).
fn cast() -> Vec<(String, [f32; 3])> {
    TALK_LAB
        .lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("(id: \"")?;
            let (npc, rest) = rest.split_once('"')?;
            let spawn = rest.split("spawn: \"").nth(1)?.split('"').next()?;
            Some((npc.to_owned(), spawn_at(spawn)))
        })
        .collect()
}

/// A spawn's `at` in the level file, by name.
fn spawn_at(name: &str) -> [f32; 3] {
    let line = TALK_LAB.lines().find(|l| l.contains(&format!("(name: \"{name}\", at: ("))).expect("the spawn");
    let inner = line.split("at: (").nth(1).and_then(|r| r.split(')').next()).expect("its position");
    let v: Vec<f32> = inner.split(',').map(|n| n.trim().parse().expect("a number")).collect();
    [v[0], v[1], v[2]]
}

#[test]
fn the_lab_keys_map_to_the_thief_and_attack_voices() {
    assert_eq!(cue_of(LabCommand::Thief), Some((THIEF, BarkUrgency::Reaction)));
    assert_eq!(cue_of(LabCommand::Attack), Some((ATTACK, BarkUrgency::Combat)));
    assert_eq!(cue_of(LabCommand::Chat), None);
    let cast = cast();
    assert_eq!(cast.len(), 5, "{cast:?}");
    assert!(cast.iter().any(|(npc, _)| npc == "imperial guard"));
}

fn real_db() -> Option<Arc<RecordDb>> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    Some(Arc::new(mw_records::load(&vfs, &install.game_files()).unwrap().db))
}

/// The barks host with the lab's cast on their spawns and the player's body 3 m in front of
/// `near` (on the lane side, +z).
fn app(db: Arc<RecordDb>, near: usize) -> (App, Vec<(String, ActorKey)>) {
    let mut rpg = Rpg::new_at(db, 60.0).expect("the rule DB loads");
    // The game's `Main` script sets `Random100 to Random, 101` every frame (global scripts are not
    // run here); most Voice INFOs filter on it (a Redguard woman's Attack lines all need >= 5).
    rpg.state.globals.insert(id("random100"), RANDOM100);
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / HZ)))
        .insert_resource(Time::<Fixed>::from_hz(HZ));
    barks::add(&mut app);
    super::add(&mut app);
    let cast = cast();
    let keys = cast
        .iter()
        .map(|(npc, at)| {
            let t = Transform::from_xyz(at[0], at[1], at[2]);
            let character = Character::Record { kind: "npc".into(), id: id(npc), state: CharacterState::default() };
            let e = app.world_mut().spawn((character, t, GlobalTransform::from(t))).id();
            let k = key(e, None);
            assert!(rpg.add_actor(k, &id(npc), "Seyda Neen"), "{npc}");
            (npc.clone(), k)
        })
        .collect();
    let at = cast[near].1;
    let body = Transform::from_xyz(at[0], at[1], at[2] + 3.0);
    app.world_mut().spawn((PlayerBody, body, GlobalTransform::from(body)));
    app.init_resource::<Toasts>().init_resource::<Heard>().insert_resource(rpg).add_systems(Update, hear);
    app.update();
    (app, keys)
}

/// Updates `secs` of game time (toasts fresh); returns the lines said meanwhile.
fn run(app: &mut App, secs: f64) -> Vec<BarkLine> {
    app.world_mut().resource_mut::<Heard>().0.clear();
    app.insert_resource(Toasts::default());
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few seconds of ticks")]
    for _ in 0..(secs * HZ) as u32 {
        app.update();
    }
    std::mem::take(&mut app.world_mut().resource_mut::<Heard>().0)
}

/// The one line of `concept`, voiced (an INFO with a sound) and shown as a toast.
fn assert_voiced(app: &App, lines: &[BarkLine], speaker: ActorKey, concept: &str, npc: &str) {
    let said: Vec<_> = lines.iter().filter(|l| l.concept.as_str() == concept).collect();
    assert_eq!(said.len(), 1, "{npc}: one {concept} line, got {said:?}");
    assert_eq!(said[0].speaker, speaker, "{npc}: the nearest NPC says {concept}");
    let rpg = app.world().resource::<Rpg>();
    let info = rpg.content.dialogue.info(&said[0].line.response).expect("a Voice INFO");
    assert!(!info.sound_path.trim().is_empty(), "{npc}: {concept} has a voice file");
    let toasts = app.world().resource::<Toasts>();
    assert!(toasts.queue().visible().iter().any(|t| !t.text.is_empty()), "{npc}: the {concept} subtitle shows");
}

/// DQ-25b on the talk lab = DJ-7's reachability: Hello, then the lab's Thief and Attack keys.
#[test]
fn every_talk_lab_npc_says_its_voice_lines_on_the_lab_keys() {
    let Some(db) = real_db() else { return };
    for (i, (npc, _)) in cast().iter().enumerate() {
        assert!(db.get::<Npc>(&id(npc)).is_some(), "{npc}: an NPC record");
        let (mut app, keys) = app(Arc::clone(&db), i);
        let me = keys[i].1;
        let now = *app.world().resource::<DialogueTick>();
        app.world_mut().write_message(BarkCue::new(me, GREET, BarkUrgency::Greet, now));
        let hello = run(&mut app, 0.5);
        assert_voiced(&app, &hello, me, GREET, npc);
        // Past the speaker's gap, then each key.
        let _ = run(&mut app, 5.0);
        app.world_mut().write_message(LabCommand::Thief);
        let thief = run(&mut app, 0.5);
        assert_voiced(&app, &thief, me, THIEF, npc);
        // A second press inside the concept gap: no repeat.
        let _ = run(&mut app, 1.0);
        app.world_mut().write_message(LabCommand::Thief);
        let again = run(&mut app, 3.0);
        assert!(again.iter().all(|l| l.concept.as_str() != THIEF), "{npc}: no Thief repeat inside the gap: {again:?}");
        let _ = run(&mut app, 5.0);
        app.world_mut().write_message(LabCommand::Attack);
        let attack = run(&mut app, 0.5);
        assert_voiced(&app, &attack, me, ATTACK, npc);
    }
}
