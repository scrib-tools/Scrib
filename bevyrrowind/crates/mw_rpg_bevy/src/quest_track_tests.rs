//! The followed quest beside the live world. Synthetic quests.

use std::sync::Arc;

use bevy_app::{App, First, Last};
use bevy_ecs::prelude::*;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{EntryDraft, GameTime, RpgCommand, StageFlags};
use sf_rpg::tracked::TrackCommand;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_rpg::tracked::PlayerQuests;
use sf_rpg_ui::tracked_line::TrackedLine;
use sf_tunables_bevy::Tunables;
use sf_ui_screens::{JournalSource, QuestLineSettings, QuestLineView, ScreenLabels, TrackAsked};
use tes3::esp::{Dialogue, DialogueInfo, DialogueType2, QuestState};

use super::{Followed, LastShown, add};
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

/// The step and the count of changes the HUD was told.
fn line(app: &App) -> (Option<String>, u32) {
    let view = app.world().resource::<QuestLineView>();
    (view.line.as_ref().map(|l| format!("{}: {}", l.quest, l.step)), view.changes)
}

/// The records with `steps`, as a saved file leaves them.
fn save_steps(app: &mut App, steps: &[(i32, &str)]) {
    let mut db = RecordDb::new();
    sf_rpg::tracked::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let steps = steps.iter().map(|(from, text)| sf_rpg::tracked::QuestStep { from: *from, text: (*text).into() }).collect();
    db.define(src, RecordId::new(KETTLE), sf_rpg::tracked::QuestSteps { steps }).unwrap();
    app.insert_resource(LiveRecords(Arc::new(db)));
    app.update();
}

#[test]
fn a_saved_steps_file_changes_the_line() {
    let mut app = app();
    app.update();
    assert_eq!(line(&app), (None, 0));
    let text = "It is <FONT COLOR=\"DA7721\">gone</FONT>.<BR>Ask around.".to_owned();
    let entry = Some(EntryDraft { source: None, text, time: GameTime::default() });
    let command = RpgCommand::SetStage { quest: RecordId::new(KETTLE), stage: 10, flags: StageFlags::default(), entry };
    app.world_mut().resource_mut::<Rpg>().state.world.apply(command).unwrap();
    app.update();
    assert_eq!(line(&app), (Some("The Lost Kettle: It is gone. Ask around.".into()), 1), "its entry, without markup");
    save_steps(&mut app, &[(10, "Ask the miller."), (40, "Go to Oda.")]);
    assert_eq!(line(&app), (Some("The Lost Kettle: Ask the miller.".into()), 2));
    save_steps(&mut app, &[(10, "journal-track"), (40, "Go to Oda.")]);
    assert_eq!(line(&app).0.as_deref(), Some("The Lost Kettle: journal-track"));
    app.insert_resource(mw_controls_bevy::strings());
    app.update();
    assert_eq!(line(&app), (Some("The Lost Kettle: Track this quest".into()), 3), "a Fluent key; words are no news");
    stage(&mut app, KETTLE, 40, false);
    assert_eq!(line(&app), (Some("The Lost Kettle: Go to Oda.".into()), 4));
    app.update();
    assert_eq!(line(&app).1, 4);

    // A load says it again without news; what happens next is.
    super::restore(app.world_mut(), PlayerQuests::default());
    app.update();
    assert_eq!(line(&app), (Some("The Lost Kettle: Go to Oda.".into()), 4));
    assert!(told(&mut app, TrackCommand::Untrack));
    app.update();
    assert_eq!(line(&app), (None, 5));
}

/// How often the followed quest was looked for, and its line made.
#[derive(Resource, Default, Debug, PartialEq, Clone, Copy)]
struct Work(u32, u32);

/// [`app`], with `Rpg` marked changed every frame as the scripts' fixed ticks do, and the [`Work`] counted.
fn ticking_app() -> App {
    let mut app = app();
    app.init_resource::<Work>();
    app.add_systems(First, |mut rpg: ResMut<Rpg>| rpg.set_changed());
    app.add_systems(Last, |followed: Res<Followed>, shown: Res<LastShown>, mut work: ResMut<Work>| {
        work.0 += u32::from(followed.is_changed());
        work.1 += u32::from(shown.is_changed());
    });
    app.update();
    app
}

fn set_line(app: &mut App, choice: &str) {
    let mut store = app.world_mut().resource_mut::<Tunables>();
    let id = store.id("quests.hud.tracked_line").unwrap();
    store.set_text(id, choice).unwrap();
    app.update();
}

#[test]
fn ticking_scripts_do_not_look_for_the_quest_again() {
    let mut app = ticking_app();
    stage(&mut app, KETTLE, 10, false);
    app.update();
    let work = |app: &App| *app.world().resource::<Work>();
    let before = work(&app);
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(work(&app), before);
    stage(&mut app, KETTLE, 20, false);
    app.update();
    assert_eq!(work(&app), Work(before.0 + 1, before.1 + 1));
    assert_eq!(line(&app).0.as_deref(), Some("The Lost Kettle: tst_kettle 20"));
}

#[test]
fn a_line_switched_off_is_not_made_and_comes_back_right_without_a_flash() {
    let mut app = ticking_app();
    stage(&mut app, KETTLE, 10, false);
    let (_, changes) = line(&app);
    set_line(&mut app, "off");
    let made = app.world().resource::<Work>().1;
    stage(&mut app, KETTLE, 20, false);
    stage(&mut app, MILL, 10, false);
    stage(&mut app, KETTLE, 100, true);
    assert_eq!(app.world().resource::<Work>().1, made);
    assert_eq!((line(&app), tracked(&app).as_deref()), ((None, changes), Some(MILL)), "the journal still follows");
    set_line(&mut app, "always");
    assert_eq!(line(&app), (Some("The Mill: tst_mill 10".into()), changes));
    stage(&mut app, MILL, 20, false);
    assert_eq!(line(&app), (Some("The Mill: tst_mill 20".into()), changes + 1), "news again");
}

/// All four reach the widget's settings, live.
#[test]
fn an_override_of_the_tunable_changes_when_the_line_shows() {
    let mut app = app();
    app.update();
    let settings = |app: &App| app.world().resource::<QuestLineSettings>().clone();
    assert_eq!(settings(&app), QuestLineSettings::default());
    for (name, value) in [("quests.hud.tracked_line", "on_change"), ("quests.hud.lines", "5"), ("quests.hud.flash_s", "7"), ("quests.hud.fade_s", "1.5")] {
        let mut store = app.world_mut().resource_mut::<Tunables>();
        let id = store.id(name).unwrap();
        store.set_text(id, value).unwrap();
    }
    app.update();
    assert_eq!(settings(&app), QuestLineSettings { shown: TrackedLine::OnChange, lines: 5, flash_s: 7.0, fade_s: 1.5 });
}
