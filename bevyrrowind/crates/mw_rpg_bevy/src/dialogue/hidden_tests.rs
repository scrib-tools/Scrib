//! `Disable`, `Enable` and `GetDisabled` from a script or a line to the world's placement overlay (DQ-7), over made-up
//! records, and on to the bodies of a streamed place.

use std::sync::{Arc, PoisonError};
use std::time::Duration;

use bevy_app::{App, TaskPoolPlugin};
use bevy_asset::{AssetApp, AssetPlugin};
use bevy_ecs::prelude::*;
use bevy_mesh::MeshPlugin;
use bevy_pbr::StandardMaterial;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_rpg::NoSheets;
use sf_character_bevy::CharacterPlacement;
use sf_coords::{WorldPos, WorldTransform};
use sf_records::RecordDb;
use sf_rpg::ActorKey;
use sf_world::{IndexParams, IndexedPlacement, MemoryIndex, Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef};
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{
    ActiveWorldspace, PlacementSpawner, PlacementSpawners, SpawnCx, Streaming, StreamingAnchor, StreamingConfig, WorldIndexSource, WorldOverlay,
    WorldStreamingPlugin, WorldspaceRegistry, to_grid,
};
use tes3::esp::{Cell, Container, Dialogue, DialogueInfo, DialogueType2, Door, GlobalValue, GlobalVariable, Npc, Reference, Script};

use super::local_scripts::{RegionCell, ScriptRegion};
use super::{ActiveTalk, Rpg, TalkCause, global_scripts, id};

/// The scripted chest and the unscripted door of the cell.
const CHEST: u32 = 1;
const DOOR: u32 = 2;
/// The scripted person of the cell.
const WANDERER: u32 = 3;
/// Who ends character generation.
const OFFICER: u32 = 4;
/// A person without a script, its key made up.
const SELA: ActorKey = ActorKey(77);

fn placed(refr_index: u32) -> PlacementId {
    mw_world::ids::placement_id("test", refr_index)
}

