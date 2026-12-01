//! `AIL-2b1`: the shipped AI lab level and data wire into the game's AI on the real records.

use std::sync::Arc;

use bevy::prelude::*;
use mw_ai::schedules::register_schedule_kinds;
use mw_walkers_bevy::ambient::AmbientShelters;
use mw_walkers_bevy::door_pass::NpcRefusedDoors;
use sf_ai::ActorKey;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_vfs::Vfs;
use sf_world_bevy::DoorLinks;

use super::{LEVEL, LabParts, wire};
use crate::ai_ambient::AmbientBuild;
use crate::ai_schedules::ScheduleSwitch;
use crate::level::actors::{self, placed_id};

/// The installed game's records with the builtin mod's schedule patterns, or `None` without an install.
pub(super) fn real_db() -> Option<RecordDb> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let mut db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
    register_schedule_kinds(&mut db).unwrap();
    let builtin = db.add_source("mw", &[]);
    let text = include_str!("../../../mw_mods/data/records/schedules.ron");
    assert!(apply_record_file(&mut db, builtin, text, RecordFormat::Ron).unwrap().errors.is_empty());
    Some(db)
}

/// AIL-2b2: the AI lab's kit loads, every row is a registered action, the quick keys are Alt+5..9; each press
/// answers its exact confirmation: the hours skip forward and hand the span to the AI's fast-forward, `next` /
/// `prev` cycle the cast into `AiSelected`, and the parts a headless run lacks (camera, weather, schedules,
/// bodies) say so; the panel opens on its NPC tab.
#[test]
fn the_ai_lab_kit_runs_each_action_and_confirms_it() {
    use sf_ai_bevy::{AiSelected, AiTimeSkips};
    use sf_scenekit_bevy::{ActiveKit, ScenekitPlugin, press};
    use sf_sky_bevy::sf_ids::GameInstant;
    use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
    use sf_sky_bevy::{GameClock, SkyConfig};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins).init_resource::<ButtonInput<KeyCode>>();
    let kit = crate::level::kit::find(LEVEL).expect("parses").expect("the ai lab has a kit");
    app.insert_resource(ActiveKit { scene: "level-ai".into(), kit });
    app.add_plugins(ScenekitPlugin);
    let cast = vec![(ActorKey(1), "eldafire".to_owned()), (ActorKey(2), "fargoth".to_owned())];
    super::add(&mut app, cast);
    app.insert_resource(GameClock::default()).init_resource::<SkyConfig>().init_resource::<AiTimeSkips>().init_resource::<AiSelected>();
    app.update();

    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let actions = app.world().resource::<sf_scenekit_bevy::KitActions>();
    kit.check_bindings(|_| false, |a| actions.has(a)).expect("every row is an action");
    for id in super::ACTIONS.into_iter().chain(super::HOURS.map(|(id, _)| id)) {
        assert!(actions.has(id), "{id}");
    }
    let keys: Vec<u8> = kit.quick_keys().iter().map(|(k, _)| k.digit()).collect();
    assert_eq!(keys, [5, 6, 7, 8, 9]);

    let mut ok = |id: &str, want: &str| assert_eq!(press(app.world_mut(), id, None).as_deref(), Ok(want), "{id}");
    ok("noon", "skipped to 12:00 (24 h 0 min)");
    ok("dusk", "skipped to 19:00 (7 h 0 min)");
    ok("night", "skipped to 23:00 (4 h 0 min)");
    ok("dawn", "skipped to 06:00 (7 h 0 min)");
    ok("select", "no camera: no NPC on screen");
    ok("door", "no NPC selected");
    ok("sit", "no NPC selected");
    ok("next", "selected: eldafire");
    ok("next", "selected: fargoth");
    ok("next", "selected: eldafire");
    ok("prev", "selected: fargoth");
    ok("door", "the lab has no load door");
    ok("sit", &format!("fargoth: actor {}: no body in a loaded cell", sf_ai_bevy::actor_hex(ActorKey(2))));
    ok("edge", "schedules are off in this run");
    ok("storm", "no weather in this run");
    let world = app.world();
    assert_eq!(world.resource::<AiSelected>().0, Some(ActorKey(2)));
    let noon = GameInstant(12 * MS_PER_HOUR);
    assert_eq!(world.resource::<GameClock>().now, noon.plus(42 * MS_PER_HOUR), "24 + 7 + 4 + 7 h");
    assert_eq!(world.resource::<AiTimeSkips>().pending(), Some((noon, noon.plus(42 * MS_PER_HOUR))), "the AI fast-forwards the span");

    sf_scenekit_bevy::set_open(app.world_mut(), true);
    app.update();
    assert_eq!(app.world_mut().query::<&sf_scenekit_bevy::KitRowNode>().iter(app.world()).count(), 5, "the panel opens on its first tab, the NPC section's five buttons");
}

