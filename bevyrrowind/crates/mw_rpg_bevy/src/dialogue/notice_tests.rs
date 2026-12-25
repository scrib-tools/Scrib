//! What a quest did reaches the player: through running scripts, results and the game's own systems, over made-up
//! records.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use sf_records::RecordDb;
use sf_rpg::rules::DialogueEffect;
use sf_rpg::talk::TalkCause;
use sf_rpg::{ActorKey, PlayerId};
use sf_rpg_ui::{DialogueRequest, EntryKind};
use sf_ui_bevy::{MessageBoxes, ScreenStackRes, Toasts};
use sf_ui_screens::DialogueScreen;
use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, GameSetting, GameSettingValue, GlobalValue, GlobalVariable, MiscItem, Npc, Script, StartScript};

use super::{ActiveTalk, NoSheets, Rpg, global_scripts, id, script_audio, show_events};

const GIVER: ActorKey = ActorKey(1);

/// Journals once `zq_go` is 1, says something once it is 2.
const WATCH: &str = "Begin zq_watch
if ( zq_go == 1 )
\tJournal \"zq_job\" 20
\tJournal \"zq_job\" 30
\tset zq_go to 0
elseif ( zq_go == 2 )
\tMessageBox \"The bell of ^Cell rings.\"
\tset zq_go to 0
endif
End
";

/// A giver whose errand opens the job, hands over reeds and pay and takes more reeds back than there are.
const ERRAND: &str = "Journal \"zq_job\" 10
player->AddItem \"zq_reed\" 3
player->AddItem \"zq_seal\" 1
player->RemoveItem \"zq_reed\" 9
player->RemoveItem \"zq_seal\" 1
player->RemoveItem \"zq_seal\" 1
AddItem \"zq_seal\" 1
player->AddItem \"zq_blank\" 1
MessageBox \"^PCName is hired.\"
";

fn records() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, id("zq_go"), GlobalVariable { id: "zq_go".into(), value: GlobalValue::Short(0), ..Default::default() }).unwrap();
    db.define(src, id("zq_watch"), Script { id: "zq_watch".into(), text: WATCH.into(), ..Default::default() }).unwrap();
    db.define(src, id("0"), StartScript { id: "0".into(), script: "zq_watch".into(), ..Default::default() }).unwrap();
    for (item, name) in [("zq_reed", "Reed"), ("zq_seal", "Seal"), ("zq_blank", "")] {
        db.define(src, id(item), MiscItem { id: item.into(), name: name.into(), ..Default::default() }).unwrap();
    }
    // The game has its own words for these two; the others fall back.
    for (setting, text) in [("sNotifyMessage61", "You got %d of %s"), ("sJournalEntry", "Something to write down.")] {
        let value = GameSettingValue::String(text.into());
        db.define(src, id(setting), GameSetting { id: setting.into(), value, ..Default::default() }).unwrap();
    }
    // The new-game hand-off's speaker is the content's; its line does what the errand does.
    for npc in ["zq_giver", "chargen captain"] {
        let mut giver = Npc { id: npc.into(), name: "Ulmo".into(), ..Default::default() };
        giver.data.disposition = 70;
        db.define(src, id(npc), giver).unwrap();
    }
    let mut say = |topic: &str, kind: DialogueType2, speaker: &str, stage: i32, text: &str, script: &str| {
        let dial = Dialogue { id: topic.into(), dialogue_type: kind, ..Default::default() };
        let mut info = DialogueInfo {
            id: format!("{topic}{stage}"),
            text: text.into(),
            speaker_id: speaker.into(),
            script_text: script.into(),
            ..Default::default()
        };
        info.data.disposition = stage;
        (info.data.speaker_rank, info.data.player_rank) = (-1, -1);
        db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
        db.define(src, id(topic), dial).unwrap();
    };
    say("Greeting 0", DialogueType2::Greeting, "zq_giver", 0, "Yes?", "");
    say("errand", DialogueType2::Topic, "zq_giver", 0, "Carry this.", ERRAND);
    say("duties", DialogueType2::Topic, "chargen captain", 0, "Go now.", ERRAND);
    for stage in [10, 20, 30] {
        say("zq_job", DialogueType2::Journal, "", stage, "Written.", "");
    }
    db
}