/// One cell with `h_chest`, whose script runs `body`, `h_door` and `h_wanderer`, whose script runs `person`; `sela`, whose greeting's result is `greeting`; the
/// global `h_seen`.
fn records(body: &str, greeting: &str, person: &str) -> RecordDb {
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
    let text = format!("Begin h_walk\nshort n\nset n to n + 1\n{person}\nEnd\n");
    db.define(src, id("h_walk"), Script { id: "h_walk".into(), text, ..Default::default() }).unwrap();
    db.define(src, id("h_wanderer"), Npc { id: "h_wanderer".into(), script: "h_walk".into(), ..Default::default() }).unwrap();
    let mut cell = Cell::default();
    for (refr_index, base) in [(CHEST, "h_chest"), (DOOR, "h_door"), (WANDERER, "h_wanderer")] {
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
    let mut app = unfinished(body, greeting, "");
    app.finish();
    // The first frame has no time to tick over.
    app.update();
    app
}

/// [`game`] before its first frame, the wanderer's script running `person`.
fn unfinished(body: &str, greeting: &str, person: &str) -> App {
    let mut rpg = Rpg::new(Arc::new(records(body, greeting, person))).unwrap();
    assert!(rpg.add_actor(SELA, &id("sela"), "Balmora"));
    with_scripts(rpg)
}

/// `rpg` with its scripts and an overlay, the player in the cell; before its first frame.
fn with_scripts(rpg: Rpg) -> App {
    with_scripts_then(rpg, |_| {})
}

/// [`with_scripts`], `then` done to the game once the scripts are read.
fn with_scripts_then(mut rpg: Rpg, then: impl FnOnce(&mut Rpg)) -> App {
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<WorldOverlay>();
    global_scripts::add(&mut app, &mut rpg);
    then(&mut rpg);
    app.insert_resource(ScriptRegion { centre: Some(RegionCell::Exterior(0, 0)), player: None }).insert_resource(rpg);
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

/// Without character generation its last lines still hide and show what they name, in the first frame and once: here the
/// officer himself and the chest. A load before that keeps its own.
#[test]
fn a_skipped_chargen_hides_what_its_last_lines_hide() {
    let start = |loaded: bool| {
        let mut db = records("", "", "");
        let src = db.add_source("officer", &[]);
        db.define(src, id("chargen captain"), Npc { id: "chargen captain".into(), ..Default::default() }).unwrap();
        let mut cell = Cell::default();
        for (refr_index, base) in [(CHEST, "h_chest"), (OFFICER, "chargen captain")] {
            cell.references.insert((0, refr_index), Reference { mast_index: 0, refr_index, id: base.into(), ..Reference::default() });
        }
        db.define(src, mw_records::keys::exterior((0, 0)), cell).unwrap();
        let dial = Dialogue { id: "duties".into(), dialogue_type: DialogueType2::Topic, ..Dialogue::default() };
        let mut info = DialogueInfo {
            id: "d1".into(),
            speaker_id: "chargen captain".into(),
            script_text: "Disable\n\"h_chest\"->Disable".into(),
            ..DialogueInfo::default()
        };
        info.data.speaker_rank = -1;
        info.data.player_rank = -1;
        db.define(src, mw_records::keys::info(&dial, &info), info).unwrap();
        db.define(src, id("duties"), dial).unwrap();
        let mut app = with_scripts_then(Rpg::new(Arc::new(db)).unwrap(), |rpg| {
            rpg.skip_chargen();
            if loaded {
                rpg.forget_new_game_toggles();
            }
        });
        app.finish();
        // The first frame has no time to tick over.
        app.update();
        app.update();
        app
    };
    let mut app = start(false);
    assert!(hidden(&app, placed(OFFICER)) && hidden(&app, placed(CHEST)));
    // Once: whoever shows him again is not overruled.
    app.insert_resource(WorldOverlay::default());
    app.update();
    assert!(!hidden(&app, placed(OFFICER)));
    let app = start(true);
    assert!(!hidden(&app, placed(OFFICER)) && !hidden(&app, placed(CHEST)));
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

/// A door without a script goes and comes when a script or a line names it.
#[test]
fn a_thing_without_a_script_answers_to_its_name() {
    let mut app = game("if ( n == 2 )\n\"h_door\"->Disable\nendif\nset h_seen to \"h_door\"->GetDisabled", "");
    app.update();
    assert!(!hidden(&app, placed(DOOR)));
    app.update();
    assert!(hidden(&app, placed(DOOR)));
    assert!((seen(&app) - 1.0).abs() < f32::EPSILON);
    let mut app = game("", "\"h_door\"->Disable");
    app.update();
    app.world_mut().resource_mut::<Rpg>().open(SELA, &NoSheets).unwrap();
    assert!(hidden(&app, placed(DOOR)));
}

/// A door without a script that no script and no line names has no name: the console says so.
#[test]
fn an_unknown_name_is_said() {
    let mut app = game("", "");
    let said = app.world_mut().resource_mut::<Rpg>().run_console("\"h_door\"->Disable", None, &NoSheets).unwrap();
    assert_eq!(said, ["note: Disable: h_door names nothing"]);
    assert!(!hidden(&app, placed(DOOR)));
}

/// A person's body, bare: where the cell's load puts it.
struct Bodies;

impl PlacementSpawner for Bodies {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, p: &IndexedPlacement) -> u32 {
        world.spawn((CharacterPlacement(p.placement.id), cx.local, ChildOf(cx.parent)));
        1
    }
    fn needs_model(&self, _: &IndexedPlacement) -> bool {
        false
    }
}

/// Puts the wanderer and Sela on the ground of a loaded, active cell of `app`'s world.
fn in_a_loaded_place(app: &mut App) {
    let ws = mw_world::ids::exterior();
    let person = |id| Placement {
        id,
        base: RecordRef::new("NPC_", "h_person"),
        model: None,
        transform: WorldTransform { pos: WorldPos::ORIGIN, ..WorldTransform::IDENTITY },
        class: PlacementClass::Actor,
        flags: PlacementFlags::empty(),
    };
    let params = IndexParams { far_min_radius: f32::MAX, ..IndexParams::default() };
    let (pages, _) = sf_world::build_pages(&params, vec![person(placed(WANDERER)), person(PlacementId(SELA.0))], &|_| None);
    let directory = sf_world::build_directory(ws.clone(), &params, &pages);
    let mut index = MemoryIndex::new();
    index.insert(&sf_world::WorldIndex { directory, pages, stats: sf_world::IndexStats::default() });
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default(), MeshPlugin))
        .init_asset::<StandardMaterial>()
        .add_plugins(WorldStreamingPlugin { config: StreamingConfig::default() })
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())));
    mw_walkers_bevy::hidden::add(app);
    crate::hidden::add(app);
    app.finish();
    app.cleanup();
    let mut spawners = PlacementSpawners::default();
    spawners.set(PlacementClass::Actor, Arc::new(Bodies));
    app.insert_resource(spawners);
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws).root;
    let (cell, transform) = to_grid(WorldPos::ORIGIN);
    app.world_mut().spawn((cell, transform, StreamingAnchor::visual(), FloatingOrigin, ChildOf(root)));
    app.world_mut().spawn((cell, transform, StreamingAnchor::gameplay(), ChildOf(root)));
}

