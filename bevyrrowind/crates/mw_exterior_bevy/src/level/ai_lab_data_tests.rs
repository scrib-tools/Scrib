//! `AIL-2a2`: the AI lab data lands in each index through its insertion API; names that resolve to nothing
//! are report lines; a mod's file wins over the shipped one.

use std::collections::HashSet;

use bevy::math::{Quat, Vec2, Vec3};
use mw_ai::LampRounds;
use mw_ai::lab::{AiLabData, vfs_path};
use mw_ai::schedules::{QuestSafety, ScheduleIndex, register_schedule_kinds};
use sf_ai::ActorKey;
use sf_calendar::{Calendar, CalendarView};
use sf_coords::{WorldPos, WorldTransform};
use sf_level::Level;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_world::{DoorLink, LinkEnd};
use tes3::esp::{AiPackage, AiWanderPackage, Npc};

use super::{LabCx, LabIndexes, feed, load};
use crate::level::actors::{self, placed_id};

const LEVEL: &str = r#"(
    name: "ai-feed",
    cameras: [(name: "top", eye: (0.0, 20.0, 0.0), target: (0.0, 0.0, 1.0))],
    spawns: [
        (name: "counter", at: (2.0, 0.0, 3.0)),
        (name: "w1", at: (10.0, 0.0, 0.0)),
        (name: "w2", at: (12.0, 0.0, 0.0)),
        (name: "lamps", at: (20.0, 0.0, 0.0)),
    ],
    objects: [(name: "floor", shape: Ground(size: (60.0, 60.0)))],
    actors: [
        (id: "keeper", spawn: "counter", ai: true),
        (id: "walker one", spawn: "w1", ai: true),
        (id: "walker two", spawn: "w2", ai: true),
        (id: "lighter", spawn: "lamps", ai: true),
    ],
    placed: [
        (name: Some("bed a"), id: "bed", at: (4.0, 0.0, -6.0)),
        (name: Some("lamp 1"), id: "lamp", at: (20.0, 0.0, 2.0)),
        (name: Some("lamp 2"), id: "lamp", at: (20.0, 0.0, 6.0)),
        (name: Some("locked door"), id: "door", at: (-5.0, 0.0, 0.0)),
        (name: Some("load door"), id: "door", at: (-5.0, 0.0, 8.0), yaw: 90.0),
        (name: Some("far door"), id: "door", at: (-5.0, 0.0, 16.0)),
        (name: Some("lost door"), id: "door", at: (-5.0, 0.0, 24.0)),
    ],
)"#;

const DATA: &str = r#"(
    edge_lead_min: 2,
    schedules: [
        (actor: "keeper", pattern: "mw.shop", bed: Some("bed a")),
        (actor: "walker one", pattern: "mw.commoner", bed: Some("bed z")),
        (actor: "Walker Two", pattern: "mw.commoner", bed: Some("bed a")),
        (actor: "ghost", pattern: "mw.commoner"),
    ],
    lamp_round: Some((lamplighter: "lighter", lamps: ["lamp 1", "lamp 2", "lamp 9"])),
    doors: [
        (placed: "locked door", locked: true),
        (placed: "load door", to: Some((cell: "Balmora, Eight Plates"))),
        (placed: "far door", to: Some((cell: "Elsewhere", at: Some((1.0, 2.0, 3.0)), yaw: 90.0))),
        (placed: "lost door", to: Some((cell: "Nowhere"))),
        (placed: "no such door", locked: true),
    ],
)"#;

fn walker(id: &str) -> Npc {
    Npc {
        id: id.into(),
        class: "Commoner".into(),
        ai_packages: vec![AiPackage::Wander(AiWanderPackage { distance: 512, ..AiWanderPackage::default() })],
        ..Npc::default()
    }
}

