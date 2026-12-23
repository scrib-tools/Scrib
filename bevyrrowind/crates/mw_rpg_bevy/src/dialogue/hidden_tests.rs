//! `Disable`, `Enable` and `GetDisabled` from a script or a line to the world's placement overlay (DQ-7), over made-up
//! records.

use std::sync::{Arc, PoisonError};
use std::time::Duration;

use bevy_app::App;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_rpg::NoSheets;
use sf_records::RecordDb;
use sf_rpg::ActorKey;
use sf_world::PlacementId;
use sf_world_bevy::WorldOverlay;
use tes3::esp::{Cell, Container, Dialogue, DialogueInfo, DialogueType2, Door, GlobalValue, GlobalVariable, Npc, Reference, Script};

use super::local_scripts::{RegionCell, ScriptRegion};
use super::{Rpg, global_scripts, id};

/// The scripted chest and the unscripted door of the cell.
const CHEST: u32 = 1;
const DOOR: u32 = 2;
/// A person without a script, its key made up.
const SELA: ActorKey = ActorKey(77);

fn placed(refr_index: u32) -> PlacementId {
    mw_world::ids::placement_id("test", refr_index)
}

/// One cell with `h_chest`, whose script runs `body`, and `h_door`; `sela`, whose greeting's result is `greeting`; the
/// global `h_seen`.
fn records(body: &str, greeting: &str) -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let global = GlobalVariable { id: "h_seen".into(), value: GlobalValue::Short(0), ..Default::default() };
    db.define(src, id("h_seen"), global).unwrap();
    let text = format!("Begin h_blink\nshort n\nset n to n + 1\n{body}\nEnd\n");
    db.define(src, id("h_blink"), Script { id: "h_blink".into(), text, ..Default::default() }).unwrap();
    db.define(src, id("h_chest"), Container { id: "h_chest".into(), script: "h_blink".into(), ..Default::default() }).unwrap();
    db.define(src, id("h_door"), Door { id: "h_door".into(), ..Default::default() }).unwrap();
    db.define(src, id("sela"), Npc { id: "sela".into(), name: "Sela".into(), ..Default::default() }).unwrap();
    let mut cell = Cell::default();
    for (refr_index, base) in [(CHEST, "h_chest"), (DOOR, "h_door")] {
        cell.references.insert((0, refr_index), Reference { mast_index: 0, refr_index, id: base.into(), ..Reference::default() });
    }
    db.define(src, mw_records::keys::exterior((0, 0)), cell).unwrap();
    let dial = Dialogue { id: "Greeting 0".into(), dialogue_type: DialogueType2::Greeting, ..Dialogue::default() };
    let mut info = DialogueInfo {
        id: "g1".into(),
        text: "Farewell.".into(),
        speaker_id: "sela".into(),
        script_text: greeting.into(),
        ..DialogueInfo::default()
    };
    info.data.speaker_rank = -1;
    info.data.player_rank = -1;
    db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
    db.define(src, id("Greeting 0"), dial).unwrap();
    db
}

/// The game's scripts and overlay, the player in the chest's cell. One `update` is one fixed tick.
fn game(body: &str, greeting: &str) -> App {
    let mut rpg = Rpg::new(Arc::new(records(body, greeting))).unwrap();
    assert!(rpg.add_actor(SELA, &id("sela"), "Balmora"));
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<WorldOverlay>();
    global_scripts::add(&mut app, &mut rpg);
    app.insert_resource(ScriptRegion { centre: Some(RegionCell::Exterior(0, 0)), player: None }).insert_resource(rpg);
    app.finish();
    // The first frame has no time to tick over.
    app.update();
    app
}

fn hidden(app: &App, id: PlacementId) -> bool {
    app.world().resource::<WorldOverlay>().0.read().unwrap_or_else(PoisonError::into_inner).is_disabled(id)
}

fn seen(app: &App) -> f32 {
    app.world().resource::<Rpg>().state.globals.get(&id("h_seen")).copied().unwrap_or(0.0)
}

/// A script hides its own object; it runs on, reads that it is hidden, and shows it again. Nothing else in the cell is hidden.
#[test]
#[allow(clippy::float_cmp, reason = "0 and 1, stored exactly")]
fn a_hidden_objects_script_runs_on_and_shows_it_again() {
    let mut app = game("set h_seen to GetDisabled\nif ( n == 2 )\nDisable\nelseif ( n == 4 )\nEnable\nendif", "");
    let mut read = Vec::new();
    for _ in 0..6 {
        app.update();
        read.push((hidden(&app, placed(CHEST)), seen(&app)));
        assert!(!hidden(&app, placed(DOOR)));
    }
    assert_eq!(read, [(false, 0.0), (true, 0.0), (true, 1.0), (false, 1.0), (false, 0.0), (false, 0.0)]);
}

/// Another world overlay (back to the menu, a new game) is the one scripts hide things in from then on.
#[test]
fn scripts_hide_things_in_the_overlay_of_the_day() {
    let mut app = game("Disable", "");
    app.update();
    assert!(hidden(&app, placed(CHEST)));
    app.insert_resource(WorldOverlay::default());
    app.update();
    assert!(hidden(&app, placed(CHEST)));
}

/// A line's result hides the person who said it, and the talk goes on; the console shows them again by name.
#[test]
fn a_line_hides_its_speaker_and_the_console_shows_them() {
    let mut app = game("", "Disable");
    app.update();
    let sela = PlacementId(SELA.0);
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    let (talk, _) = rpg.open(SELA, &NoSheets).unwrap();
    assert_eq!(talk.speaker, SELA);
    assert!(hidden(&app, sela));
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    rpg.run_console("\"sela\"->Enable", None, &NoSheets).unwrap();
    // Without a selection a bare call means the player, who is never hidden.
    rpg.run_console("Disable", None, &NoSheets).unwrap();
    assert!(!hidden(&app, sela));
    assert_eq!(app.world().resource::<WorldOverlay>().0.read().unwrap().disabled().count(), 0);
}

/// A door without a script has no name the scripts know yet: the console says so.
#[test]
fn an_unknown_name_is_said() {
    let mut app = game("", "");
    let said = app.world_mut().resource_mut::<Rpg>().run_console("\"h_door\"->Disable", None, &NoSheets).unwrap();
    assert_eq!(said, ["note: Disable: h_door names nothing"]);
    assert!(!hidden(&app, placed(DOOR)));
}
