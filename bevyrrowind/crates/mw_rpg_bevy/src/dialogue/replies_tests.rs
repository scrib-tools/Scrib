//! DQ-39c headless host tests (quick-replies.md "Tests"): the pack's `replies.ron` loads into the
//! rule DB; a guard's greeting (`bark.greet`, the real Hello path) offers the `guard` set with
//! its three labels; a pick applies the pack's disposition change and the guard answers with
//! the pack line as subtitle; `talk.open` asks for his window and his session opens. Run on a
//! synthetic guard (everywhere) and on a guard placed in Seyda Neen (real install; skips without
//! one): the reachability proof of owner check DJ-15.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::{GlobalTransform, Transform};
use mw_game_core::player::PlayerBody;
use mw_install::MorrowindInstall;
use mw_rpg::NoSheets;
use mw_walkers_bevy::greeting::{Greeting, HelloAsk};
use sf_character::CharacterState;
use sf_character_bevy::Character;
use sf_records::{RecordDb, RecordId};
use sf_rpg::barks::BarkLine;
use sf_rpg::replies::{ReplyCommand, ReplyEnd, ReplyOffers, ReplyResolved};
use sf_rpg::rules::DialogueTick;
use sf_rpg::{ActorKey, PlayerId};
use sf_ui_bevy::Toasts;
use tes3::esp::{Cell, Dialogue, DialogueInfo, DialogueType2, Npc};

use super::{OpenTalk, ReplySettings};
use crate::dialogue::{Rpg, barks, id, key};

const HZ: f64 = 60.0;

#[derive(Resource, Default)]
struct Seen {
    resolved: Vec<ReplyResolved>,
    open: Vec<OpenTalk>,
    lines: Vec<BarkLine>,
}

fn see(
    mut resolved: MessageReader<ReplyResolved>,
    mut open: MessageReader<OpenTalk>,
    mut lines: MessageReader<BarkLine>,
    mut seen: ResMut<Seen>,
) {
    seen.resolved.extend(resolved.read().cloned());
    seen.open.extend(open.read().copied());
    seen.lines.extend(lines.read().cloned());
}

/// The host (barks + replies) with two guards of record `guard`, 3 m and 4 m from the player's
/// body, registered in Seyda Neen. One `tick` = one fixed tick.
fn app(db: Arc<RecordDb>, guard: &str) -> (App, [(Entity, ActorKey); 2]) {
    let mut rpg = Rpg::new_at(db, 60.0).expect("replies.ron loads into the rule DB");
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / HZ)))
        .insert_resource(Time::<Fixed>::from_hz(HZ));
    barks::add(&mut app);
    super::add_host(&mut app);
    let guards = [3.0, 4.0].map(|x| {
        let at = Transform::from_xyz(x, 0.0, 0.0);
        let character = Character::Record { kind: "npc".into(), id: id(guard), state: CharacterState::default() };
        let e = app.world_mut().spawn((character, at, GlobalTransform::from(at), Greeting::default())).id();
        let k = key(e, None);
        assert!(rpg.add_actor(k, &id(guard), "Seyda Neen"));
        (e, k)
    });
    app.world_mut().spawn((PlayerBody, Transform::default(), GlobalTransform::default()));
    app.init_resource::<Toasts>().init_resource::<Seen>().insert_resource(rpg).add_systems(Update, see);
    tick(&mut app);
    (app, guards)
}

/// Updates until one more fixed tick ran.
fn tick(app: &mut App) {
    let before = *app.world().resource::<DialogueTick>();
    for _ in 0..4 {
        app.update();
        if *app.world().resource::<DialogueTick>() != before {
            return;
        }
    }
    panic!("no fixed tick ran");
}

fn hello(app: &mut App, e: Entity) {
    app.world_mut().get_mut::<Greeting>(e).unwrap().hello = HelloAsk::Asked;
    tick(app);
}

fn pick(app: &mut App, value: i32) {
    let offer = app.world().resource::<ReplyOffers>().current(PlayerId::HOST).expect("an open offer").id;
    app.world_mut().write_message(ReplyCommand::Pick { player: PlayerId::HOST, offer, value });
    tick(app);
}

/// The offer under a guard's greeting: its set and its labels, as the panel will show them.
fn offered(app: &App) -> (String, Vec<String>) {
    let offers = app.world().resource::<ReplyOffers>();
    let offer = offers.current(PlayerId::HOST).expect("the greeting opened an offer");
    let rpg = app.world().resource::<Rpg>();
    let labels = offer
        .options
        .iter()
        .map(|o| o.label.as_ref().and_then(|l| rpg.reply_text(l)).unwrap_or("?").to_owned())
        .collect();
    (offer.set.as_str().to_owned(), labels)
}

