//! Visitors at night headless (`visitors.rs`): a region's list comes to a sleeper outside, the sleep ends at that hour, they stand in
//! the world's changes near the player and are told to fight once they have a body; nobody with the switch off, indoors or on no
//! ground; one more visitor is a record alone. Creatures and places are made up.

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use mw_game_core::player::PlayerBody;
use mw_walkers_bevy::script_fights::ScriptFight;
use mw_world::place::CellHere;
use sf_action_bevy::ActionBody;
use sf_ai_bevy::{AiActor, AiAwareness, PerceivablePose};
use sf_controller::{Locomotion, MoverParams};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics_bevy::Physics;
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_rpg::ActorKey;
use sf_rpg::rest::{RestKind, RestPlan};
use sf_sky_bevy::GameClock;
use sf_sky_bevy::sf_ids::clock::{GameInstant, MS_PER_HOUR};
use sf_tunables_bevy::Tunables;
use sf_ui::UiRegistry;
use sf_ui_bevy::{ScreenStackRes, Toasts, UiRegistryRes};
use sf_world::{Partition, PlacementId, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, WorldOverlay};
use tes3::esp::{Creature, LeveledCreature, Region};

use crate::inventory::ItemRecords;
use crate::place::PlayerCell;
use crate::rest::{RestEnded, RestOpen, RestPending, apply_pending_rest};
use crate::visitors::{ComingToFight, ENABLED, WADE_M, WARN_FROM, WARN_HOURS, WaterOver};

const WILD: &str = r#"[
  define(kind: "sf.rpg.visitor", id: "wild", value: (chance: 100.0, when: ["world.inside = 0"], away: (6.0, 10.0), hostile: true)),
]"#;
const PEDLARS: &str = r#"[
  define(kind: "sf.rpg.visitor", id: "a.pedlars", value: (who: Some("pedlars"), chance: 100.0, awake: true, when: ["world.region is moor"], away: (3.0, 5.0))),
  define(kind: "sf.rpg.loot", id: "pedlars", value: (pick: All, entries: { "one": (item: "zorp", count: (2, 2)) })),
]"#;

fn app(files: &[&str], on: bool, ground: bool, interior: bool) -> App {
    let mut db = RecordDb::new();
    db.register::<Region>("REGN").unwrap();
    db.register::<Creature>("CREA").unwrap();
    db.register::<LeveledCreature>("LEVC").unwrap();
    sf_rpg::loot::register_kinds(&mut db).unwrap();
    sf_rpg::visitors::register_kinds(&mut db).unwrap();
    let src = db.add_source("camp", &[]);
    db.define(src, RecordId::new("moor"), Region { id: "moor".into(), sleep_creature: "moor sleep".into(), ..Region::default() }).unwrap();
    db.define(src, RecordId::new("moor sleep"), LeveledCreature { id: "moor sleep".into(), creatures: vec![("zorp".into(), 1), ("great zorp".into(), 40)], ..LeveledCreature::default() }).unwrap();
    for id in ["zorp", "great zorp"] {
        db.define(src, RecordId::new(id), Creature { id: id.into(), ..Creature::default() }).unwrap();
    }
    for text in files {
        let read = apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
        assert!(read.errors.is_empty(), "{:?}", read.errors);
    }

    let ws = WorldspaceId::new("moor");
    let mut physics = Physics::default();
    if ground {
        let pose = WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::NEG_Y * 0.5));
        physics.insert(&ws, &BodyDesc::fixed(pose, ShapeRef::Box(Vec3::new(40.0, 0.5, 40.0)), Layer::STATIC));
        physics.worlds.set_active(Some(ws.clone()));
        physics.worlds.active_world_mut().expect("the ground").step();
    }
    let mut app = App::new();
    app.insert_resource(UiRegistryRes(UiRegistry::default()))
        .init_resource::<ScreenStackRes>()
        .init_resource::<Toasts>()
        .init_resource::<WorldOverlay>()
        .init_resource::<GameClock>()
        .add_message::<sf_ui_screens::RestScreenEvent>()
        .insert_resource(ActiveWorldspace(Some(ws)))
        .insert_resource(physics)
        .insert_resource(ItemRecords(Arc::new(db)))
        .insert_resource(PlayerCell(Some(CellHere { interior, grid: None, name: String::new(), region: Some("moor".into()), sleep_illegal: false })));
    app.world_mut().resource_mut::<GameClock>().now = GameInstant(22 * MS_PER_HOUR);
    crate::rest::add(&mut app);
    app.finish();
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id(ENABLED.name()).expect("registered by the host");
    tunables.set_text(id, if on { "true" } else { "false" }).unwrap();
    app.world_mut().spawn((PlayerBody, ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN)));
    app.update();
    app
}