/// The scripts and the screen's side, with the giver near; no conversation yet.
fn app(rpg: Rpg) -> App {
    let mut rpg = rpg;
    assert!(rpg.add_actor(GIVER, &id("zq_giver"), "Low Dock"));
    rpg.set_player_cell("Low Dock");
    rpg.state.world.topics.learn(id("errand"));
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    global_scripts::add(&mut app, &mut rpg);
    script_audio::add(&mut app);
    app.insert_resource(rpg)
        .init_resource::<Toasts>()
        .init_resource::<MessageBoxes>()
        .init_resource::<ScreenStackRes>()
        .add_systems(Update, show_events);
    app
}

/// The host with the notices on (off in the game until the owner's look).
fn host() -> Rpg {
    let mut rpg = Rpg::new(Arc::new(records())).unwrap();
    rpg.show_quest_notices = true;
    rpg
}

fn new_app() -> App {
    app(host())
}

/// Sets `zq_go` and lets the scripts and the screen see it.
fn go(app: &mut App, value: f32) {
    app.world_mut().resource_mut::<Rpg>().state.globals.insert(id("zq_go"), value);
    (0..4).for_each(|_| app.update());
}

fn toasts(app: &App) -> Vec<String> {
    app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect()
}

fn talk(app: &mut App) {
    let (talk, view) = app.world_mut().resource_mut::<Rpg>().open(GIVER, &NoSheets).unwrap();
    let screen = app.world_mut().spawn(DialogueScreen::new(view)).id();
    app.insert_resource(ActiveTalk { talk, screen, cause: TalkCause::Activate });
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&mw_boot_bevy::ui_screens::screens(), "dialogue").unwrap();
}

fn ask_for_the_errand(app: &mut App) {
    app.world_mut().resource_scope(|world, mut rpg: bevy_ecs::prelude::Mut<Rpg>| {
        world.resource_scope(|world, mut active: bevy_ecs::prelude::Mut<ActiveTalk>| {
            let mut window = world.get_mut::<DialogueScreen>(active.screen).unwrap();
            rpg.request(&mut active.talk, &mut window.view, &DialogueRequest::Ask(id("errand")), &NoSheets);
        });
    });
    app.update();
}

/// The conversation's log after the spoken lines: a notice's text, `journal` for a journal notice.
fn log(app: &App) -> Vec<String> {
    let screen = app.world().resource::<ActiveTalk>().screen;
    let view = &app.world().get::<DialogueScreen>(screen).unwrap().view;
    let told = view.entries().filter_map(|e| match &e.kind {
        EntryKind::Notice { text } => Some(text.clone()),
        EntryKind::JournalUpdated { .. } => Some("journal".into()),
        _ => None,
    });
    told.collect()
}

#[test]
fn a_scripts_journal_entry_shows_once_outside_a_talk() {
    let mut app = new_app();
    go(&mut app, 0.0);
    assert!(toasts(&app).is_empty());
    go(&mut app, 1.0);
    assert_eq!(app.world().resource::<Rpg>().state.world.journal.entries().len(), 2);
    assert_eq!(toasts(&app), ["Something to write down."], "two entries at once, one notice, the game's words");
    go(&mut app, 1.0);
    assert_eq!(toasts(&app).len(), 1, "a known entry is no news");
    // A save's journal is read, not written.
    let state = app.world().resource::<Rpg>().state.clone();
    let mut loaded = new_app();
    loaded.world_mut().resource_mut::<Rpg>().state = state;
    go(&mut loaded, 0.0);
    assert!(toasts(&loaded).is_empty());
}

#[test]
fn a_reward_is_named_in_the_talk() {
    let mut app = new_app();
    talk(&mut app);
    ask_for_the_errand(&mut app);
    let told = log(&app);
    assert_eq!(
        told[..5],
        [
            "journal",
            "You got 3 of Reed",
            "Seal has been added to your inventory.",
            "3 Reed have been removed from your inventory.",
            "Seal has been removed from your inventory.",
        ],
        "what was really taken, the second seal and what the giver got unsaid"
    );
    assert_eq!(told[5..], ["Outlander is hired."], "a nameless thing is not told");
    assert!(toasts(&app).is_empty(), "{:?}", toasts(&app));
}

