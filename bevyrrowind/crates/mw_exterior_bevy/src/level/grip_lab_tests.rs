//! `OU5a`: the grip lab's kit and its reachability (CONTRIBUTING "A check is proven reachable first"), what the owner's
//! IN-OU-grip check asks:
//! - the kit loads, its rows are the lab's actions, its quick keys Alt+5 and Alt+6 (free in the game's bindings), and
//!   each press answers its confirmation;
//! - over the real install and the base mod's `object_use.ron`: every prop on the table is a loose item record whose
//!   class verb (take, a book's read) gets the second verb Carry (the controls' secondary interact, Q:
//!   `mw_controls_bevy` tests) and whose binding names a prop class with a `carry` use (the `IN35` `HeldProp` path); the
//!   chair is a `chair` (its sit leads in through `chair.pull_out` from the stand spot) and the stool a `stool`;
//! - the errand: on the level's own navmesh the NPC's spawn reaches the bucket within `ai.errand.reach_m` and the
//!   player's start from there.

use mw_interaction::activation::{RecordClass, primary};
use mw_interaction_bevy::PackVocabulary;
use mw_interaction_bevy::carry::class_second;
use mw_interaction_bevy::data::rebuild;
use sf_interaction_bevy::sf_interaction::data::register_kinds;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::sf_interaction::data::ObjectFacts;
use sf_interaction_bevy::{InteractionData, InteractionDataChanged, ObjectUseChanged, ObjectUseData};
use sf_nav::{Goal, NavBackend, PathQuery, PathStatus, QueryFilter};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_scenekit_bevy::{ActiveKit, ScenekitPlugin, press};
use sf_world::Location;

use super::*;

static OBJECT_USE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/object_use.ron"));
/// The table's props (the level's `placed` names) and their classes.
const TABLE: [(&str, &str); 6] = [("cup", "cup"), ("bottle", "bottle"), ("book", "book"), ("hammer", "hammer"), ("bucket", "bucket"), ("broom", "broom")];
/// The real install's records (skip without one).
fn real_db() -> Option<RecordDb> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    Some(mw_records::load(&vfs, &install.game_files()).unwrap().db)
}

fn level() -> sf_level::Level {
    crate::level::find(LEVEL).expect("the grip lab level").1
}

/// `OU5a`: the kit's rows are the lab's actions on Alt+5 and Alt+6; `reload` answers what the table holds and `fetch`
/// without a player body says so (nothing sent).
#[test]
fn the_grip_lab_kit_answers_each_press() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).init_resource::<ButtonInput<KeyCode>>();
    let kit = crate::level::kit::find(LEVEL).expect("parses").expect("the grip lab has a kit");
    app.insert_resource(ActiveKit { scene: "level-grip-lab".into(), kit });
    app.add_plugins(ScenekitPlugin);
    add(&mut app);
    app.update();
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let actions = app.world().resource::<sf_scenekit_bevy::KitActions>();
    kit.check_bindings(|_| false, |a| actions.has(a)).expect("every row is an action");
    for id in ACTIONS {
        assert!(actions.has(id), "{id}");
    }
    let keys: Vec<u8> = kit.quick_keys().iter().map(|(k, _)| k.digit()).collect();
    assert_eq!(keys, [5, 6]);
    assert_eq!(press(app.world_mut(), "reload", None), Ok("object_use.ron: not loaded".to_owned()));
    assert_eq!(press(app.world_mut(), "fetch", None), Ok("no player body".to_owned()));
    assert!(app.world_mut().resource_mut::<Messages<StartErrand>>().drain().next().is_none());
    // A rebuild shows on the toast.
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, &OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    app.add_message::<InteractionDataChanged>();
    rebuild(app.world_mut(), &db);
    app.update();
    let toast = app.world().resource::<KitToast>().text.clone();
    assert!(toast.starts_with("object_use.ron reloaded: ") && toast.ends_with(", 0 issues"), "{toast}");
    assert_eq!(press(app.world_mut(), "reload", None).unwrap(), toast.replace(" reloaded", ""));
}

