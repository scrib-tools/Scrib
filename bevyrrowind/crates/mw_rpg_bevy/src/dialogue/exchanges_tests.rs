//! DQ-45c headless host tests (dialogue-exchanges.md "Tests" DQ-45c), the reachability proof of
//! owner check DJ-16: the shipped `chat.ron` loads, the talk lab stands its chatting pair side by
//! side, and on the real install the lab's cue key makes Fargoth and Hrisskar take turns over four
//! lines, read by a player 8 m away and by nobody 30 m away; the rumour teaches "Dwemer" to the
//! near player only.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::{GlobalTransform, Transform};
use mw_game_core::player::PlayerBody;
use mw_install::MorrowindInstall;
use mw_rpg::DialoguePack;
use sf_character::CharacterState;
use sf_character_bevy::Character;
use sf_records::RecordDb;
use sf_rpg::exchange::{ExchangeLine, ExchangeRunner};
use sf_rpg::rules::DialogueEffect;
use sf_rpg::{ActorKey, PlayerId};
use sf_ui_bevy::Subtitles;
use tes3::esp::{Dialogue, Npc};

use super::{LAB_CHAT_PAIR, LAB_CHATS};
use crate::dialogue::checks::LabCommand;
use crate::dialogue::{Rpg, barks, exchanges, id, key};

const HZ: f64 = 60.0;

/// The level file's actors and spawns.
static TALK_LAB: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("levels/talk-lab.ron"));

#[derive(Resource, Default)]
struct Seen(Vec<ExchangeLine>);

fn see(mut lines: MessageReader<ExchangeLine>, mut seen: ResMut<Seen>) {
    seen.0.extend(lines.read().cloned());
}

#[test]
fn the_chat_pack_holds_two_four_line_chains() {
    let pack = DialoguePack::builtin_chat().expect("chat.ron parses");
    assert_eq!(pack.rules.len(), 8);
    for chain in LAB_CHATS {
        let lines: Vec<_> = pack.rules.iter().filter(|r| r.id.as_str().starts_with(chain)).collect();
        assert_eq!(lines.len(), 4, "{chain}");
        for r in lines {
            let line = r.line.as_ref().expect("a line");
            assert!(pack.text(&line.response).is_some_and(|t| !t.is_empty()), "{}: a label", r.id);
        }
    }
    let teaches: Vec<_> = pack.rules.iter().filter(|r| !r.effects.is_empty()).map(|r| (r.id.as_str(), r.effects.clone())).collect();
    assert_eq!(teaches, [("chat.lab.rumour.2", vec![DialogueEffect::Learn(id("dwemer"))])]);
}

/// A spawn's `at` in the level file, by name.
fn spawn_at(name: &str) -> [f32; 3] {
    let line = TALK_LAB.lines().find(|l| l.contains(&format!("(name: \"{name}\", at: ("))).expect("the spawn");
    let inner = line.split("at: (").nth(1).and_then(|r| r.split(')').next()).expect("its position");
    let v: Vec<f32> = inner.split(',').map(|n| n.trim().parse().expect("a number")).collect();
    [v[0], v[1], v[2]]
}

#[test]
fn the_talk_lab_stands_the_pair_side_by_side() {
    for (npc, spawn) in LAB_CHAT_PAIR.iter().zip(["chat-a", "chat-b"]) {
        assert!(TALK_LAB.contains(&format!("(id: \"{npc}\", spawn: \"{spawn}\")")), "{npc} on {spawn}");
    }
    let (a, b) = (spawn_at("chat-a"), spawn_at("chat-b"));
    let apart = ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    assert!(apart <= sf_rpg::exchange::APART_M.default_value(), "{apart} m apart");
    // From the lane (z = 6) in front of them the pair is out of earshot: the player walks up.
    let lane = (6.0 - a[2]).abs();
    assert!(lane > sf_rpg::exchange::HEAR_M.default_value(), "{lane} m from the lane");
}

fn real_db() -> Option<Arc<RecordDb>> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    Some(Arc::new(mw_records::load(&vfs, &install.game_files()).unwrap().db))
}

