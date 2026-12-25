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
use mw_game_core::player::{HOST_KEY, PlayerBody};
use mw_install::MorrowindInstall;
use mw_rpg::NoSheets;
use mw_walkers_bevy::greeting::{Greeting, HelloAsk};
use sf_ai::{CombatConfig, HostileReason, PerceptClock, PerceptTarget};
use sf_ai_bevy::AiHostilities;
use sf_character::CharacterState;
use sf_character_bevy::Character;
use sf_records::{RecordDb, RecordId};
use sf_rpg::barks::BarkLine;
use sf_rpg::replies::{ReplyCommand, ReplyEnd, ReplyOffers, ReplyResolved};
use sf_rpg::rules::DialogueTick;
use sf_rpg::{ActorKey, PlayerId};
use sf_ui_bevy::Subtitles;
use sf_ui_screens::ReplyPanelView;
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
    app_with(db, guard, |_| {})
}

/// [`app`] with more in it before its first update.
fn app_with(db: Arc<RecordDb>, guard: &str, extra: impl FnOnce(&mut App)) -> (App, [(Entity, ActorKey); 2]) {
    let mut rpg = Rpg::new_at(db, 60.0).expect("replies.ron loads into the rule DB");
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / HZ)))
        .insert_resource(Time::<Fixed>::from_hz(HZ));
    barks::add(&mut app);
    super::add_host(&mut app);
    crate::dialogue::reply_panel::add(&mut app);
    let guards = [3.0, 4.0].map(|x| {
        let at = Transform::from_xyz(x, 0.0, 0.0);
        let character = Character::Record { kind: "npc".into(), id: id(guard), state: CharacterState::default() };
        let e = app.world_mut().spawn((character, at, GlobalTransform::from(at), Greeting::default())).id();
        let k = key(e, None);
        assert!(rpg.add_actor(k, &id(guard), "Seyda Neen"));
        (e, k)
    });
    app.world_mut().spawn((PlayerBody, Transform::default(), GlobalTransform::default()));
    app.init_resource::<Subtitles>().init_resource::<Seen>().insert_resource(rpg).add_systems(Update, see);
    extra(&mut app);
    tick(&mut app);
    // Never cut by the wall clock: a loaded machine would push a greeting to the next tick. After the first frame, which
    // copies the declared tunables over the settings.
    app.world_mut().resource_mut::<barks::BarkSettings>().tick_budget_ms = 60_000.0;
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