/// The record kinds, the builtin mod's schedule patterns and the level's four NPCs.
fn db() -> RecordDb {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    register_schedule_kinds(&mut db).unwrap();
    let builtin = db.add_source("mw", &[]);
    let text = &mw_base::GAME.text("records/schedules.ron");
    let outcome = apply_record_file(&mut db, builtin, text, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let src = db.add_source("test.esp", &[]);
    for id in ["keeper", "walker one", "walker two", "lighter"] {
        db.define(src, RecordId::new(id), walker(id)).unwrap();
    }
    db
}

fn pose(x: f64, y: f64, z: f64) -> WorldTransform {
    WorldTransform { pos: WorldPos::from_f64(bevy::math::DVec3::new(x, y, z)), rotation: Quat::IDENTITY, scale: Vec3::ONE }
}

#[test]
fn each_feed_lands_in_its_index_and_unknown_names_are_report_lines() {
    let level = Level::parse(LEVEL).expect("level");
    let db = db();
    let ws = crate::level::worldspace(&level.name);
    let setups = actors::resolve(&level, &db);
    assert_eq!(setups.len(), 4);
    let cal = CalendarView::new(&Calendar::default()).unwrap();
    let safety = QuestSafety::default();
    let cx = LabCx { level: &level, worldspace: &ws, actors: &setups, db: &db, cal: &cal, safety: &safety };

    // The world's own link into the tavern: the load door arrives where it does.
    let tavern = mw_world::ids::interior("Balmora, Eight Plates");
    let inside = pose(5.0, 1.0, 5.0);
    let street = LinkEnd { worldspace: mw_world::ids::exterior(), frame: pose(0.0, 0.0, 0.0), arrival: pose(0.0, 0.0, 1.0), door: None, extent: Vec2::ZERO };
    let world_link = DoorLink { a: street, b: LinkEnd { worldspace: tavern.clone(), frame: inside, arrival: inside, door: None, extent: Vec2::ZERO }, two_way: true };

    let (mut schedules, mut rounds, mut links, mut refused) = (ScheduleIndex::default(), LampRounds::default(), vec![world_link], HashSet::new());
    let mut owned = Vec::new();
    let mut out = LabIndexes { schedules: &mut schedules, rounds: &mut rounds, links: &mut links, refused: &mut refused, owned: &mut owned };
    let data = AiLabData::parse(DATA).expect("data");
    let report = feed(&data, &cx, &mut out);

    assert_eq!(
        report,
        [
            "schedule walker one on mw.commoner: no placed \"bed z\"",
            "schedule ghost on mw.commoner: no level actor \"ghost\"",
            "lamp round: no placed \"lamp 9\"",
            "door lost door: no door leads into \"Nowhere\"; give `at`",
            "door: no placed \"no such door\"",
        ]
    );

    // Schedules: the keeper and walker two, posted at their spawns.
    let key = |i: usize| ActorKey(setups[i].placement.0);
    assert_eq!(schedules.schedules.keys().copied().collect::<Vec<_>>(), {
        let mut k = vec![key(0), key(2)];
        k.sort();
        k
    });
    assert_eq!(schedules.schedules[&key(0)].id.as_str(), "mw.shop");
    assert_eq!(schedules.schedules[&key(2)].id.as_str(), "mw.commoner");

    // The lamp round: the two named lamps, town = the level.
    let [round] = &rounds.rounds[..] else { panic!("{:?}", rounds.rounds) };
    assert_eq!((round.town.as_str(), round.lamplighter), ("ai-feed", key(3)));
    let mut lamps = vec![placed_id("ai-feed", 1), placed_id("ai-feed", 2)];
    lamps.sort();
    let mut got = round.lamps.clone();
    got.sort();
    assert_eq!(got, lamps);

    // Doors: the locked one refused, two one-way links out of the lab.
    assert_eq!(refused, HashSet::from([placed_id("ai-feed", 3)]));
    let [_, load, far] = &links[..] else { panic!("{} links", links.len()) };
    assert_eq!((load.a.worldspace.clone(), load.a.door, load.two_way), (ws.clone(), Some(placed_id("ai-feed", 4)), false));
    assert_eq!((load.b.worldspace.clone(), load.b.arrival.pos), (tavern, inside.pos));
    assert_eq!(far.a.door, Some(placed_id("ai-feed", 5)));
    assert_eq!(far.b.worldspace, mw_world::ids::interior("Elsewhere"));
    assert_eq!(far.b.arrival.pos, WorldPos::from_f64(bevy::math::DVec3::new(1.0, 2.0, 3.0)));
}

#[test]
fn a_mods_lab_file_wins_and_a_typo_in_it_is_an_error() {
    let empty = sf_vfs::Vfs::builder().build();
    let (lab, path) = ("ai-lab", vfs_path("ai-lab"));
    assert_eq!(load(&empty, lab), Ok(Some(AiLabData::builtin(lab).unwrap())));
    assert_eq!(load(&empty, "no such level"), Ok(None));
    let modded = sf_vfs::Vfs::builder().mount(sf_vfs::MemSource::new("mod").with(&path, "(edge_lead_min: 9)")).build();
    assert_eq!(load(&modded, lab).map(|d| d.map(|d| d.edge_lead_min)), Ok(Some(9)));
    let typo = sf_vfs::Vfs::builder().mount(sf_vfs::MemSource::new("mod").with(&path, "(edge_lead_mn: 9)")).build();
    assert!(load(&typo, lab).unwrap_err().contains("edge_lead_mn"));
}
