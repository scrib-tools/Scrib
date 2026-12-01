//! `MA8f`: scheduled shops lock at night in the game; their keepers pass.

use bevy::ecs::system::RunSystemOnce;
use mw_ai::schedules::register_schedule_kinds;
use mw_walkers_bevy::door_openers::Opener;
use sf_records::{RecordFormat, RecordId, apply_record_file};
use sf_sky_bevy::sf_ids::GameInstant;
use sf_sky_bevy::sf_ids::clock::{MS_PER_HOUR, MS_PER_MINUTE};
use sf_tunables_bevy::Value;
use sf_vfs::{MemSource, Vfs};
use tes3::esp::{
    Cell, CellFlags, Door, FileType, Header, Npc, Plugin, Reference, ServiceFlags, Static, TES3Object, TravelDestination,
};

use super::*;

/// `db` with the builtin mod's schedule records (`mw_mods/data/records/schedules.ron`).
fn with_schedules(mut db: RecordDb) -> RecordDb {
    register_schedule_kinds(&mut db).unwrap();
    let builtin = db.add_source("mw", &[]);
    let text = include_str!("../../mw_mods/data/records/schedules.ron");
    assert!(apply_record_file(&mut db, builtin, text, RecordFormat::Ron).unwrap().errors.is_empty());
    db
}

fn placed(refr_index: u32, id: &str, at: [f32; 3]) -> Reference {
    Reference { refr_index, id: id.into(), translation: at, ..Reference::default() }
}

fn door(refr_index: u32, at: [f32; 3], to_cell: &str, to: [f32; 3]) -> Reference {
    let destination = Some(TravelDestination { translation: to, rotation: [0.0; 3], cell: to_cell.into() });
    Reference { destination, ..placed(refr_index, "door", at) }
}

fn cell(name: &str, grid: Option<(i32, i32)>, refs: Vec<Reference>) -> TES3Object {
    let mut cell = Cell { name: name.into(), ..Cell::default() };
    match grid {
        Some(g) => cell.data.grid = g,
        None => cell.data.flags = CellFlags::IS_INTERIOR,
    }
    for r in refs {
        cell.references.insert((r.mast_index, r.refr_index), r);
    }
    cell.into()
}

/// A Balmora shop: its trader (barters) and the trader's bed inside, its door out, and the street's door in.
fn shop() -> RecordDb {
    let mut trader = Npc { id: "trader".into(), class: "Trader".into(), ..Npc::default() };
    trader.ai_data.services = ServiceFlags::BARTERS_WEAPONS;
    let objects = vec![
        Header { file_type: FileType::Esm, ..Header::default() }.into(),
        Door { id: "door".into(), mesh: "d\\door.nif".into(), ..Door::default() }.into(),
        Static { id: "furn_de_bed_01".into(), mesh: "f\\furn_de_bed_01.nif".into(), ..Static::default() }.into(),
        trader.into(),
        cell("Balmora, Trader", None, vec![
            placed(1, "trader", [200.0, 0.0, 0.0]),
            Reference { owner: Some("trader".into()), ..placed(2, "furn_de_bed_01", [300.0, 0.0, 0.0]) },
            door(3, [0.0; 3], "", [1000.0, 900.0, 0.0]),
        ]),
        cell("Balmora", Some((0, 0)), vec![door(4, [1000.0, 1000.0, 0.0], "Balmora, Trader", [10.0, -100.0, 0.0])]),
    ];
    let bytes = Plugin { objects }.save_bytes().unwrap();
    let vfs = Vfs::builder().mount(MemSource::new("data").with("Test.esm", bytes)).build();
    with_schedules(mw_records::load(&vfs, &["Test.esm".to_owned()]).unwrap().db)
}

/// The game's wiring over `db`: schedules (on; `staggered` = AIX-1's default per-NPC offsets, else every NPC on its
/// pattern's minute), the door graph, the night locks.
fn game(db: &RecordDb, staggered: bool) -> (App, Vec<DoorLink>) {
    let mut app = App::new();
    crate::ai_schedules::add(&mut app, db);
    if !staggered {
        let id = app.world().resource::<crate::ai_schedules::ScheduleStagger>().0;
        app.world_mut().resource_mut::<Tunables>().set(id.into(), Value::Float(0.0)).unwrap();
        app.world_mut().run_system_once(crate::ai_schedules::sync_stagger).unwrap();
    }
    let schedules = app.world().resource::<ScheduleSwitch>().wanted(true).unwrap();
    app.insert_resource(schedules);
    let links = mw_doors_bevy::WorldLinks::build(db).links;
    crate::nav_links::add(&mut app, Some(db), &links);
    add(&mut app, db, &links);
    (app, links)
}

/// Sets the clock to `h:m` of day 1 and runs [`apply_night_locks`].
fn at(app: &mut App, h: u64, m: u64) {
    app.insert_resource(GameClock::new(GameInstant(24 * MS_PER_HOUR + h * MS_PER_HOUR + m * MS_PER_MINUTE), 0.0));
    app.world_mut().run_system_once(apply_night_locks).unwrap();
}