#[test]
fn a_script_message_in_a_talk_stays_in_its_log() {
    let mut app = new_app();
    talk(&mut app);
    go(&mut app, 2.0);
    go(&mut app, 1.0);
    assert_eq!(log(&app), ["The bell of Low Dock rings.", "journal"], "a script running beside the talk");
    assert!(toasts(&app).is_empty(), "{:?}", toasts(&app));
    app.world_mut().resource_mut::<ScreenStackRes>().0.close("dialogue");
    go(&mut app, 2.0);
    assert_eq!(toasts(&app), ["The bell of Low Dock rings."], "nobody to talk to: a toast");
}

#[test]
fn a_new_game_starts_without_notices() {
    let mut rpg = host();
    rpg.skip_chargen();
    assert_eq!(rpg.state.world.journal.entries().len(), 1, "the hand-off wrote its entry");
    let mut app = app(rpg);
    (0..4).for_each(|_| app.update());
    assert!(toasts(&app).is_empty(), "{:?}", toasts(&app));
    go(&mut app, 1.0);
    assert_eq!(toasts(&app).len(), 1, "the first entry of play is told");
}

/// Off, as in the game for now: neither the entry nor the reward, and a script's message is a toast. An override tells.
#[test]
fn an_override_turns_the_quest_notices_on() {
    use sf_tunables_bevy::{SetBy, Tunables, Value};
    let run = |on: bool| {
        let mut app = app(Rpg::new(Arc::new(records())).unwrap());
        super::register_tunables(&mut app);
        app.update();
        if on {
            let mut store = app.world_mut().resource_mut::<Tunables>();
            let notices = store.id("mw.quest.notices").unwrap();
            store.set_by(notices, Value::Bool(true), SetBy::Console).unwrap();
        }
        go(&mut app, 1.0);
        talk(&mut app);
        ask_for_the_errand(&mut app);
        (toasts(&app), log(&app).len())
    };
    assert_eq!(run(false), (vec!["Outlander is hired.".to_owned()], 1), "the talk's own journal line alone");
    assert_eq!(run(true), (vec!["Something to write down.".to_owned()], 6));
}

/// Weather in a rule file is asked of the world, once, and is nothing the talk tells.
#[test]
fn an_answer_brings_weather() {
    use super::checks::{WorldEffect, send_world_effects};
    let effects = [DialogueEffect::Weather { kind: id("zq_squall"), radius_m: 900, minutes: 240, grow_minutes: 20 }, DialogueEffect::WeatherEnds(id("zq_mist"))];
    let mut rpg = host();
    assert!(rpg.add_actor(GIVER, &id("zq_giver"), "Low Dock"));
    let (talk, _) = rpg.open(GIVER, &NoSheets).unwrap();
    assert!(rpg.apply_dialogue_effects(talk.session.ctx(), &effects, &NoSheets).is_empty());
    let mut app = App::new();
    app.insert_resource(rpg).add_message::<WorldEffect>().add_systems(Update, send_world_effects);
    app.update();
    app.update();
    let sent: Vec<_> = app.world_mut().resource_mut::<bevy_ecs::prelude::Messages<WorldEffect>>().drain().map(|w| w.0).collect();
    assert_eq!(sent, effects);
}

/// An option's answer gives and takes through its effects, not through a script.
#[test]
fn what_an_option_gives_is_named_too() {
    let mut rpg = host();
    assert!(rpg.add_actor(GIVER, &id("zq_giver"), "Low Dock"));
    let (talk, mut view) = rpg.open(GIVER, &NoSheets).unwrap();
    let reeds = |count| DialogueEffect::Item { item: id("zq_reed"), count };
    let events = rpg.apply_dialogue_effects(talk.session.ctx(), &[reeds(2), reeds(-5)], &NoSheets);
    rpg.tell(&mut view, PlayerId::HOST, &events);
    let told: Vec<&EntryKind> = view.entries().skip(1).map(|e| &e.kind).collect();
    let notice = |text: &str| EntryKind::Notice { text: text.into() };
    assert_eq!(told, [&notice("You got 2 of Reed"), &notice("2 Reed have been removed from your inventory.")]);
}
