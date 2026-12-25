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

/// `AI21c`: the game's relation hook over NPC records. A Hlaalu-owned shop door is opened in front of a guard
/// (class Guard, no faction), a Hlaalu member and a stranger: the guard investigates a trespass on a door it
/// does not own, the others don't (faction-mate: Bark, stranger: Glance), and the board's concern carries the
/// faction as the key the hook reads.
#[test]
fn a_guard_investigates_a_trespass_on_a_faction_door_it_does_not_own() {
    use std::sync::Arc;

    use mw_ai::relations::MwRelations;
    use sf_ai::{ConcernRelation, DirectiveKind, DirectiveSource, DirectiveStack, GameTime, RelationOf};
    use sf_ai_bevy::{AiDirectives, AiRelations};
    use sf_character_bevy::Character;
    use sf_ids::{GameClock, GameInstant};
    use sf_interaction_bevy::sf_interaction::{CHANGE_OPENED, ChangeOwner, TagId};
    use sf_records::RecordId;
    use tes3::esp::Npc;

    const GUARD: ActorKey = ActorKey(2);
    const MATE: ActorKey = ActorKey(3);
    const STRANGER: ActorKey = ActorKey(4);
    let mut app = app();
    app.insert_resource(GameClock::new(GameInstant::ZERO, 1.0));
    let mut db = game_db();
    sf_ai::register_drive_kinds(&mut db).unwrap();
    let drives = db.add_source("sf_ai drives", &[]);
    assert!(sf_ai::apply_default_drives(&mut db, drives).unwrap().errors.is_empty());
    db.register::<Npc>(mw_actors::NPC_KIND).expect("npc kind");
    let esm = db.add_source("npcs.esm", &[]);
    for (id, class, faction) in [("t_guard", "Guard", ""), ("t_mate", "Pawnbroker", "Hlaalu"), ("t_stranger", "Commoner", "")] {
        let npc = Npc { id: id.into(), name: id.into(), class: class.into(), faction: faction.into(), ..Npc::default() };
        db.define(esm, RecordId::new(id), npc).expect("npc");
    }
    assert_eq!(sf_ai_bevy::load_concern_feeds(app.world_mut(), &db), 0);
    assert!(sf_ai_bevy::load_drives(app.world_mut(), &db));
    app.insert_resource(crate::walkers::WalkerContent { db: Arc::new(db), min_walk: 0.0, max_walk: 0.0, idle_mult: 0.0 });
    let params = MoverParams::default();
    for (key, id, x) in [(GUARD, "t_guard", 0.0), (MATE, "t_mate", 1.0), (STRANGER, "t_stranger", -1.0)] {
        let at = WorldPos::from_f64(bevy_math::DVec3::new(x, 0.0, 0.0));
        app.world_mut().spawn((
            Mover::new(at, 0.0, params, at),
            AiActor(key),
            crate::sight::observer(params.height),
            Character::record(mw_actors::NPC_KIND, RecordId::new(id)),
        ));
        let _ = app.world_mut().resource_mut::<AiDirectives>().insert(DirectiveStack::new(key, GameTime::from_instant(GameInstant::ZERO)));
    }
    let door = WorldChange {
        tick: Tick(0),
        kind: CHANGE_OPENED,
        object: PlacementId(22),
        at: Vec3::new(0.0, 1.0, 4.0),
        culprit: Some(UserKey::Player(HOST_KEY)),
        owner: Some(ChangeOwner::Group(TagId::of("hlaalu"))),
        home: None,
        cause: None,
        detail: ChangeDetail::None,
    };
    app.world_mut().write_message(WorldChanged(door));
    let top = |app: &App, key: ActorKey| app.world().resource::<AiDirectives>().get(key).and_then(|s| s.top()).map(|d| (d.spec.source, d.spec.kind.clone()));
    for _ in 0..120 {
        app.world_mut().run_schedule(FixedUpdate);
        if top(&app, GUARD).is_some() {
            break;
        }
    }
    let (source, kind) = top(&app, GUARD).expect("the guard investigates");
    assert_eq!(source, DirectiveSource::Reaction);
    assert!(matches!(kind, DirectiveKind::Investigate(_)), "{kind:?}");
    assert_eq!(top(&app, MATE), None, "a faction-mate barks, it does not investigate");
    assert_eq!(top(&app, STRANGER), None, "a stranger glances");
    // AI30: the faction-mate's Bark rung is a `bark.intruder` cue for the rpg host; the guard and the stranger say
    // nothing (an investigation and a glance are silent). Each decides on its own staggered tick.
    let said = |app: &App| {
        let cues = app.world().resource::<bevy_ecs::message::Messages<sf_ai_bevy::barks::BarkCue>>();
        cues.get_cursor().read(cues).map(|c| (c.speaker, c.concept.as_str().to_owned(), c.urgency)).collect::<Vec<_>>()
    };
    for _ in 0..120 {
        if !said(&app).is_empty() {
            break;
        }
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.world_mut().run_schedule(FixedUpdate);
    let said = said(&app);
    assert_eq!(said, [(MATE, "bark.intruder".to_owned(), sf_ai_bevy::barks::BarkUrgency::Reaction)]);
    let board = app.world().resource::<AiConcernBoard>();
    let concern = board.board.iter().find(|c| c.object == Some(ConcernObject::Placement(PlacementId(22)))).expect("the trespass").clone();
    assert_eq!(concern.owner, None);
    let relations = app.world().resource::<AiRelations>().hook::<MwRelations>().expect("the game's hook is installed");
    assert_eq!(relations.len(), 3);
    assert_eq!(relations.relation(GUARD, &concern), ConcernRelation::Guard);
    assert_eq!(relations.relation(MATE, &concern), ConcernRelation::Faction);
    assert_eq!(relations.relation(STRANGER, &concern), ConcernRelation::Stranger);
}

/// `AI49` through the game's wiring ([`crate::relations`]): with the shipped class rows
/// (`bevyrrowind/base/records/temperaments.ron`), a guard spawns as `fight`, a savant as `flee`, and an owned door opened
/// in front of the savant (its own) bends its rung from Confront to Flee; `mw.rules.ai.temperament` off through the
/// store (Classic) re-ties both with none and the savant's rung is the table's again.
#[test]
fn spawned_npcs_get_their_class_temperament_and_classic_turns_it_off() {
    use std::sync::Arc;

    use mw_ai::relations::MwRelations;
    use sf_ai::{Concern, ConcernId, ConcernRelation, RelationOf, Rung};
    use sf_ai_bevy::{AiConcernRules, AiRelations};
    use sf_character_bevy::Character;
    use sf_records::{RecordFormat, RecordId, apply_record_file};
    use tes3::esp::Npc;

    const GUARD: ActorKey = ActorKey(2);
    const SAVANT: ActorKey = ActorKey(3);
    let mut app = app();
    let mut db = game_db();
    let base = db.add_source("mw temperaments", &[]);
    let rows = &mw_base::GAME.text("records/temperaments.ron");
    assert!(apply_record_file(&mut db, base, rows, RecordFormat::Ron).unwrap().errors.is_empty());
    db.register::<Npc>(mw_actors::NPC_KIND).expect("npc kind");
    let esm = db.add_source("npcs.esm", &[]);
    for (id, class) in [("t_guard", "Guard"), ("t_savant", "Savant")] {
        let npc = Npc { id: id.into(), name: id.into(), class: class.into(), ..Npc::default() };
        db.define(esm, RecordId::new(id), npc).expect("npc");
    }
    assert_eq!(sf_ai_bevy::load_concern_feeds(app.world_mut(), &db), 0);
    app.insert_resource(crate::walkers::WalkerContent { db: Arc::new(db), min_walk: 0.0, max_walk: 0.0, idle_mult: 0.0 });
    for (key, id) in [(GUARD, "t_guard"), (SAVANT, "t_savant")] {
        app.world_mut().spawn((AiActor(key), Character::record(mw_actors::NPC_KIND, RecordId::new(id))));
    }
    app.world_mut().run_schedule(FixedUpdate);

    let names = |app: &App| {
        let rules = &app.world().resource::<AiConcernRules>().0;
        let hook = app.world().resource::<AiRelations>().hook::<MwRelations>().expect("the game's hook");
        [GUARD, SAVANT].map(|k| hook.temperament(k).and_then(|t| rules.temperaments().name(t)).map(str::to_owned))
    };
    assert_eq!(names(&app), [Some("fight".to_owned()), Some("flee".to_owned())]);
    // The savant's own door, opened by the player it saw: the table says Confront, the flee temperament gets away.
    let rung = |app: &App| {
        let rules = &app.world().resource::<AiConcernRules>().0;
        let feeds = app.world().resource::<AiConcernFeeds>();
        let hook = app.world().resource::<AiRelations>().hook::<MwRelations>().expect("the game's hook");
        let c = Concern {
            id: ConcernId(0),
            kind: feeds.table.kind("trespass").unwrap(),
            object: None,
            room: None,
            owner: Some(SAVANT),
            owner_group: None,
            space: sf_world::WorldspaceId::new("w"),
            at: WorldPos::ORIGIN,
            culprit: Some(PerceptTarget::Player(HOST_KEY)),
            known_by: vec![SAVANT],
            severity: 0.4,
            born: 0,
            last: 0,
            ttl_s: 300.0,
            count: 1,
            claimed_by: None,
        };
        assert_eq!(hook.relation(SAVANT, &c), ConcernRelation::Owner);
        rules.rung_for(SAVANT, &c, hook)
    };
    assert_eq!(rung(&app), Rung::Flee);

    // A level's word for one body wins over its record's class; the other keeps its own.
    let guard = app.world_mut().query::<(bevy_ecs::entity::Entity, &AiActor)>().iter(app.world()).find(|(_, a)| a.0 == GUARD).unwrap().0;
    app.world_mut().entity_mut(guard).insert(crate::relations::GivenTemperament("freeze".into()));
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(names(&app), [Some("freeze".to_owned()), Some("flee".to_owned())]);

    app.world_mut().write_message(SetTunable::new("mw.rules.ai.temperament", "false", SetBy::Console));
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(names(&app), [None, None], "Classic: no temperament");
    assert_eq!(rung(&app), Rung::Confront, "the table's rung again");
}

/// `MWR1a` through the game's wiring ([`crate::reactions`]): with Morrowind's rows over the framework's
/// (`bevyrrowind/base/records/reactions.ron`), a Mages Guild member who saw the player open a guild-owned door
/// confronts (the framework alone says Bark); `mw.rules.ai.reactions` off through the store (Classic) empties the
/// tables, so a snuffed lamp in front of the NPC raises nothing, and on again brings the Morrowind row back.
#[test]
fn morrowind_rows_answer_faction_property_and_classic_turns_reactions_off() {
    use std::sync::Arc;

    use mw_ai::relations::{MwRelations, faction_key};
    use sf_ai::{Concern, ConcernId, ConcernRelation, RelationOf, Rung};
    use sf_ai_bevy::{AiConcernRules, AiRelations};
    use sf_character_bevy::Character;
    use sf_records::{RecordFormat, RecordId, apply_record_file};
    use tes3::esp::Npc;

    const MAGE: ActorKey = ActorKey(2);
    let mut app = app();
    let mut db = game_db();
    let base = db.add_source("mw reactions", &[]);
    let rows = &mw_base::GAME.text("records/reactions.ron");
    assert!(apply_record_file(&mut db, base, rows, RecordFormat::Ron).unwrap().errors.is_empty());
    db.register::<Npc>(mw_actors::NPC_KIND).expect("npc kind");
    let esm = db.add_source("npcs.esm", &[]);
    let npc = Npc { id: "t_mage".into(), name: "t_mage".into(), class: "Mage".into(), faction: "Mages Guild".into(), ..Npc::default() };
    db.define(esm, RecordId::new("t_mage"), npc).expect("npc");
    let db = Arc::new(db);
    assert_eq!(crate::reactions::load(app.world_mut(), db.clone()), 0);
    app.insert_resource(crate::walkers::WalkerContent { db, min_walk: 0.0, max_walk: 0.0, idle_mult: 0.0 });
    let params = MoverParams::default();
    app.world_mut().spawn((
        Mover::new(WorldPos::ORIGIN, 0.0, params, WorldPos::ORIGIN),
        AiActor(MAGE),
        crate::sight::observer(params.height),
        Character::record(mw_actors::NPC_KIND, RecordId::new("t_mage")),
    ));
    app.world_mut().run_schedule(FixedUpdate);

    // The guild's door, opened by the player the mage saw.
    let rung = |app: &App| {
        let rules = &app.world().resource::<AiConcernRules>().0;
        let feeds = app.world().resource::<AiConcernFeeds>();
        let hook = app.world().resource::<AiRelations>().hook::<MwRelations>().expect("the game's hook");
        let kind = feeds.table.kind("trespass")?;
        let c = Concern {
            id: ConcernId(0),
            kind,
            object: None,
            room: None,
            owner: None,
            owner_group: faction_key("Mages Guild"),
            space: sf_world::WorldspaceId::new("w"),
            at: WorldPos::ORIGIN,
            culprit: Some(PerceptTarget::Player(HOST_KEY)),
            known_by: vec![MAGE],
            severity: 0.4,
            born: 0,
            last: 0,
            ttl_s: 300.0,
            count: 1,
            claimed_by: None,
        };
        assert_eq!(hook.relation(MAGE, &c), ConcernRelation::Faction);
        Some(rules.rung_for(MAGE, &c, hook))
    };
    assert_eq!(rung(&app), Some(Rung::Confront), "Morrowind's faction row");
    let snuff = |app: &mut App| {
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
        app.world().resource::<AiConcernBoard>().board.iter().count()
    };

    app.world_mut().write_message(SetTunable::new("mw.rules.ai.reactions", "false", SetBy::Console));
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(rung(&app), None, "Classic: no concern kinds");
    assert!(app.world().resource::<AiConcernRules>().0.is_empty());
    assert_eq!(snuff(&mut app), 0, "Classic: a snuffed lamp is no concern");

    app.world_mut().write_message(SetTunable::new("mw.rules.ai.reactions", "true", SetBy::Console));
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(rung(&app), Some(Rung::Confront), "Modern again: the Morrowind row");
    assert_eq!(snuff(&mut app), 1);
}

/// Who takes cover comes from `records/cover.ron`, by the keys of the temperaments: a class and one individual get their style, a class
/// without a row and a creature none, and a level's word for one body wins; a name nobody knows leaves the record's.
#[test]
fn people_get_their_cover_style_and_creatures_none() {
    use std::sync::Arc;
    use crate::relations::GivenCover;
    use sf_ai_bevy::{AiCoverStyles, AiUsesCover};
    use sf_character_bevy::Character;
    use sf_records::{RecordFormat, RecordId, apply_record_file};
    use tes3::esp::Npc;

    let mut app = app();
    let mut db = game_db();
    let base = db.add_source("cover", &[]);
    let made_up = r#"[define(kind: "sf.ai.cover_of", id: "npc:t_shy", value: (cover: "seldom"))]"#;
    for rows in [&*mw_base::GAME.text("records/cover.ron"), made_up] {
        assert!(apply_record_file(&mut db, base, rows, RecordFormat::Ron).unwrap().errors.is_empty());
    }
    db.register::<Npc>(mw_actors::NPC_KIND).expect("npc kind");
    let esm = db.add_source("npcs.esm", &[]);
    for (id, class) in [("t_guard", "Guard"), ("t_shy", "Guard"), ("t_odd", "T_Odd")] {
        let npc = Npc { id: id.into(), class: class.into(), ..Npc::default() };
        db.define(esm, RecordId::new(id), npc).expect("npc");
    }
    assert_eq!(sf_ai_bevy::load_concern_feeds(app.world_mut(), &db), 0, "every row names a style there is");
    app.insert_resource(crate::walkers::WalkerContent { db: Arc::new(db), min_walk: 0.0, max_walk: 0.0, idle_mult: 0.0 });
    let mut spawn = |key: u128, kind: &str, id: &str, given: Option<&str>| {
        let e = app.world_mut().spawn((AiActor(ActorKey(key)), Character::record(kind, RecordId::new(id)))).id();
        if let Some(g) = given {
            app.world_mut().entity_mut(e).insert(GivenCover(g.into()));
        }
        e
    };
    let npc = mw_actors::NPC_KIND;
    let all = [
        spawn(2, npc, "t_guard", None),
        spawn(3, npc, "t_shy", None),
        spawn(4, npc, "t_odd", None),
        spawn(5, "CREA", "t_rat", None),
        spawn(6, npc, "t_guard", Some("seldom")),
        spawn(7, npc, "t_guard", Some("no such style")),
    ];
    app.world_mut().run_schedule(FixedUpdate);
    let of = |app: &App| {
        let id = |name| app.world().resource::<AiCoverStyles>().0.id(name);
        let (glad, seldom) = (id("glad"), id("seldom"));
        all.map(|e| app.world().get::<AiUsesCover>(e).map(|u| if Some(u.0) == glad { "glad" } else { assert_eq!(Some(u.0), seldom); "seldom" }))
    };
    assert_eq!(of(&app), [Some("glad"), Some("seldom"), None, None, Some("seldom"), Some("glad")]);
    app.insert_resource(AiCoverStyles::default());
    app.world_mut().run_schedule(FixedUpdate);
    assert!(all.iter().all(|e| app.world().get::<AiUsesCover>(*e).is_none()), "the styles gone, so is everybody's");
}