/// How `opener` sees `link` now.
fn seen(app: &App, link: LinkId, opener: &Opener) -> DoorState {
    let state = app.world().resource::<NavDoorStates>().state(link);
    app.world().resource::<DoorOpeners>().state_for(link, state, Some(opener))
}

#[test]
fn a_shop_locks_at_twenty_and_opens_at_eight_and_its_keeper_passes() {
    let db = shop();
    let (mut app, links) = game(&db, false);
    assert_eq!(links.len(), 1, "{links:?}");
    let link = links[0].id();
    let keeper = Opener::of_npc(db.get::<Npc>(&RecordId::new("trader")).unwrap());
    let stranger = Opener { id: "someone".into(), ..Opener::default() };
    let entrance = mw_world::ids::placement_id("Test.esm", 4);
    assert_eq!(app.world().resource::<ShopNightLocks>().links, HashMap::from([(entrance, link)]), "the street door only");

    at(&mut app, 19, 59);
    assert_eq!(app.world().resource::<NavDoorStates>().state(link), DoorState::Closed, "19:59: open");
    at(&mut app, 20, 0);
    assert_eq!(app.world().resource::<NavDoorStates>().state(link), DoorState::Locked, "20:00: locked");
    let lock = &app.world().resource::<ShopNightLocks>().locked[&entrance];
    assert_eq!((lock.level, lock.keepers.clone()), (30, vec!["trader".to_owned()]), "the shop rule's level");
    assert_eq!(seen(&app, link, &keeper), DoorState::Closed, "the keeper passes");
    assert_eq!(seen(&app, link, &stranger), DoorState::Locked, "nobody else");
    at(&mut app, 8, 0);
    assert_eq!(app.world().resource::<NavDoorStates>().state(link), DoorState::Closed, "08:00: open");
    assert!(app.world().resource::<ShopNightLocks>().locked.is_empty());
    assert!(app.world().resource::<DoorOpeners>().0.is_empty(), "the load-time openers back");
}

/// The switch reads the `Tunables` store: off, nothing locks; back on, the night lock returns. Schedules off
/// (Classic) lock nothing either.
#[test]
fn the_night_lock_switch_and_classic_schedules_keep_shops_open() {
    let db = shop();
    let (mut app, links) = game(&db, false);
    let link = links[0].id();
    let id = app.world().resource::<ShopNightLocks>().switch;
    assert!(app.world().resource::<Tunables>().read(id), "on by default (Modern)");
    app.world_mut().resource_mut::<Tunables>().set(id.into(), Value::Bool(false)).unwrap();
    at(&mut app, 22, 0);
    assert_eq!(app.world().resource::<NavDoorStates>().state(link), DoorState::Closed, "off: open as authored");
    app.world_mut().resource_mut::<Tunables>().set(id.into(), Value::Bool(true)).unwrap();
    at(&mut app, 22, 0);
    assert_eq!(app.world().resource::<NavDoorStates>().state(link), DoorState::Locked, "back on");
    let schedules = app.world().resource::<ScheduleSwitch>().id;
    app.world_mut().resource_mut::<Tunables>().set(schedules.into(), Value::Bool(false)).unwrap();
    app.world_mut().run_system_once(sync_schedules).unwrap();
    at(&mut app, 22, 1);
    assert_eq!(app.world().resource::<NavDoorStates>().state(link), DoorState::Closed, "schedules off: Classic");
}

/// Reachability over the real content, hours staggered as in the game (each keeper within 20 game minutes of
/// 08:00 / 20:00): at 20:30 Balmora's scheduled shops lock their street doors and each keeper passes its own; at
/// 08:30 every one is open again. Counts printed.
#[test]
fn real_install_balmora_shops_lock_at_night_and_their_keepers_pass() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let db = with_schedules(mw_records::load(&vfs, &install.game_files()).unwrap().db);
    let (mut app, _) = game(&db, true);
    at(&mut app, 20, 30);
    let world = app.world();
    let locks = world.resource::<ShopNightLocks>();
    let index = world.resource::<ScheduleSwitch>().rules.index();
    let in_balmora: HashSet<&str> = index
        .keepers
        .values()
        .filter(|k| k.shop.0.as_str().to_ascii_lowercase().starts_with("balmora,"))
        .map(|k| k.npc.as_str())
        .collect();
    let balmora: Vec<(&PlacementId, &NightLock)> = locks
        .locked
        .iter()
        .filter(|(d, l)| locks.links.contains_key(*d) && l.keepers.iter().any(|k| in_balmora.contains(k.as_str())))
        .collect();
    println!("20:30: {} entrances locked ({} in Balmora)", locks.locked.len(), balmora.len());
    assert!(!balmora.is_empty(), "Balmora's shops lock");
    for (door, lock) in &balmora {
        let link = locks.links[*door];
        assert_eq!(world.resource::<NavDoorStates>().state(link), DoorState::Locked);
        let keeper = db.get::<Npc>(&RecordId::new(&lock.keepers[0])).expect("the keeper's record");
        assert_eq!(seen(&app, link, &Opener::of_npc(keeper)), DoorState::Closed, "{} passes", lock.keepers[0]);
    }
    at(&mut app, 8, 30);
    assert!(app.world().resource::<ShopNightLocks>().locked.is_empty(), "08:30: every shop open");
}
