//! A result's `ForceGreeting` on its own speaker (DQ-9): the greeting is picked again in the open window. Made-up records.
use std::sync::Arc;

use mw_rpg::NoSheets;
use sf_records::RecordDb;
use sf_rpg::{ActorKey, RpgCommand};
use sf_rpg_ui::{DialogueMode, DialogueRequest, DialogueView, EntryKind};
use tes3::esp::{
    Dialogue, DialogueInfo, DialogueType2, Filter, FilterComparison, FilterFunction, FilterType, FilterValue, GlobalValue, GlobalVariable,
    Npc,
};

use super::{Rpg, Talk, id};

const CLERK: ActorKey = ActorKey(1);
const GUARD: ActorKey = ActorKey(2);

fn equals(filter_type: FilterType, function: FilterFunction, name: &str, value: i32) -> Filter {
    Filter { filter_type, function, id: name.into(), comparison: FilterComparison::Equal, value: FilterValue::Integer(value), ..Filter::default() }
}

/// The clerk greets by the global `dq_met`: 0 "Yes?", 1 "Welcome.", 2 a greeting that forces itself, else nothing.
fn records() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for npc in ["clerk", "guard"] {
        db.define(src, id(npc), Npc { id: npc.into(), name: npc.into(), ..Default::default() }).unwrap();
    }
    db.define(src, id("dq_met"), GlobalVariable { id: "dq_met".into(), value: GlobalValue::Long(0), ..Default::default() }).unwrap();
    let met = |n| vec![equals(FilterType::Global, FilterFunction::default(), "dq_met", n)];
    let chosen = vec![equals(FilterType::Function, FilterFunction::Choice, "", 1)];
    let topics = [
        ("Greeting 0", vec![(met(0), "Yes?", ""), (met(1), "Welcome.", ""), (met(2), "Again.", "ForceGreeting")]),
        ("oath", vec![(vec![], "Sworn.", "set dq_met to 1\nForceGreeting")]),
        ("stay", vec![(vec![], "Go. No, stay.", "Goodbye\nset dq_met to 1\nForceGreeting")]),
        ("leave", vec![(vec![], "One more thing.", "set dq_met to 1\nForceGreeting\nGoodbye")]),
        ("echo", vec![(vec![], "Hm.", "set dq_met to 2\nForceGreeting")]),
        ("silence", vec![(vec![], "...", "set dq_met to 3\nForceGreeting")]),
        ("watch", vec![(vec![], "Ask him.", "\"guard\"->ForceGreeting")]),
        ("pact", vec![(chosen, "Agreed.", "set dq_met to 1\nForceGreeting"), (vec![], "Well?", "Choice \"Yes\" 1")]),
    ];
    for (topic, infos) in topics {
        let dialogue_type = if topic == "Greeting 0" { DialogueType2::Greeting } else { DialogueType2::Topic };
        let dial = Dialogue { id: topic.into(), dialogue_type, ..Dialogue::default() };
        let mut prev = String::new();
        for (n, (filters, text, script)) in infos.into_iter().enumerate() {
            let mut info = DialogueInfo {
                id: format!("{topic}{n}"),
                text: text.into(),
                speaker_id: "clerk".into(),
                prev_id: prev.clone(),
                filters,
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
    db
}

/// The clerk, greeted and asked about `topic`.
fn asked(topic: &str) -> (Rpg, Talk, DialogueView) {
    let mut rpg = Rpg::new(Arc::new(records())).unwrap();
    for (key, npc) in [(CLERK, "clerk"), (GUARD, "guard")] {
        assert!(rpg.add_actor(key, &id(npc), "Balmora"));
    }
    rpg.state.world.apply(RpgCommand::AddTopic(id(topic))).unwrap();
    let (mut talk, mut view) = rpg.open(CLERK, &NoSheets).unwrap();
    rpg.request(&mut talk, &mut view, &DialogueRequest::Ask(id(topic)), &NoSheets);
    (rpg, talk, view)
}

fn lines(view: &DialogueView) -> Vec<String> {
    view.entries().filter_map(|e| if let EntryKind::Line(l) = &e.kind { Some(l.text()) } else { None }).collect()
}

/// The new greeting stands below the line that forced it, and nothing waits for the window to close.
#[test]
fn a_result_greets_again_in_its_own_window() {
    let (rpg, talk, view) = asked("oath");
    assert_eq!(lines(&view), ["Yes?", "Sworn.", "Welcome."]);
    assert_eq!((view.mode(), talk.speaker), (DialogueMode::Talking, CLERK));
    assert!(rpg.script_uses.greetings.is_empty(), "it would greet once more after the close");
}

/// In the order written: a goodbye before it is undone, one after it stays.
#[test]
fn a_goodbye_counts_only_after_the_greeting() {
    let (_, _, view) = asked("stay");
    assert_eq!((lines(&view).last().unwrap().as_str(), view.mode()), ("Welcome.", DialogueMode::Talking));
    let (_, _, view) = asked("leave");
    assert_eq!((lines(&view).last().unwrap().as_str(), view.mode()), ("Welcome.", DialogueMode::GoodbyeOnly));
}

/// From the answer to a choice too: the choices are gone.
#[test]
fn an_answer_greets_again() {
    let (mut rpg, mut talk, mut view) = asked("pact");
    assert_eq!(view.mode(), DialogueMode::Choosing);
    rpg.request(&mut talk, &mut view, &DialogueRequest::Choose(1), &NoSheets);
    assert_eq!(lines(&view), ["Yes?", "Well?", "Agreed.", "Welcome."]);
    assert_eq!((view.mode(), view.choices().len()), (DialogueMode::Talking, 0));
}

/// A greeting that forces itself ends, and does not wait to open the window again.
#[test]
fn a_greeting_that_forces_itself_ends() {
    let (mut rpg, mut talk, mut view) = asked("echo");
    assert_eq!(lines(&view), ["Yes?", "Hm.", "Again."]);
    assert!(rpg.script_uses.greetings.is_empty());
    rpg.request(&mut talk, &mut view, &DialogueRequest::Ask(id("echo")), &NoSheets);
    assert_eq!(lines(&view).len(), 5, "the next line may greet again");

    // The first greeting of a talk that forces itself.
    let (talk, view) = rpg.open(CLERK, &NoSheets).unwrap();
    assert_eq!((lines(&view), talk.speaker), (vec!["Again.".to_owned(), "Again.".to_owned()], CLERK));
}

/// Without a greeting the talk goes on; another person waits for this window to close.
#[test]
fn no_greeting_keeps_the_talk_and_another_person_waits() {
    let (_, _, view) = asked("silence");
    assert_eq!((lines(&view).len(), view.mode()), (2, DialogueMode::Talking));
    let (rpg, _, view) = asked("watch");
    assert_eq!(lines(&view), ["Yes?", "Ask him."]);
    assert_eq!(rpg.script_uses.greetings, [GUARD]);
}