/// Rests; the hours that passed, and who stands where in the world's changes.
fn rest(app: &mut App, kind: RestKind) -> (u64, Vec<(PlacementId, String, f32)>) {
    let before = app.world().resource::<GameClock>().now.0;
    app.world_mut().resource_mut::<RestPending>().0 = Some(RestPlan::new(8, kind, 24));
    apply_pending_rest(app.world_mut());
    let passed = (app.world().resource::<GameClock>().now.0 - before) / MS_PER_HOUR;
    let ended = app.world_mut().resource_mut::<Messages<RestEnded>>().drain().last().expect("it ended");
    assert_eq!(u64::from(ended.plan.passed_hours()), passed);
    let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
    // The ids the overlay gives what is spawned, in order.
    let spawned = (0..8_u64).map(|n| PlacementId::from_key("sf.spawned", &n.to_le_bytes())).filter(|id| overlay.is_spawned(*id));
    let there = spawned.filter_map(|id| {
        let (_, p) = overlay.placed(id)?;
        Some((id, p.base.id.to_string(), WorldPos::ORIGIN.delta(p.transform.pos).as_vec3().length()))
    });
    (passed, there.collect())
}

#[test]
fn the_regions_creature_breaks_off_a_sleep_and_comes_to_fight_once_it_has_a_body() {
    let mut app = app(&[WILD], true, true, false);
    let (passed, there) = rest(&mut app, RestKind::Sleep);
    assert_eq!(passed, 1, "it comes in every hour, so in the first");
    let [(id, who, away)] = there.as_slice() else { panic!("{there:?}") };
    assert_eq!(who, "zorp", "the list's own for a new player");
    assert!((6.0..=10.1).contains(away), "{away}");
    assert_eq!(app.world().resource::<Toasts>().queue().visible().len(), 1, "the player is told");

    let orders = |app: &mut App| app.world_mut().resource_mut::<Messages<ScriptFight>>().drain().collect::<Vec<_>>();
    app.update();
    assert!(orders(&mut app).is_empty(), "no body yet");
    app.world_mut().spawn((AiActor(ActorKey(id.0)), AiAwareness::default(), PerceivablePose { feet: WorldPos::ORIGIN, velocity: Vec3::ZERO }));
    app.update();
    assert!(matches!(orders(&mut app)[..], [ScriptFight::Start { actor, .. }] if actor == ActorKey(id.0)));
    // Gone again (another game was loaded): forgotten.
    app.insert_resource(WorldOverlay::default());
    app.update();
    assert!(app.world().resource::<ComingToFight>().0.is_empty());
}

#[test]
fn nobody_comes_with_the_switch_off_indoors_to_who_is_awake_or_without_ground() {
    for (on, ground, interior, kind) in [
        (false, true, false, RestKind::Sleep),
        (true, true, true, RestKind::Sleep),
        (true, true, false, RestKind::Wait),
        (true, false, false, RestKind::Sleep),
    ] {
        let mut app = app(&[WILD], on, ground, interior);
        let (passed, there) = rest(&mut app, kind);
        assert_eq!((passed, there.len()), (8, 0), "on {on}, ground {ground}, interior {interior}, {kind:?}");
    }
}

#[test]
fn one_more_visitor_is_a_file_and_two_stand_beside_each_other() {
    let mut app = app(&[WILD, PEDLARS], true, true, true);
    let (passed, there) = rest(&mut app, RestKind::Wait);
    assert_eq!((passed, there.len()), (1, 2), "{there:?}");
    assert!(there.iter().all(|(_, who, away)| who == "zorp" && (3.0..=5.1).contains(away)), "{there:?}");
    assert!(app.world().resource::<ComingToFight>().0.is_empty(), "they do not come to fight");
}

/// Water all round: nobody comes through what is deeper than the setting, and the sleep is not broken off.
#[test]
fn nobody_comes_through_deep_water() {
    for (wade, comes) in [(None, 0), (Some("2.0"), 1)] {
        let mut app = app(&[WILD], true, true, false);
        app.insert_resource(WaterOver(|_, ws, _| (ws.as_str() == "moor").then_some(1.5)));
        if let Some(wade) = wade {
            let mut tunables = app.world_mut().resource_mut::<Tunables>();
            let id = tunables.id(WADE_M.name()).expect("registered by the host");
            tunables.set_text(id, wade).unwrap();
            app.update();
        }
        let (passed, there) = rest(&mut app, RestKind::Sleep);
        assert_eq!((passed, there.len()), (if comes == 0 { 8 } else { 1 }, comes), "{wade:?}: {there:?}");
    }
}