/// The whole DQ-39c path for one guard record.
fn scenario(db: Arc<RecordDb>, guard: &str) {
    let (mut app, [(a_entity, a), (b_entity, b)]) = app(db, guard);

    // The greeting (the walkers' Hello on the bark queue) opens the guard set.
    hello(&mut app, a_entity);
    let greeted: Vec<_> = app.world().resource::<Seen>().lines.iter().map(|l| (l.speaker, l.concept.as_str().to_owned())).collect();
    assert_eq!(greeted, [(a, barks::GREET.to_owned())], "{guard}: the Hello is said");
    assert_eq!(
        offered(&app),
        ("guard".to_owned(), vec!["Just passing through.".to_owned(), "Mind your own business.".to_owned(), "I'd like a word.".to_owned()]),
        "{guard}"
    );

    // "Mind your own business.": the pack's -5 disposition, then the guard's answer as a subtitle.
    let before = app.world().resource::<Rpg>().state.npcs.modifier(a);
    pick(&mut app, 1);
    assert_eq!(app.world().resource::<Rpg>().state.npcs.modifier(a), before - 5);
    let resolved = app.world().resource::<Seen>().resolved.last().cloned().expect("resolved");
    assert_eq!((resolved.speaker, resolved.end), (a, ReplyEnd::Picked(id("retort"))));
    for _ in 0..30 {
        tick(&mut app); // past then's 0.4 s
    }
    let answered = app.world().resource::<Seen>().lines.iter().any(|l| l.speaker == a && l.concept.as_str() == "reply.guard.retort_ok");
    assert!(answered, "{guard}: the guard answers (a follow-up, inside his own bark gap)");
    let toasts: Vec<String> = app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect();
    assert!(toasts.contains(&"Careful how you speak to the Watch.".to_owned()), "{toasts:?}");

    // The second guard, past the greeting's concept gap, with the offer gap off: "I'd like a word."
    app.world_mut().resource_mut::<ReplySettings>().gap_s = 0.0;
    for _ in 0..400 {
        tick(&mut app);
    }
    hello(&mut app, b_entity);
    assert_eq!(offered(&app).0, "guard");
    pick(&mut app, 2);
    assert_eq!(app.world().resource::<Seen>().open.last(), Some(&OpenTalk { speaker: b }), "talk.open asks for his window");
    assert!(app.world().resource::<ReplyOffers>().current(PlayerId::HOST).is_none());
    let opened = app.world_mut().resource_mut::<Rpg>().open(b, &NoSheets);
    assert!(opened.is_some(), "{guard}: his session opens");
}

/// A Dunmer guard with one voiced Hello.
fn synthetic() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, id("hello"), Dialogue { id: "hello".into(), dialogue_type: DialogueType2::Voice, ..Dialogue::default() }).unwrap();
    let mut info = DialogueInfo { id: "h1".into(), sound_path: "Vo\\d\\m\\Hlo_1.mp3".into(), text: "Yes?".into(), ..DialogueInfo::default() };
    info.data.speaker_rank = -1;
    info.data.player_rank = -1;
    db.define(src, mw_rpg::response_id("hello", "h1"), info).unwrap();
    let npc = Npc { id: "dq_guard".into(), name: "Guard".into(), race: "Dark Elf".into(), class: "Guard".into(), ..Default::default() };
    db.define(src, id("dq_guard"), npc).unwrap();
    db
}

#[test]
fn a_guards_greeting_offers_replies_a_pick_answers_and_opens_the_window() {
    scenario(Arc::new(synthetic()), "dq_guard");
}

/// The first NPC of class Guard placed in Seyda Neen's exterior cells (by record id).
fn seyda_neen_guard(db: &RecordDb) -> Option<String> {
    let mut guards: Vec<String> = db
        .iter::<Cell>()
        .filter(|(_, c)| !c.is_interior() && c.name.eq_ignore_ascii_case("Seyda Neen"))
        .flat_map(|(_, c)| c.references.values())
        .filter(|r| r.deleted != Some(true))
        .filter(|r| db.get::<Npc>(&RecordId::new(&r.id)).is_some_and(|n| n.class.eq_ignore_ascii_case("guard")))
        .map(|r| r.id.to_ascii_lowercase())
        .collect();
    guards.sort();
    guards.into_iter().next()
}

#[test]
fn a_seyda_neen_guards_greeting_offers_the_guard_replies() {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = Arc::new(content.db);
    let guard = seyda_neen_guard(&db).expect("a guard placed in Seyda Neen");
    eprintln!("Seyda Neen guard: {guard}");
    scenario(db, &guard);
}
