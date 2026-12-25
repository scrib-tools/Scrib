//! `TalkedToPc`: somebody greets the player as a stranger once. Made-up records.
use std::sync::Arc;

use mw_rpg::NoSheets;
use sf_records::RecordDb;
use sf_rpg::{ActorKey, RpgCommand};
use sf_rpg_ui::{DialogueRequest, DialogueView, EntryKind};
use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, Filter, FilterComparison, FilterFunction, FilterType, FilterValue, Npc};

use super::{Rpg, id};

const FERRYMAN: ActorKey = ActorKey(1);
const MUTE: ActorKey = ActorKey(2);

/// The ferryman greets a stranger, and one they know, in other words; "river" too, and "again" greets anew. The mute has no
/// greeting.
fn game() -> Rpg {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for npc in ["ferryman", "mute"] {
        db.define(src, id(npc), Npc { id: npc.into(), name: npc.into(), ..Npc::default() }).unwrap();
    }
    let topics = [
        ("Greeting 0", vec![(Some(0), "Who are you?", ""), (Some(1), "You again.", "")]),
        ("river", vec![(Some(0), "Deep, stranger.", ""), (Some(1), "Deep, friend.", "")]),
        ("again", vec![(None, "Well then.", "ForceGreeting")]),
    ];
    for (topic, infos) in topics {
        let dialogue_type = if topic == "Greeting 0" { DialogueType2::Greeting } else { DialogueType2::Topic };
        let dial = Dialogue { id: topic.into(), dialogue_type, ..Dialogue::default() };
        let mut prev = String::new();
        for (n, (talked, text, script)) in infos.into_iter().enumerate() {
            let known = talked.map(|v| Filter {
                filter_type: FilterType::Function,
                function: FilterFunction::TalkedToPc,
                comparison: FilterComparison::Equal,
                value: FilterValue::Integer(v),
                ..Filter::default()
            });
            let mut info = DialogueInfo {
                id: format!("{topic}{n}"),
                text: text.into(),
                speaker_id: "ferryman".into(),
                prev_id: prev.clone(),
                filters: known.into_iter().collect(),
                script_text: script.into(),
                ..DialogueInfo::default()
            };
            info.data.speaker_rank = -1;
            info.data.player_rank = -1;
            prev.clone_from(&info.id);
            db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
        }
        db.define(src, id(topic), dial).unwrap();
    }
    let mut rpg = Rpg::new(Arc::new(db)).unwrap();
    for (key, npc) in [(FERRYMAN, "ferryman"), (MUTE, "mute")] {
        assert!(rpg.add_actor(key, &id(npc), ""));
    }
    for topic in ["river", "again"] {
        rpg.state.world.apply(RpgCommand::AddTopic(id(topic))).unwrap();
    }
    rpg
}

fn last(view: &DialogueView) -> String {
    view.entries().filter_map(|e| if let EntryKind::Line(l) = &e.kind { Some(l.text()) } else { None }).next_back().unwrap_or_default()
}

#[test]
fn a_stranger_is_one_until_the_first_talk_ends() {
    let mut rpg = game();
    let (mut talk, mut view) = rpg.open(FERRYMAN, &NoSheets).unwrap();
    assert_eq!(last(&view), "Who are you?");
    rpg.request(&mut talk, &mut view, &DialogueRequest::Ask(id("river")), &NoSheets);
    assert_eq!(last(&view), "Deep, stranger.", "the whole first talk");
    rpg.end_talk(&mut talk, &NoSheets);

    let (mut talk, mut view) = rpg.open(FERRYMAN, &NoSheets).unwrap();
    assert_eq!(last(&view), "You again.");
    rpg.request(&mut talk, &mut view, &DialogueRequest::Ask(id("river")), &NoSheets);
    assert_eq!(last(&view), "Deep, friend.");
}

#[test]
fn a_greeting_forced_in_the_first_talk_knows_the_player() {
    let mut rpg = game();
    let (mut talk, mut view) = rpg.open(FERRYMAN, &NoSheets).unwrap();
    rpg.request(&mut talk, &mut view, &DialogueRequest::Ask(id("again")), &NoSheets);
    assert_eq!(last(&view), "You again.");
}

#[test]
fn who_said_nothing_has_not_talked() {
    let mut rpg = game();
    let _ = rpg.open(MUTE, &NoSheets);
    assert!(rpg.state.talked.0.is_empty());
    let _ = rpg.open(FERRYMAN, &NoSheets);
    assert!(rpg.state.talked.0.contains(&FERRYMAN) && !rpg.state.talked.0.contains(&MUTE));
}
