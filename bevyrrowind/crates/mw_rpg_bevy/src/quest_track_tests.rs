//! The followed quest beside the live world. Synthetic quests.

use std::sync::Arc;

use bevy_app::{App, Last};
use bevy_ecs::prelude::*;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{EntryDraft, GameTime, RpgCommand, StageFlags};
use sf_rpg::tracked::TrackCommand;
use sf_ui_screens::{JournalSource, ScreenLabels, TrackAsked};
use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, QuestState};

use super::add;
use crate::dialogue::Rpg;

const KETTLE: &str = "tst_kettle";
const KETTLE_HOME: &str = "tst_kettle_home";
const MILL: &str = "tst_mill";
const NAMELESS: &str = "tst_counter";

/// Two quests a player calls the same, one more, and one that only counts.
pub(crate) fn records() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    for (topic, name) in [(KETTLE, "The Lost Kettle"), (KETTLE_HOME, "The lost kettle"), (MILL, "The Mill"), (NAMELESS, "")] {
        let dial = Dialogue { id: topic.into(), dialogue_type: DialogueType2::Journal, ..Dialogue::default() };
        let info = DialogueInfo { id: format!("{topic}_name"), text: name.into(), quest_state: Some(QuestState::Name), ..DialogueInfo::default() };
        db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
        db.define(src, RecordId::new(topic), dial).unwrap();
    }
    db
}

#[derive(Resource, Default)]
struct Changes(u32);

fn app() -> App {
    let mut app = App::new();
    app.insert_resource(Rpg::new(Arc::new(records())).unwrap()).init_resource::<Changes>();
    app.add_systems(Last, |rpg: Res<Rpg>, mut n: ResMut<Changes>| n.0 += u32::from(rpg.is_changed()));
    add(&mut app);
    app
}

fn stage(app: &mut App, quest: &str, stage: i32, finish: bool) {
    let entry = EntryDraft { source: None, text: format!("{quest} {stage}"), time: GameTime::default() };
    let command = RpgCommand::SetStage { quest: RecordId::new(quest), stage, flags: StageFlags { finish, restart: false }, entry: Some(entry) };
    app.world_mut().resource_mut::<Rpg>().state.world.apply(command).unwrap();
    app.update();
}

fn tracked(app: &App) -> Option<String> {
    app.world().resource::<Rpg>().quests.tracked().map(|q| q.as_str().to_owned())
}

fn told(app: &mut App, command: TrackCommand) -> bool {
    app.world_mut().resource_mut::<Rpg>().track(command)
}

#[test]
fn the_followed_quest_keeps_up_with_the_world() {
    let mut app = app();
    app.update();
    assert_eq!(tracked(&app), None);
    stage(&mut app, NAMELESS, 1, false);
    assert_eq!(tracked(&app), None, "a counter is no quest");
    stage(&mut app, KETTLE, 10, false);
    assert_eq!(tracked(&app).as_deref(), Some(KETTLE));
    stage(&mut app, MILL, 10, false);
    assert_eq!(tracked(&app).as_deref(), Some(KETTLE), "a new quest takes nothing over");
    // The same name in other letters is the same quest: it goes on, and is over, in either.
    stage(&mut app, KETTLE_HOME, 10, false);
    assert_eq!(tracked(&app).as_deref(), Some(KETTLE_HOME));
    stage(&mut app, KETTLE, 100, true);
    assert_eq!(tracked(&app).as_deref(), Some(MILL));

    assert!(!told(&mut app, TrackCommand::Track(RecordId::new(KETTLE_HOME))), "over");
    assert!(told(&mut app, TrackCommand::Untrack));
    stage(&mut app, MILL, 20, false);
    assert_eq!(tracked(&app), None, "the player's own choice stays");
}

#[test]
fn an_unchanged_choice_is_not_written() {
    let mut app = app();
    stage(&mut app, KETTLE, 10, false);
    app.update();
    let before = app.world().resource::<Changes>().0;
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Changes>().0, before, "an open journal would be laid out again");
}

/// The journal's button, the names of one quest, and the button's words in the builtin strings.
#[test]
fn the_journals_button_reaches_the_followed_quest() {
    let mut app = app();
    stage(&mut app, KETTLE, 10, false);
    stage(&mut app, KETTLE_HOME, 10, false);
    stage(&mut app, MILL, 10, false);
    app.world_mut().write_message(TrackAsked(TrackCommand::Track(RecordId::new(MILL))));
    app.update();
    assert_eq!(tracked(&app).as_deref(), Some(MILL));
    let rpg = app.world().resource::<Rpg>();
    assert!(rpg.can_track(&RecordId::new(KETTLE)) && !rpg.can_track(&RecordId::new(NAMELESS)));
    app.world_mut().write_message(TrackAsked(TrackCommand::Track(RecordId::new(KETTLE))));
    app.update();
    let rpg = app.world().resource::<Rpg>();
    assert!(rpg.is_tracked(&RecordId::new(KETTLE)) && rpg.is_tracked(&RecordId::new(KETTLE_HOME)) && !rpg.is_tracked(&RecordId::new(MILL)));

    let (strings, words) = (mw_controls_bevy::strings(), ScreenLabels::default());
    let shipped = [("journal-track", &[] as &[&str]), ("journal-untrack", &[]), ("journal-tracked", &["quest"])].map(|(key, args)| strings.0.template(key, args));
    assert_eq!(shipped, [Some(words.track), Some(words.untrack), Some(words.tracked)]);
}
