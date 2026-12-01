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
fn real_db() -> Option<RecordDb> {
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
    crate::ai_ambient::add(&mut app, &db);
    crate::ai_schedules::add(&mut app, &db);
    app.insert_resource(DoorLinks(mw_doors_bevy::WorldLinks::build(&db).links)).init_resource::<NpcRefusedDoors>();
    let report = wire(app.world_mut(), &db, &Vfs::builder().build(), &lab);
    assert!(report.is_empty(), "{report:?}");

    let key = |id: &str| ActorKey(lab.actors.iter().find(|a| a.def.id == id).expect(id).placement.0);
    let world = app.world();
    let index = &world.resource::<ScheduleSwitch>().rules.index;
    for (id, pattern) in [("clagius clanler", "mw.shop"), ("dralcea arethi", "mw.commoner"), ("dralosa athren", "mw.commoner")] {
        assert_eq!(index.schedules.get(&key(id)).map(|s| s.id.as_str()), Some(pattern), "{id}");
    }
    let build = world.resource::<AmbientBuild>();
    let round = build.rounds.iter().find(|(lighter, _)| *lighter == key("eldafire")).expect("the lab round");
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
}
