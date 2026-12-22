//! What a line's result writes to the sheet shows in the same conversation (BG-403): a faction joined by asking one
//! topic brings the members' topic without a goodbye. Synthetic records and sheets.
use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_time::TimeUpdateStrategy;
use mw_game_core::player::HOST_KEY;
use mw_rpg::checks::PackTexts;
use mw_stats::{MwGmst, MwTable, SkillInfo, openmw_rules};
use sf_records::RecordDb;
use sf_rpg::rules::{DialogueMemory, DialogueTick, MemoryParams};
use sf_rpg::talk::TalkCause;
use sf_rpg::{ActorKey, RpgCommand};
use sf_rpg_ui::DialogueRequest;
use sf_stats_bevy::sf_stats::{Inputs, StatOwner};
use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
use sf_ui_bevy::ScreenStackRes;
use sf_ui_screens::{DialogueRequestEvent, DialogueScreen};
use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, Npc};

use super::checks::{self, LabCommand};
use super::{ActiveTalk, Rpg, add_ui_router, host_dialogue, id, send_stat_commands};
use crate::stats::MwStats;

const CLERK: ActorKey = ActorKey(1);

/// A clerk who greets, enlists whoever asks for it, and speaks of work to members only.
fn records() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let mut clerk = Npc { id: "clerk".into(), name: "clerk".into(), ..Default::default() };
    clerk.data.disposition = 70;
    db.define(src, id("clerk"), clerk).unwrap();
    let lines = [
        ("Greeting 0", DialogueType2::Greeting, "", "Yes?", ""),
        ("enlist", DialogueType2::Topic, "", "Signed.", "PCJoinFaction \"dock guild\""),
        ("work", DialogueType2::Topic, "dock guild", "Carry this.", ""),
    ];
    for (n, (topic, dialogue_type, member, text, script)) in lines.into_iter().enumerate() {
        let dial = Dialogue { id: topic.into(), dialogue_type, ..Dialogue::default() };
        let mut info = DialogueInfo {
            id: format!("i{n}"),
            text: text.into(),
            speaker_id: "clerk".into(),
            player_faction: member.into(),
            script_text: script.into(),
            ..DialogueInfo::default()
        };
        info.data.speaker_rank = -1;
        info.data.player_rank = -1;
        db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
        db.define(src, id(topic), dial).unwrap();
    }
    db
}

/// The clerk's greeting carries one answer, for a player with 10 points of Mercantile, and a Speechcraft check.
const PACK: &str = r#"(
    rules: [
        (id: "options.clerk", concept: Named("options.greeting"), criteria: ["speaker.id is clerk"], options: Some("clerk.deal")),
        (id: "deal.back", concept: Named("option.clerk.deal"), priority: 20, slot: Some("back"),
         line: Some((topic: "checks", response: "deal.back")), requires: ["player.stat.mercantile >= 10"]),
        (id: "deal.haggle", concept: Named("option.clerk.deal"), priority: 10, slot: Some("haggle"),
         line: Some((topic: "checks", response: "deal.haggle")), check: Some("clerk.haggle")),
    ],
    checks: [(id: "clerk.haggle", stat: "player.stat.speechcraft", dc: 20, mode: Roll)],
    labels: {"deal.back": "Show me the good ones.", "deal.haggle": "For a friend?"},
)"#;