/// `OU5a` reachability over the real install (skips without one): the table's props are grabbable (Carry, a carry
/// use of their class), the chair leads its sit in from a stand spot, the stool is a stool.
#[test]
fn every_prop_on_the_grip_lab_table_offers_carry_and_rides_a_carry_use() {
    let level = level();
    let Some(mut db) = real_db() else { return };
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw-object-use", &[]);
    assert!(apply_record_file(&mut db, src, &OBJECT_USE, RecordFormat::Ron).unwrap().errors.is_empty());
    let mut app = App::new();
    app.add_message::<InteractionDataChanged>().add_message::<ObjectUseChanged>();
    app.insert_resource(PackVocabulary(mw_interaction::data::vocabulary()));
    rebuild(app.world_mut(), &db);
    let (defs, uses) = (app.world().resource::<InteractionData>(), app.world().resource::<ObjectUseData>());
    let placed = |name: &str| level.placed.iter().find(|p| p.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("{name} placed"));
    let class_of = |id: &str, kind: &str| defs.prop_class(&ObjectFacts { record: RecordId::new(id), model: None, class: TagId::of(kind) }).cloned();
    for (name, class) in TABLE {
        let p = placed(name);
        let id = RecordId::new(&p.id);
        let (kind, record) = if db.get::<tes3::esp::MiscItem>(&id).is_some() {
            ("misc", RecordClass::MiscItem)
        } else if db.get::<tes3::esp::Book>(&id).is_some() {
            ("book", RecordClass::Book)
        } else if db.get::<tes3::esp::RepairItem>(&id).is_some() {
            ("repa", RecordClass::RepairItem)
        } else {
            panic!("{name}: {} is no loose item record", p.id);
        };
        let verb = primary(record, |_| false, |_| true).map(|r| TagId::of(r.verb));
        assert_eq!(class_second(verb), Some(TagId::of(mw_interaction::activation::verb::CARRY)), "{name}: Carry offered");
        assert_eq!(class_of(&p.id, kind), Some(RecordId::new(class)), "{name}: bound to its class");
        let carry = uses.table().get(&RecordId::new(&format!("{class}.carry")));
        assert!(carry.is_some_and(|u| !u.grips.is_empty()), "{name}: a {class}.carry use with grips");
        assert!(p.at.y > 0.7, "{name} stands on the table");
    }
    let chair = placed("chair");
    assert!(db.get::<tes3::esp::Static>(&RecordId::new(&chair.id)).is_some(), "the chair is a furniture static");
    assert_eq!(class_of(&chair.id, "stat"), Some(RecordId::new("chair")));
    let lead = uses.table().get(&RecordId::new("chair.pull_out")).expect("the chair's pull-out");
    assert!(lead.approach.is_some(), "pulled out from its stand spot (IN9b2)");
    let stool = placed("stool");
    assert_eq!(class_of(&stool.id, "stat"), Some(RecordId::new("stool")));
}

/// `OU5a`: the bucket errand is walkable on the level's own navmesh: from the NPC's spawn to within reach of the
/// bucket on the table, and from there to the player's start.
#[test]
fn the_grip_lab_npc_reaches_the_bucket_and_the_player() {
    // The errand picks the prop up within `ai.errand.reach_m` (its declared default).
    let reach = sf_ai_bevy::AiErrandSettings::default().reach_m;
    let level = level();
    let ws = crate::level::worldspace(&level.name);
    let dir = tempfile::tempdir().unwrap();
    let nav = crate::level::nav::build(&level, &[], &ws, sf_bake::Store::open(dir.path()).unwrap()).unwrap();
    let mut backend = RecastBackend::new(RecastConfig::new(mw_bake::nav::classes())).unwrap();
    assert_eq!(crate::level::nav::insert(&mut backend, &nav), 0);
    let at = |v: Vec3| Location::new(ws.clone(), sf_coords::WorldPos::from_f64(v.as_dvec3()));
    let spawn = |n: &str| level.spawns.iter().find(|s| s.name == n).unwrap_or_else(|| panic!("spawn {n}")).at;
    let bucket = level.placed.iter().find(|p| p.name.as_deref() == Some("bucket")).unwrap().at;
    let filter = QueryFilter::for_class(&mw_bake::nav::areas(), mw_bake::nav::HUMANOID);
    let path = |from: Vec3, to: Vec3| {
        backend.find_path_now(PathQuery::new(mw_bake::nav::HUMANOID, at(from), Goal::Point(at(to)), filter.clone())).expect("a path query")
    };
    let to_bucket = path(spawn("fetcher"), bucket);
    assert!(matches!(to_bucket.status, PathStatus::Complete | PathStatus::Partial), "{:?}", to_bucket.status);
    let end = to_bucket.waypoints.last().expect("waypoints").pos.to_f64().as_vec3();
    let off = (end - bucket).with_y(0.0).length();
    println!("fetcher -> bucket: ends {off:.2} m from the bucket ({:?})", to_bucket.status);
    assert!(off <= reach, "the walk ends within reach of the bucket: {off} m");
    let to_player = path(end, spawn("start"));
    assert_eq!(to_player.status, PathStatus::Complete, "bucket -> player");
}

/// BG-212: the lab's furniture stands on the floor (its model's lowest visible point at the ground, within 2 cm),
/// not sunk into it: a `placed` entry puts the model's origin at `at`.
#[test]
fn the_grip_lab_furniture_stands_on_the_floor() {
    let level = level();
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs;
    let content = mw_records::load(&vfs, &install.game_files()).expect("the records load");
    for (p, def) in crate::level::actors::resolve_placed(&level, &content.db).iter().zip(&level.placed) {
        let Some(name @ ("chair" | "stool")) = def.name.as_deref() else { continue };
        let model = mw_nif::load(&vfs.read(p.model.as_ref().expect("a mesh")).expect("reads")).expect("parses");
        let (lo, _) = mw_nif::visible_bounds(&model).expect("visible geometry");
        let bottom = def.at.y + lo[1];
        println!("{name}: origin {:.3} m, bottom {bottom:.3} m", def.at.y);
        assert!(bottom.abs() < 0.02, "{name} stands on the floor: bottom {bottom} m");
    }
}