/// The barks and exchanges host with the lab's pair at x = 0 and 3 m (registered in Seyda Neen)
/// and the player's body `player_m` m from the first, on the other side.
fn app(db: Arc<RecordDb>, player_m: f32) -> (App, [ActorKey; 2]) {
    let mut rpg = Rpg::new_at(db, 60.0).expect("chat.ron loads into the rule DB");
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / HZ)))
        .insert_resource(Time::<Fixed>::from_hz(HZ));
    barks::add(&mut app);
    exchanges::add(&mut app);
    let pair = [0, 1].map(|i| {
        let npc = LAB_CHAT_PAIR[i];
        #[expect(clippy::cast_precision_loss, reason = "0 or 1")]
        let at = Transform::from_xyz(3.0 * i as f32, 0.0, 0.0);
        let character = Character::Record { kind: "npc".into(), id: id(npc), state: CharacterState::default() };
        let e = app.world_mut().spawn((character, at, GlobalTransform::from(at))).id();
        let k = key(e, None);
        assert!(rpg.add_actor(k, &id(npc), "Seyda Neen"), "{npc}");
        k
    });
    let body = Transform::from_xyz(-player_m, 0.0, 0.0);
    app.world_mut().spawn((PlayerBody, body, GlobalTransform::from(body)));
    app.init_resource::<Subtitles>().init_resource::<Seen>().insert_resource(rpg).add_systems(Update, see);
    app.update();
    (app, pair)
}

/// Presses the cue key and updates until the exchange is over; returns its lines.
fn chat(app: &mut App) -> Vec<ExchangeLine> {
    app.world_mut().resource_mut::<Seen>().0.clear();
    app.world_mut().write_message(LabCommand::Chat);
    for _ in 0..3600 {
        app.update();
        if !app.world().resource::<Seen>().0.is_empty() && app.world().resource::<ExchangeRunner>().is_idle() {
            break;
        }
    }
    assert!(app.world().resource::<ExchangeRunner>().is_idle(), "the exchange ended");
    app.world().resource::<Seen>().0.clone()
}

fn pair_toasts(app: &App) -> Vec<String> {
    let toasts = app.world().resource::<Subtitles>();
    toasts.queue().visible().iter().map(|t| t.text.clone()).filter(|t| t.starts_with("Fargoth") || t.starts_with("Hrisskar")).collect()
}

fn knows_dwemer(app: &App) -> bool {
    app.world().resource::<Rpg>().state.world.topics.knows(&id("dwemer"))
}

/// DQ-45c = DJ-16's reachability: the real records, the shipped chains, the cue key.
#[test]
fn the_lab_pair_chats_and_only_a_near_player_reads_it() {
    let Some(db) = real_db() else { return };
    for npc in LAB_CHAT_PAIR {
        assert!(db.get::<Npc>(&id(npc)).is_some(), "{npc}: an NPC record");
    }
    assert!(db.get::<Dialogue>(&id("dwemer")).is_some(), "the taught topic is a real topic");

    // 8 m: every line heard, in turns, shown as the speaker's toast; the rumour teaches.
    let (mut near, [f, h]) = app(Arc::clone(&db), 8.0);
    let weather = chat(&mut near);
    let turns: Vec<_> = weather.iter().map(|l| (l.speaker, l.rule.as_str().to_owned())).collect();
    let want: Vec<_> = [f, h, f, h].into_iter().zip(1..=4).map(|(s, i)| (s, format!("chat.lab.weather.{i}"))).collect();
    assert_eq!(turns, want);
    assert!(weather.iter().all(|l| l.heard.as_slice() == [PlayerId::HOST]), "heard at 8 m");
    for w in weather.windows(2) {
        assert!(w[1].tick > w[0].tick, "one line after the other");
    }
    assert!(pair_toasts(&near).iter().any(|t| t.starts_with("Fargoth: Clear skies")), "{:?}", pair_toasts(&near));
    assert!(!knows_dwemer(&near));
    let rumour = chat(&mut near);
    assert_eq!(rumour.len(), 4);
    assert!(knows_dwemer(&near), "overhearing the rumour taught the topic");

    // 30 m: inside the run range, so the pair talks, but nobody reads it and nothing is learned.
    let (mut far, _) = app(db, 30.0);
    let weather = chat(&mut far);
    assert_eq!(weather.len(), 4);
    assert!(weather.iter().all(|l| l.heard.is_empty()), "nobody hears at 30 m");
    let _ = chat(&mut far);
    assert!(pair_toasts(&far).is_empty(), "{:?}", pair_toasts(&far));
    assert!(!knows_dwemer(&far));
}