/// Whoever was left alone is there when the place is loaded soon after, and gone a day later.
#[test]
fn a_visitor_left_alone_is_gone_a_day_later() {
    let mut app = app(&[WILD], true, true, false);
    let (_, there) = rest(&mut app, RestKind::Sleep);
    let [(id, ..)] = there.as_slice() else { panic!("{there:?}") };
    let came = app.world().resource::<GameClock>().now.0;
    let rules = sf_world_bevy::OverlayReset::default();
    let mut overlay = app.world().resource::<WorldOverlay>().0.write().unwrap();
    for (hours, still) in [(5, true), (25, false)] {
        let _ = overlay.reconcile(&WorldspaceId::new("moor"), Partition::Single, bevy_math::IVec3::ZERO, &[], came + hours * MS_PER_HOUR, |_, d| rules.for_cell(&WorldspaceId::new("moor"), bevy_math::IVec3::ZERO).window(d));
        assert_eq!(overlay.is_spawned(*id), still, "{hours} h after");
    }
}

/// The game's own file: its lists and conditions are read, and the test level's visitors come there by night.
#[test]
fn the_shipped_visitors_are_read() {
    let db = {
        let mut db = RecordDb::new();
        sf_rpg::loot::register_kinds(&mut db).unwrap();
        sf_rpg::visitors::register_kinds(&mut db).unwrap();
        let src = db.add_source("base", &[]);
        let read = apply_record_file(&mut db, src, &mw_base::GAME.text("records/visitors.ron"), RecordFormat::Ron).unwrap();
        assert!(read.errors.is_empty(), "{:?}", read.errors);
        db
    };
    let (lists, wrong) = sf_rpg::loot::LootTables::build(&db, |_| true, &sf_rpg::rules::NoResolver);
    let (_, odd) = sf_rpg::visitors::VisitorTables::build(&db, |id| lists.contains(id), &sf_rpg::rules::NoResolver);
    assert!(wrong.is_empty() && odd.is_empty(), "{wrong:?} {odd:?}");
    assert!(mw_base::GAME.text("scenes.ron").contains("name: \"level-night-camp\""));
}

/// Opens the rest screen as the pause menu does; its note.
fn note(app: &mut App) -> String {
    app.world_mut().write_message(RestOpen { bed: false });
    app.update();
    let mut screens = app.world_mut().query::<&sf_ui_screens::RestScreen>();
    screens.iter(app.world()).next().expect("the screen is open").model.note.clone()
}

/// The rest screen says that a place is unsafe: where its area makes a visit likely, not where it does not, and only of a foe.
#[test]
fn the_rest_screen_says_where_a_night_is_unsafe() {
    const SAFE_MOOR: &str = r#"[patch(kind: "sf.rpg.visitor", id: "wild", set: { "areas.Moor": 1.0 })]"#;
    let on_ground = |files: &[&str], on, interior| {
        let mut app = app(files, on, true, interior);
        for mut body in app.world_mut().query::<&mut ActionBody>().iter_mut(app.world_mut()) {
            body.loco.grounded = Some(sf_controller::GroundHit::new(WorldPos::ORIGIN, Vec3::Y, 0.0, sf_controller::SurfaceId(0)));
        }
        app
    };
    assert_eq!(note(&mut on_ground(&[WILD], true, false)), "rest-note-sleep\nrest-note-unsafe");
    assert_eq!(note(&mut on_ground(&[WILD, SAFE_MOOR], true, false)), "rest-note-sleep", "8 of a hundred nights");
    assert_eq!(note(&mut on_ground(&[WILD], false, false)), "rest-note-sleep", "switched off");
    assert_eq!(note(&mut on_ground(&[WILD], true, true)), "rest-note-sleep", "under a roof");
    assert_eq!(note(&mut on_ground(&[PEDLARS], true, false)), "rest-note-sleep", "pedlars mean no harm");

    // Both settings: a stricter eye, and a longer night (1 - 0.99^24 = 21 of a hundred).
    for (name, text) in [(WARN_FROM.name(), "0.05"), (WARN_HOURS.name(), "24")] {
        let mut app = on_ground(&[WILD, SAFE_MOOR], true, false);
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id(name).expect("registered by the host");
        tunables.set_text(id, text).unwrap();
        app.update();
        assert_eq!(note(&mut app), "rest-note-sleep\nrest-note-unsafe", "{name}");
    }
}
