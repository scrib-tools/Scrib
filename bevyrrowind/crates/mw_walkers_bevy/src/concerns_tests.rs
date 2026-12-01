//! `AI19c` in the game's wiring ([`crate::sight::add`] on `sf_physics_bevy::Physics`): a `WorldChanged`
//! the interaction shell writes becomes a concern on the board through [`crate::concerns`], with the feed
//! table loaded from a record db as [`crate::walkers::add`] loads it, and the `ai.concern.*` tunables set
//! through the store reach the board.

use bevy_time::TimePlugin;
use bevy_app::{App, FixedUpdate, TaskPoolPlugin};
use bevy_math::Vec3;
use mw_game_core::player::HOST_KEY;
use sf_ai::{ConcernObject, PerceptTarget};
use sf_ai_bevy::{AiActor, AiConcernBoard, AiConcernFeeds};
use sf_console_bevy::ConsolePlugin;
use sf_controller_bevy::{MoverParams, Mover};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_interaction_bevy::WorldChanged;
use sf_interaction_bevy::sf_interaction::{CHANGE_SNUFFED, ChangeDetail, Tick, UserKey, WorldChange};
use sf_physics::{PhysicsParams, PhysicsWorlds};
use sf_physics_bevy::Physics;
use sf_records::RecordDb;
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world::PlacementId;

/// The game's sight and concern wiring on an empty physics world (nothing blocks a ray).
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, ConsolePlugin))
        .insert_resource(Physics { worlds: PhysicsWorlds::default(), params: PhysicsParams::default(), terrain: None })
        .add_message::<WorldChanged>();
    crate::sight::add::<Physics>(&mut app);
    app
}

/// The record db as the game builds it: the kinds registered, the framework rows below the mods.
fn game_db() -> RecordDb {
    let mut db = RecordDb::new();
    sf_ai::register_concern_kinds(&mut db).unwrap();
    let base = db.add_source("mw", &[]);
    let out = sf_ai::apply_default_concerns(&mut db, base).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    db
}

#[test]
fn a_world_change_becomes_a_concern_its_witness_knows_the_culprit() {
    let mut app = app();
    assert_eq!(sf_ai_bevy::load_concern_feeds(app.world_mut(), &game_db()), 0);
    let params = MoverParams::default();
    app.world_mut().spawn((
        Mover::new(WorldPos::ORIGIN, 0.0, params, WorldPos::ORIGIN),
        AiActor(ActorKey(2)),
        crate::sight::observer(params.height),
    ));
    // The player snuffs a lamp 5 m in front of the NPC (it faces +Z).
    let lamp = WorldChange {
        tick: Tick(0),
        kind: CHANGE_SNUFFED,
        object: PlacementId(20),
        at: Vec3::new(0.0, 1.0, 5.0),
        culprit: Some(UserKey::Player(HOST_KEY)),
        owner: None,
        home: None,
        cause: None,
        detail: ChangeDetail::None,
    };
    app.world_mut().write_message(WorldChanged(lamp));
    app.world_mut().run_schedule(FixedUpdate);
    let feeds = app.world().resource::<AiConcernFeeds>();
    let b = app.world().resource::<AiConcernBoard>();
    let rows: Vec<_> = b.board.iter().map(|c| (feeds.table.name(c.kind).unwrap().to_owned(), c.object, c.culprit, c.known_by.clone())).collect();
    assert_eq!(
        rows,
        vec![(
            "darkened".to_owned(),
            Some(ConcernObject::Placement(PlacementId(20))),
            Some(PerceptTarget::Player(HOST_KEY)),
            vec![ActorKey(2)]
        )]
    );
}

#[test]
fn the_concern_tunables_are_registered_by_the_game_and_bind_from_the_store() {
    let mut app = app();
    app.update();
    app.world_mut().write_message(SetTunable::new("ai.concern.cap_per_cell", "3", SetBy::Console));
    app.update();
    assert_eq!(app.world().resource::<AiConcernBoard>().board.config().cap_per_cell, 3);
}

/// `AI21b`: the game runs discovery. The player opens a door an NPC owns, 4 m in front of it: the NPC saw who
/// did it (trespass, owner, culprit known: Confront, which investigates until AI22), the builtin drives let the
/// `Notice` win over its empty routine, and a `Reaction` `Investigate` of the door is on its stack. A mod row that
/// makes owners ignore a seen trespass pushes nothing.
#[test]
fn an_owner_investigates_its_opened_door_unless_a_mod_row_says_ignore() {
    use sf_ai::{DirectiveKind, DirectiveSource, DirectiveStack, GameTime};
    use sf_ai_bevy::AiDirectives;
    use sf_ids::{GameClock, GameInstant};
    use sf_interaction_bevy::sf_interaction::{CHANGE_OPENED, ChangeOwner};
    use sf_records::{RecordFormat, apply_record_file};

    const OWNER: ActorKey = ActorKey(2);
    for ignore in [false, true] {
        let mut app = app();
        app.insert_resource(GameClock::new(GameInstant::ZERO, 1.0));
        let mut db = game_db();
        sf_ai::register_drive_kinds(&mut db).unwrap();
        let drives = db.add_source("sf_ai drives", &[]);
        assert!(sf_ai::apply_default_drives(&mut db, drives).unwrap().errors.is_empty());
        if ignore {
            let m = db.add_source("a mod", &[]);
            let row = r#"[ define(kind: "sf.ai.concern_rule", id: "trespass.owner.known", value: (rung: Ignore)) ]"#;
            assert!(apply_record_file(&mut db, m, row, RecordFormat::Ron).unwrap().errors.is_empty());
        }
        assert_eq!(sf_ai_bevy::load_concern_feeds(app.world_mut(), &db), 0);
        assert!(sf_ai_bevy::load_drives(app.world_mut(), &db));
        let params = MoverParams::default();
        app.world_mut().spawn((Mover::new(WorldPos::ORIGIN, 0.0, params, WorldPos::ORIGIN), AiActor(OWNER), crate::sight::observer(params.height)));
        let _ = app.world_mut().resource_mut::<AiDirectives>().insert(DirectiveStack::new(OWNER, GameTime::from_instant(GameInstant::ZERO)));
        let door = WorldChange {
            tick: Tick(0),
            kind: CHANGE_OPENED,
            object: PlacementId(21),
            at: Vec3::new(0.0, 1.0, 4.0),
            culprit: Some(UserKey::Player(HOST_KEY)),
            owner: Some(ChangeOwner::Actor(OWNER)),
            home: None,
            cause: None,
            detail: ChangeDetail::None,
        };
        app.world_mut().write_message(WorldChanged(door));
        let mut top = None;
        for _ in 0..120 {
            app.world_mut().run_schedule(FixedUpdate);
            top = app.world().resource::<AiDirectives>().get(OWNER).and_then(|s| s.top()).map(|d| (d.spec.source, d.spec.kind.clone()));
            if top.is_some() {
                break;
            }
        }
        if ignore {
            assert_eq!(top, None, "an ignored trespass pushes nothing");
        } else {
            let (source, kind) = top.expect("the owner investigates");
            assert_eq!(source, DirectiveSource::Reaction);
            let DirectiveKind::Investigate(at) = kind else { panic!("{kind:?}") };
            assert!(at.pos.delta_f32(WorldPos::from_f64(bevy_math::DVec3::new(0.0, 1.0, 4.0))).length() < 0.01);
        }
    }
}