/// The HUD panel's rows `(key, label, picked)` (DQ-39d; the widget is `sf_ui_screens`).
fn panel_rows(app: &App) -> Vec<(String, String, bool)> {
    let view = app.world().resource::<ReplyPanelView>();
    assert_eq!(view.context, super::CONTEXT);
    let panel = view.panel.as_ref().expect("a panel for the open offer");
    panel.rows().iter().map(|r| (r.key.clone(), r.label.clone(), r.picked)).collect()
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
    // DQ-39d: the HUD panel shows the same rows, keyed 1-3, its bar full.
    assert_eq!(
        panel_rows(&app),
        [("1", "Just passing through.", false), ("2", "Mind your own business.", false), ("3", "I'd like a word.", false)]
            .map(|(k, l, p)| (k.to_owned(), l.to_owned(), p)),
        "{guard}: the panel"
    );

    // "Mind your own business.": the pack's -5 disposition, then the guard's answer as a subtitle.
    let before = app.world().resource::<Rpg>().state.npcs.modifier(a);
    pick(&mut app, 1);
    assert_eq!(app.world().resource::<Rpg>().state.npcs.modifier(a), before - 5);
    assert!(panel_rows(&app)[1].2, "{guard}: the panel highlights the pick");
    let resolved = app.world().resource::<Seen>().resolved.last().cloned().expect("resolved");
    assert_eq!((resolved.speaker, resolved.end), (a, ReplyEnd::Picked(id("retort"))));
    for _ in 0..30 {
        tick(&mut app); // past then's 0.4 s
    }
    let answered = app.world().resource::<Seen>().lines.iter().any(|l| l.speaker == a && l.concept.as_str() == "reply.guard.retort_ok");
    assert!(answered, "{guard}: the guard answers (a follow-up, inside his own bark gap)");
    let toasts: Vec<String> = app.world().resource::<Subtitles>().queue().visible().iter().map(|t| t.text.clone()).collect();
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

/// BG-129: a guard whose greeting got no answer offers the same replies with the next one; an answer holds them.
#[test]
fn an_ignored_offer_comes_back_with_the_next_greeting() {
    let (mut app, [(guard, _), _]) = app(Arc::new(synthetic()), "dq_guard");
    app.world_mut().resource_mut::<ReplySettings>().gap_s = 0.0;
    // Past the offer's window and the greeting's own gaps.
    let wait = |app: &mut App| (0..900).for_each(|_| tick(app));

    hello(&mut app, guard);
    let first = offered(&app);
    wait(&mut app);
    assert!(app.world().resource::<ReplyOffers>().is_empty());
    assert_eq!(app.world().resource::<Seen>().resolved.last().map(|r| r.end.clone()), Some(ReplyEnd::Ignored));

    hello(&mut app, guard);
    assert_eq!(offered(&app), first, "the second greeting offers them again");
    pick(&mut app, 0);
    wait(&mut app);
    let greetings = |app: &App| app.world().resource::<Seen>().lines.iter().filter(|l| l.concept.as_str() == barks::GREET).count();
    let before = greetings(&app);
    hello(&mut app, guard);
    assert_eq!(greetings(&app), before + 1, "he still greets");
    assert!(app.world().resource::<ReplyOffers>().is_empty(), "answered: the attach rule's cooldown holds them");
}

/// A reply picked with the D-pad ends there: while the button stays down after the list closed, no action of play hears it
/// (D-pad down draws the weapon). The next press is play's again. The real reply keys beside the player's real controls.
#[test]
fn a_reply_picked_on_the_d_pad_does_not_draw_the_weapon() {
    use bevy::input::gamepad::{Gamepad, GamepadButton::DPadDown};
    use bevy_enhanced_input::prelude::*;
    use mw_player_bevy::combat::ReadyWeaponAction;
    use sf_action_bevy::PlayerControls;
    use sf_ui::{ActionRef, Device};

    #[derive(Resource, Default)]
    struct Heard(Vec<bool>);
    type InPlay<'w> = (&'w ActionEvents, Has<Action<ReadyWeaponAction>>);
    fn hear(actions: Query<InPlay, With<ActionOf<PlayerControls>>>, mut heard: ResMut<Heard>) {
        heard.0.extend(actions.iter().filter(|(e, _)| e.contains(ActionEvents::START)).map(|(_, ready)| ready));
    }
    let (mut app, [(guard, _), _]) = app_with(Arc::new(synthetic()), "dq_guard", |app| {
        let mut keymap = mw_controls_bevy::keymap();
        super::register(&mut keymap);
        // The guard's list has three rows; the fourth's button goes to the first.
        for (row, input) in [(0, "pad:DPadDown"), (3, "pad:DPadLeft")] {
            keymap.set(&ActionRef::new(super::CONTEXT, sf_rpg_ui::REPLY_ACTIONS[row]), Device::Gamepad, &[input]).unwrap();
        }
        app.add_plugins((bevy::input::InputPlugin, EnhancedInputPlugin))
            .add_input_context::<PlayerControls>()
            .init_resource::<Heard>()
            .add_systems(Update, hear)
            .insert_resource(sf_ui_bevy::UiKeymap(keymap.clone()));
        super::add_input(app);
        app.finish();
        let body = app.world_mut().query_filtered::<Entity, With<PlayerBody>>().single(app.world()).unwrap();
        app.world_mut().entity_mut(body).insert(PlayerControls);
        mw_player_bevy::spawn_controls(&mut app.world_mut().commands(), &keymap, body);
        app.world_mut().flush();
    });
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    let hold = |app: &mut App, down: bool| {
        let mut pad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
        if down { pad.digital_mut().press(DPadDown) } else { pad.digital_mut().release(DPadDown) }
        pad.analog_mut().set(DPadDown, f32::from(u8::from(down)));
        (0..20).for_each(|_| tick(app));
    };
    hello(&mut app, guard);
    tick(&mut app);
    hold(&mut app, true);
    let end = app.world().resource::<Seen>().resolved.last().map(|r| r.end.clone());
    assert!(matches!(end, Some(ReplyEnd::Picked(_))), "the pad picked: {end:?}");
    assert!(app.world().resource::<ReplyOffers>().is_empty(), "the list closed under the held button");
    assert!(app.world().resource::<Heard>().0.is_empty(), "held after the list closed");
    hold(&mut app, false);
    assert!(app.world().resource::<Heard>().0.is_empty(), "let go");
    hold(&mut app, true);
    assert_eq!(app.world().resource::<Heard>().0, [true], "a new press draws");
}

