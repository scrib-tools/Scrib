//! The tracked quest's rules and the steps records, on a made-up journal.

use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use super::{PlayerQuests, QuestNames, QuestSteps, StepText, TrackCommand, current_step, register_kinds};
use crate::quest::{EntryDraft, GameTime, StageFlags};
use crate::state::{RpgCommand, WorldRpg};

fn id(s: &str) -> RecordId {
    RecordId::new(s)
}

/// `kettle` and `kettle_oda` are both "The lost kettle"; `ledger_flags` is bookkeeping.
struct Names;

impl QuestNames for Names {
    fn listed_as(&self, quest: &RecordId) -> Option<&str> {
        match quest.as_str() {
            "kettle" | "kettle_oda" => Some("The lost kettle"),
            "well" => Some("The dry well"),
            "bees" => Some("Angry bees"),
            _ => None,
        }
    }
}

const FINISH: StageFlags = StageFlags { finish: true, restart: false };
const RESTART: StageFlags = StageFlags { finish: false, restart: true };

fn write(world: &mut WorldRpg, quest: &str, stage: i32, flags: StageFlags) {
    let entry = Some(EntryDraft { source: None, text: format!("{quest} {stage}"), time: GameTime::default() });
    world.apply(RpgCommand::SetStage { quest: id(quest), stage, flags, entry }).unwrap();
}

fn world(stages: &[(&str, i32)]) -> WorldRpg {
    let mut world = WorldRpg::default();
    for (quest, stage) in stages {
        write(&mut world, quest, *stage, StageFlags::default());
    }
    world
}

fn tracked(player: &PlayerQuests) -> Option<&str> {
    player.tracked().map(RecordId::as_str)
}

#[test]
fn a_finished_quest_hands_over_to_the_latest() {
    let mut player = PlayerQuests::default();
    assert!(!player.follow(&WorldRpg::default(), &Names), "no quest yet");
    assert!(player.is_default());

    let mut world = world(&[("bees", 10)]);
    assert!(player.follow(&world, &Names));
    assert_eq!(tracked(&player), Some("bees"), "the first quest is tracked by itself");
    write(&mut world, "well", 10, StageFlags::default());
    write(&mut world, "kettle", 10, StageFlags::default());
    write(&mut world, "well", 20, StageFlags::default());
    assert!(!player.follow(&world, &Names), "a newer quest doesn't take over");

    write(&mut world, "bees", 100, FINISH);
    assert!(player.follow(&world, &Names));
    assert_eq!(tracked(&player), Some("well"), "written about last");
    // Without an entry of its own, a finishing stage counts as well.
    world.apply(RpgCommand::SetStage { quest: id("well"), stage: 100, flags: FINISH, entry: None }).unwrap();
    assert!(player.follow(&world, &Names));
    assert_eq!(tracked(&player), Some("kettle"));
    write(&mut world, "kettle", 100, FINISH);
    assert!(player.follow(&world, &Names));
    assert_eq!(tracked(&player), None, "all done");
    write(&mut world, "bees", 10, RESTART);
    assert!(player.follow(&world, &Names));
    assert_eq!(tracked(&player), Some("bees"), "reopened");
}

#[test]
fn an_untrack_sticks() {
    let mut world = world(&[("bees", 10), ("well", 10)]);
    let mut player = PlayerQuests::default();
    player.follow(&world, &Names);
    assert!(player.apply(TrackCommand::Untrack, &world, &Names));
    assert!(!player.apply(TrackCommand::Untrack, &world, &Names), "already off");
    write(&mut world, "kettle", 10, StageFlags::default());
    assert!(!player.follow(&world, &Names));
    assert_eq!(tracked(&player), None, "a new quest isn't picked for them");
    assert!(!player.is_default(), "worth a line in the save");
    let saved = postcard::to_allocvec(&player).unwrap();
    let mut player: PlayerQuests = postcard::from_bytes(&saved).unwrap();
    assert!(!player.follow(&world, &Names), "nor after a load");

    assert!(player.apply(TrackCommand::Track(id("bees")), &world, &Names));
    assert!(!player.follow(&world, &Names));
    assert_eq!(tracked(&player), Some("bees"));
    write(&mut world, "bees", 100, FINISH);
    assert!(player.follow(&world, &Names), "tracking again brings the hand-over back");
    assert_eq!(tracked(&player), Some("kettle"));
}

#[test]
fn nameless_quests_are_skipped() {
    let mut world = world(&[("bees", 10), ("ledger_flags", 1)]);
    let mut player = PlayerQuests::default();
    player.follow(&world, &Names);
    assert_eq!(tracked(&player), Some("bees"));
    write(&mut world, "well", 100, FINISH);
    for refused in ["ledger_flags", "well", "kettle"] {
        assert!(!player.apply(TrackCommand::Track(id(refused)), &world, &Names), "{refused}: unlisted, finished, not begun");
        assert_eq!(tracked(&player), Some("bees"));
    }
}

#[test]
fn quests_of_one_name_are_one_to_the_player() {
    let mut world = world(&[("kettle", 10), ("kettle_oda", 10), ("bees", 10)]);
    let mut player = PlayerQuests::default();
    assert!(player.apply(TrackCommand::Track(id("kettle")), &world, &Names));
    assert_eq!(tracked(&player), Some("kettle_oda"), "the part written about last");
    write(&mut world, "kettle", 20, StageFlags::default());
    assert!(player.follow(&world, &Names));
    assert_eq!(tracked(&player), Some("kettle"));
    write(&mut world, "kettle_oda", 100, FINISH);
    assert!(player.follow(&world, &Names));
    assert_eq!(tracked(&player), Some("bees"), "one finished part finishes the quest");
}

#[test]
fn the_step_follows_the_stage_down_too() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let mut apply = |source: &str, text: &str| {
        let source = db.add_source(source, &[]);
        let outcome = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    };
    apply(
        "base",
        r#"[define(kind: "sf.quest.steps", id: "kettle", value: (steps: [
            (from: 40, text: "Bring the kettle to Oda."),
            (from: 10, text: "Ask the miller about the kettle."),
        ]))]"#,
    );
    // One more step is one more row, from a mod too.
    apply("mod", r#"[patch(kind: "sf.quest.steps", id: "kettle", append: {"steps": [(from: 60, text: "kettle-thanks")]})]"#);
    let steps = db.get::<QuestSteps>(&id("kettle"));

    let mut world = world(&[("kettle", 5)]);
    let mut at = |stage| {
        write(&mut world, "kettle", stage, StageFlags::default());
        match current_step(&world, &id("kettle"), steps) {
            Some(StepText::Authored(s) | StepText::Entry(s)) => s.to_owned(),
            None => "nothing".to_owned(),
        }
    };
    assert_eq!(at(5), "kettle 5", "before the first step: the journal's words");
    assert_eq!(at(10), "Ask the miller about the kettle.");
    assert_eq!(at(59), "Bring the kettle to Oda.");
    assert_eq!(at(60), "kettle-thanks");
    assert_eq!(at(39), "Ask the miller about the kettle.", "back down");

    assert_eq!(current_step(&world, &id("kettle"), None), Some(StepText::Entry("kettle 39")), "no steps written");
    assert_eq!(current_step(&world, &id("bees"), None), None, "never begun");
}