fn bodies(app: &mut App, id: PlacementId) -> usize {
    let world = app.world_mut();
    world.query::<&CharacterPlacement>().iter(world).filter(|p| p.0 == id).count()
}

/// Frames until `id` has `count` bodies in a settled place.
fn until(app: &mut App, id: PlacementId, count: usize) {
    for _ in 0..20_000 {
        app.update();
        if bodies(app, id) == count && app.world().resource::<Streaming>().is_idle() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("never {count} bodies");
}

/// A script hides its own person: the body goes, the script runs on, and shows them again in the same loaded place.
#[test]
fn a_script_takes_its_own_person_away_and_brings_them_back() {
    // The global counts the ticks the script ran hidden.
    let step = "if ( h_seen == 1 )\nDisable\nset h_seen to 2\nelseif ( h_seen >= 2 )\nset h_seen to h_seen + GetDisabled\nif ( h_seen == 8 )\nEnable\nset h_seen to 0\nendif\nendif";
    let mut app = unfinished("", "", step);
    let wanderer = placed(WANDERER);
    in_a_loaded_place(&mut app);
    until(&mut app, wanderer, 1);
    app.world_mut().resource_mut::<Rpg>().state.globals.insert(id("h_seen"), 1.0);
    app.update();
    assert!(hidden(&app, wanderer));
    assert_eq!((bodies(&mut app, wanderer), bodies(&mut app, PlacementId(SELA.0))), (0, 1), "gone the same tick, alone");
    app.update();
    assert!(seen(&app) > 2.0, "their script runs on");
    until(&mut app, wanderer, 1);
    assert!(!hidden(&app, wanderer));
}

/// A line hides who says it: they stay until the talk is over.
#[test]
fn who_hides_in_their_own_line_goes_after_the_talk() {
    let mut app = unfinished("", "Disable", "");
    let sela = PlacementId(SELA.0);
    in_a_loaded_place(&mut app);
    until(&mut app, sela, 1);
    let (talk, _) = app.world_mut().resource_mut::<Rpg>().open(SELA, &NoSheets).unwrap();
    let screen = app.world_mut().spawn_empty().id();
    app.insert_resource(ActiveTalk { talk, screen, cause: TalkCause::Activate });
    for _ in 0..5 {
        app.update();
    }
    assert!(hidden(&app, sela));
    assert_eq!(bodies(&mut app, sela), 1, "the last line is still read");
    app.world_mut().remove_resource::<ActiveTalk>();
    app.update();
    assert_eq!(bodies(&mut app, sela), 0);
}