/// BG-377: the replies go on the tick the speaker attacks, a key pressed on it answers nothing, and he offers none while he
/// fights; somebody calm still does.
#[test]
fn an_attack_takes_the_replies_away() {
    let (mut app, [(a_entity, a), (b_entity, b)]) = app(Arc::new(synthetic()), "dq_guard");
    app.init_resource::<AiHostilities>().world_mut().resource_mut::<ReplySettings>().gap_s = 0.0;
    hello(&mut app, a_entity);
    assert_eq!(offered(&app).0, "guard");
    let before = app.world().resource::<Rpg>().state.npcs.modifier(a);

    let foe = PerceptTarget::Player(HOST_KEY);
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(a).add(foe, HostileReason::Script, PerceptClock::new(0, 1.0 / 60.0), &CombatConfig::default());
    pick(&mut app, 1);
    assert!(app.world().resource::<ReplyOffers>().is_empty());
    let ends: Vec<_> = app.world().resource::<Seen>().resolved.iter().map(|r| (r.speaker, r.end.clone())).collect();
    assert_eq!(ends, [(a, ReplyEnd::Cancelled)], "gone without an answer");
    assert_eq!(app.world().resource::<Rpg>().state.npcs.modifier(a), before, "the key answered nothing");

    // Past the greeting's own gaps.
    let wait = |app: &mut App| (0..900).for_each(|_| tick(app));
    wait(&mut app);
    let said = app.world().resource::<Seen>().lines.len();
    hello(&mut app, a_entity);
    assert_eq!(app.world().resource::<Seen>().lines.len(), said + 1, "he says it");
    assert!(app.world().resource::<ReplyOffers>().is_empty(), "and offers nothing");
    wait(&mut app);
    hello(&mut app, b_entity);
    assert_eq!(app.world().resource::<ReplyOffers>().current(PlayerId::HOST).map(|o| o.speaker), Some(b), "the calm one offers");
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

/// The talk lab's cast (`levels/talk-lab.ron`, owner check DJ-15), read from the level file.
fn talk_lab_cast() -> Vec<String> {
    mw_base::GAME
        .text("levels/talk-lab.ron")
        .lines()
        .filter_map(|l| l.trim().strip_prefix("(id: \"")?.split('"').next().map(str::to_owned))
        .collect()
}

/// DQ-39d reachability of DJ-15 on the real install: every talk-lab NPC is a record, and his
/// greeting is said and opens a reply set (`guard` for the guard, `common` for the others) with
/// labelled rows on the HUD panel.
#[test]
fn every_talk_lab_npc_greets_with_quick_replies() {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = Arc::new(content.db);
    let cast = talk_lab_cast();
    // The first three greet with quick replies (DJ-15); the chatting pair is DJ-16's (`exchanges_tests`).
    assert_eq!(cast, ["imperial guard", "arrille", "elone", "fargoth", "hrisskar flat-foot"], "the level's actors");
    for npc in &cast[..3] {
        assert!(db.get::<Npc>(&id(npc)).is_some(), "{npc}: an NPC record");
        let (mut app, [(entity, speaker), _]) = app(Arc::clone(&db), npc);
        hello(&mut app, entity);
        let said = app.world().resource::<Seen>().lines.iter().any(|l| l.speaker == speaker && l.concept.as_str() == barks::GREET);
        assert!(said, "{npc}: his Hello is said");
        let (set, labels) = offered(&app);
        let want = if npc == "imperial guard" { "guard" } else { "common" };
        assert_eq!(set, want, "{npc}: the reply set");
        assert!(labels.len() >= 2 && labels.iter().all(|l| l != "?"), "{npc}: labelled replies {labels:?}");
        assert_eq!(panel_rows(&app).len(), labels.len(), "{npc}: one panel row per reply");
    }
}

/// The reply keys stand in a group of the key bindings screen (the other actions: `mw_controls_bevy`, `every_action_stands_in_a_group`).
#[test]
fn every_reply_key_stands_in_a_group_of_the_key_bindings() {
    let pages = mw_base::GAME.text("records/option_pages.ron");
    for def in super::defs() {
        assert!(pages.contains(&format!("\"{}\"", def.id)), "{} stands in no group", def.id);
    }
}
