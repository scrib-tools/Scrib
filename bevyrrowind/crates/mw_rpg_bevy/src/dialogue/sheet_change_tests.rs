//! What a line's result writes to the sheet shows in the same conversation (BG-403): a faction joined by asking one
//! topic brings the members' topic without a goodbye. Synthetic records and sheets.
use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_time::TimeUpdateStrategy;
use mw_game_core::player::HOST_KEY;
use mw_stats::{MwGmst, MwTable, SkillInfo, openmw_rules};
use sf_records::RecordDb;
use sf_rpg::talk::TalkCause;
use sf_rpg::{ActorKey, RpgCommand};
use sf_rpg_ui::DialogueRequest;
use sf_stats_bevy::sf_stats::{Inputs, StatOwner};
use sf_stats_bevy::{SfStatsPlugin, StatRules, StatTableRes, Stats};
use sf_ui_bevy::ScreenStackRes;
use sf_ui_screens::{DialogueRequestEvent, DialogueScreen};
use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, Npc};

use super::{ActiveTalk, Rpg, add_ui_router, host_dialogue, id, send_stat_commands};
use crate::stats::MwStats;

const CLERK: ActorKey = ActorKey(1);

/// A clerk who greets, enlists whoever asks for it, and speaks of work to members only.
fn records() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, id("clerk"), Npc { id: "clerk".into(), name: "clerk".into(), ..Default::default() }).unwrap();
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

fn app() -> App {
    let db = Arc::new(records());
    let table = MwTable::with_skills(std::array::from_fn(|_| SkillInfo { governing: 0, specialization: 0, use_values: [1.0, 0.0, 0.0, 0.0] }));
    let table = Arc::new(table.unwrap());
    let rules = openmw_rules(&table, &MwGmst::vanilla());
    let (owner, pc) = (StatOwner::Player(HOST_KEY), Inputs { is_player: true, ..Inputs::default() });
    let sheet = mw_stats::new_sheet(&table, &rules, owner, &pc, &[]).0;
    let mut rpg = Rpg::new(db.clone()).unwrap();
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
    app.world_mut().spawn(Stats::new(owner, sheet, pc));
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