fn app() -> App {
    let db = Arc::new(records());
    let table = MwTable::with_skills(std::array::from_fn(|_| SkillInfo { governing: 0, specialization: 0, use_values: [1.0, 0.0, 0.0, 0.0] }));
    let table = Arc::new(table.unwrap());
    let rules = openmw_rules(&table, &MwGmst::vanilla());
    let (owner, pc) = (StatOwner::Player(HOST_KEY), Inputs { is_player: true, ..Inputs::default() });
    let sheet = mw_stats::new_sheet(&table, &rules, owner, &pc, &[]).0;
    let clerk = mw_stats::new_sheet(&table, &rules, StatOwner::Actor(CLERK), &Inputs::default(), &[]).0;
    let texts = PackTexts { checks: PACK.to_owned(), ..PackTexts::builtin() };
    let mut rpg = Rpg::new_with(db.clone(), 60.0, &texts).unwrap();
    assert!(rpg.add_actor(CLERK, &id("clerk"), "Balmora"));
    for topic in ["enlist", "work"] {
        rpg.state.world.apply(RpgCommand::AddTopic(id(topic))).unwrap();
    }

    let mut app = App::new();
    add_ui_router(&mut app);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)))
        .add_plugins(SfStatsPlugin)
        .add_message::<DialogueRequestEvent>()
        .init_resource::<ScreenStackRes>()
        .insert_resource(StatTableRes(Arc::new(table.table.clone())))
        .insert_resource(StatRules(Arc::new(rules)))
        .insert_resource(MwStats { table, gmst: MwGmst::vanilla(), db })
        .insert_resource(rpg)
        .add_systems(Update, (host_dialogue, send_stat_commands).chain());
    checks::add(&mut app);
    app.insert_resource(DialogueMemory::new(MemoryParams::defaults(60.0))).init_resource::<DialogueTick>();
    app.world_mut().spawn(Stats::new(owner, sheet, pc));
    app.world_mut().spawn(Stats::new(StatOwner::Actor(CLERK), clerk, Inputs::default()));
    app.finish();
    app.update();
    let (talk, view) = {
        let world = app.world_mut();
        world.resource_scope(|world, mut rpg: Mut<Rpg>| rpg.open(CLERK, &super::WorldSheets(world))).unwrap()
    };
    let screen = app.world_mut().spawn(DialogueScreen::new(view)).id();
    app.insert_resource(ActiveTalk { talk, screen, cause: TalkCause::Activate });
    app
}

fn offers(app: &App, topic: &str) -> bool {
    let screen = app.world().resource::<ActiveTalk>().screen;
    app.world().get::<DialogueScreen>(screen).unwrap().view.topics().get(&id(topic)).is_some()
}

#[test]
fn a_faction_joined_in_a_conversation_opens_its_topics_at_once() {
    let mut app = app();
    assert!(offers(&app, "enlist") && !offers(&app, "work"), "work is for members");
    let screen = app.world().resource::<ActiveTalk>().screen;
    app.world_mut().write_message(DialogueRequestEvent { screen, request: DialogueRequest::Ask(id("enlist")) });
    for _ in 0..3 {
        app.update();
    }
    assert!(offers(&app, "work"), "a member now, in the same conversation");
    assert_eq!(app.world().resource::<ActiveTalk>().talk.sheets_sent, None, "asked once, not every frame");
}

/// BG-130: skills raised while the window is open (the talk lab's button) reach what it already shows: the
/// Persuasion odds and the answer a skill unlocks.
#[test]
fn a_raised_skill_reaches_the_odds_and_the_gated_option() {
    let mut app = app();
    app.update();
    let shown = |app: &App| {
        let screen = app.world().resource::<ActiveTalk>().screen;
        let view = &app.world().get::<DialogueScreen>(screen).unwrap().view;
        let admire = view.actions()[0].submenu[0].label.clone();
        let options: Vec<(String, bool)> = view.options().iter().map(|o| (o.label.clone(), o.enabled)).collect();
        (admire, options)
    };
    let (odds, options) = shown(&app);
    assert_eq!(options.iter().map(|o| o.1).collect::<Vec<_>>(), [false, true], "{options:?}");
    for _ in 0..4 {
        app.world_mut().write_message(LabCommand::RaiseSkills);
        app.update();
    }
    app.update();
    app.update();
    let (raised_odds, raised) = shown(&app);
    println!("{odds} -> {raised_odds}; {options:?} -> {raised:?}");
    assert!(raised.iter().all(|o| o.1), "20 points now: {raised:?}");
    assert_ne!(raised_odds, odds, "the odds of an attempt follow the skill");
}