/// `prev` / `next` wrap over the cast; an empty cast has nothing to step to.
#[test]
fn stepping_the_cast_wraps() {
    use super::step;
    assert_eq!(step(3, None, true), Some(0));
    assert_eq!(step(3, None, false), Some(2));
    assert_eq!(step(3, Some(2), true), Some(0));
    assert_eq!(step(3, Some(0), false), Some(2));
    assert_eq!(step(0, None, true), None);
}

#[test]
fn the_ai_lab_wires_its_schedules_round_shelterers_doors_and_outdoors() {
    let Some(db) = real_db() else { return };
    let (_, level) = crate::level::find(LEVEL).expect("the ai lab level");
    let setups = actors::resolve(&level, &db);
    assert_eq!(setups.len(), 5, "every cast member is a real NPC");
    assert_eq!(actors::resolve_placed(&level, &db).len(), level.placed.len(), "every placed record is real");
    let ws = crate::level::worldspace(&level.name);
    let lab = LabParts { level: Arc::new(level), worldspace: ws.clone(), actors: setups.into() };

    let mut app = App::new();
    crate::ai_ambient::add(&mut app, &db, None);
    crate::ai_schedules::add(&mut app, &db);
    app.insert_resource(DoorLinks(mw_doors_bevy::WorldLinks::build(&db).links)).init_resource::<NpcRefusedDoors>();
    let report = wire(app.world_mut(), &db, &Vfs::builder().build(), &lab);
    assert!(report.is_empty(), "{report:?}");

    let key = |id: &str| ActorKey(lab.actors.iter().find(|a| a.def.id == id).expect(id).placement.0);
    let world = app.world();
    let index = world.resource::<ScheduleSwitch>().rules.index();
    for (id, pattern) in [("clagius clanler", "mw.shop"), ("dralcea arethi", "mw.commoner"), ("dralosa athren", "mw.commoner")] {
        assert_eq!(index.schedules.get(&key(id)).map(|s| s.id.as_str()), Some(pattern), "{id}");
    }
    let build = world.resource::<AmbientBuild>();
    let round = build.placed_rounds.iter().find(|(lighter, _)| *lighter == key("eldafire")).expect("the lab round");
    assert_eq!(round.1.len(), 6);
    for id in ["dralcea arethi", "dralosa athren"] {
        assert!(build.shelterers.contains(&key(id)), "{id} shelters");
    }
    assert!(world.resource::<AmbientShelters>().is_outdoors(&ws), "the lab is outdoors");

    let door = |name: &str| placed_id(LEVEL, lab.level.placed_named(name).expect(name).0);
    let links = &world.resource::<DoorLinks>().0;
    let load = links.iter().find(|l| l.a.door == Some(door("load door"))).expect("the load door's link");
    assert_eq!(load.b.worldspace, mw_world::ids::interior("Balmora, Eight Plates"));
    assert!(!load.two_way);
    assert!(world.resource::<NpcRefusedDoors>().0.contains(&door("locked door")));
    assert!(!world.resource::<NpcRefusedDoors>().0.contains(&door("swing door")));

    // AIL-2b2: `edge` lands `edge_lead_min` (lab data: 2) before the selected NPC's next schedule edge.
    let lab_state = world.resource::<super::AiLab>();
    assert_eq!((lab_state.edge_lead_min, lab_state.load_cell.as_deref()), (2, Some("Balmora, Eight Plates")));
    let schedules = world.resource::<ScheduleSwitch>().wanted(true).expect("schedules on");
    super::add(&mut app, lab.cast());
    let shop = key("clagius clanler");
    app.insert_resource(schedules)
        .insert_resource(sf_sky_bevy::GameClock::default())
        .init_resource::<sf_sky_bevy::SkyConfig>()
        .init_resource::<sf_ai_bevy::AiTimeSkips>()
        .insert_resource(sf_ai_bevy::AiSelected(Some(shop)));
    let text = super::skip_to_edge(app.world_mut());
    assert!(text.starts_with("skipped to ") && text.contains("clagius clanler's edge at "), "{text}");
    let world = app.world();
    let now = world.resource::<sf_sky_bevy::GameClock>().now;
    let schedules = world.resource::<sf_ai_bevy::AiSchedules>();
    let next = schedules.rules().schedule_of(shop).expect("scheduled").next_edge(schedules.calendar(), now);
    assert_eq!(next, Some(now.plus(2 * sf_sky_bevy::sf_ids::clock::MS_PER_MINUTE)), "{text}");
    assert!(world.resource::<sf_ai_bevy::AiTimeSkips>().pending().is_some(), "the skip is fast-forwarded");
}
