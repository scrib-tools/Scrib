//! Headless tests for [`crate::concerns`] (`AI19c`): world changes through the default feed table become
//! one concern each with the mapped kind, owners opening their own doors raise nothing, repeated snuffs merge
//! and relights resolve them, the witnesses who saw the culprit are listed, and the tunables bind; the loader
//! also reads the `AI20a` rules.

// Exact assertions on purpose (values from the data file come back bit for bit).
#![allow(clippy::float_cmp)]

use bevy::MinimalPlugins;
use glam::Vec3;
use sf_ai::{ConcernObject, PerceptTarget};
use sf_console_bevy::ConsolePlugin;
use sf_ids::{ActorKey, PlayerKey};
use sf_interaction::{
    CHANGE_DESTROYED, CHANGE_LANDED, CHANGE_OPENED, CHANGE_RELIT, CHANGE_SNUFFED, ChangeDetail, ChangeOwner, TagId, UserKey,
    WorldChange,
};
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world::PlacementId;

use super::*;
use crate::sight_tests::{PLAYER, Walls, app, observer, step, target};

const PLAYER_AT: Vec3 = Vec3::new(0.0, 0.0, 10.0);
const OWNER: ActorKey = ActorKey(77);
const ME: UserKey = UserKey::Player(PlayerKey(1));

/// The player at z 10; observer 1 at z 4 faces it (+Z), observer 2 at z 16 faces away.
fn scene() -> App {
    let mut app = app(60.0);
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    target(&mut app, PLAYER_AT);
    observer(&mut app, 1, Vec3::new(0.0, 0.0, 4.0));
    observer(&mut app, 2, Vec3::new(0.0, 0.0, 16.0));
    app
}

fn change(kind: TagId, object: u128, culprit: Option<UserKey>, owner: Option<ChangeOwner>) -> WorldChange {
    WorldChange {
        tick: sf_interaction::Tick(0),
        kind,
        object: PlacementId(object),
        at: PLAYER_AT + Vec3::X,
        culprit,
        owner,
        home: None,
        cause: None,
        detail: ChangeDetail::None,
    }
}

fn send(app: &mut App, changes: &[WorldChange]) {
    for c in changes {
        app.world_mut().resource_mut::<AiConcernInbox>().push(*c, None);
    }
    step(app);
}

/// One concern: kind name, object, culprit, who knows it, count.
type Row = (String, u128, Option<PerceptTarget>, Vec<u128>, u32);

/// Every concern as a [`Row`], by object.
fn board(app: &App) -> Vec<Row> {
    let feeds = app.world().resource::<AiConcernFeeds>();
    let b = app.world().resource::<AiConcernBoard>();
    let mut rows: Vec<_> = b
        .board
        .iter()
        .map(|c| {
            let Some(ConcernObject::Placement(p)) = c.object else { panic!("placement concerns only") };
            (feeds.table.name(c.kind).unwrap().to_owned(), p.0, c.culprit, c.known_by.iter().map(|k| k.0).collect(), c.count)
        })
        .collect();
    rows.sort_by_key(|r| r.1);
    rows
}

#[test]
fn changes_raise_one_concern_each_with_the_mapped_kind_and_its_witnesses() {
    let mut app = scene();
    send(
        &mut app,
        &[
            // The player opens someone's door: trespass, seen by 1 (2 faces away).
            change(CHANGE_OPENED, 10, Some(ME), Some(ChangeOwner::Actor(OWNER))),
            // The owner opens their own: nothing.
            change(CHANGE_OPENED, 11, Some(UserKey::Actor(OWNER)), Some(ChangeOwner::Actor(OWNER))),
            // An unowned door: nothing.
            change(CHANGE_OPENED, 12, Some(ME), None),
            // A lamp snuffed by a rule (water): darkened, nobody to blame.
            change(CHANGE_SNUFFED, 20, None, None),
            // A crate destroyed by the player: harm.
            change(CHANGE_DESTROYED, 30, Some(ME), None),
        ],
    );
    assert_eq!(
        board(&app),
        vec![
            ("trespass".to_owned(), 10, Some(PLAYER), vec![1], 1),
            ("darkened".to_owned(), 20, None, vec![], 1),
            ("harm".to_owned(), 30, Some(PLAYER), vec![1], 1),
        ]
    );
    let b = app.world().resource::<AiConcernBoard>();
    let door = b.board.iter().find(|c| c.object == Some(ConcernObject::Placement(PlacementId(10)))).unwrap();
    assert!(door.knows_culprit(ActorKey(1)) && !door.knows_culprit(ActorKey(2)));
    assert_eq!((door.severity, door.ttl_s), (0.4, 300.0));
}

#[test]
fn a_second_snuff_merges_and_relights_resolve_it() {
    let mut app = scene();
    send(&mut app, &[change(CHANGE_SNUFFED, 20, None, None)]);
    send(&mut app, &[change(CHANGE_SNUFFED, 20, None, None)]);
    assert_eq!(board(&app), vec![("darkened".to_owned(), 20, None, vec![], 2)]);
    send(&mut app, &[change(CHANGE_RELIT, 20, None, None)]);
    assert_eq!(board(&app), vec![("darkened".to_owned(), 20, None, vec![], 1)]);
    send(&mut app, &[change(CHANGE_RELIT, 20, None, None)]);
    assert!(board(&app).is_empty());
}

#[test]
fn an_unwitnessed_landing_raises_nothing_and_a_seen_one_does() {
    let mut app = scene();
    // Thrown by an NPC nobody is looking at (it has no body: the rays end at the place, which 1 sees).
    send(&mut app, &[change(CHANGE_LANDED, 40, Some(UserKey::Actor(ActorKey(99))), None)]);
    assert_eq!(board(&app), vec![("nuisance".to_owned(), 40, Some(PerceptTarget::Actor(ActorKey(99))), vec![1], 1)]);
    // Behind everyone's back: nobody saw, no concern.
    let mut far = change(CHANGE_LANDED, 41, Some(ME), None);
    far.at = Vec3::new(0.0, 0.0, -30.0);
    send(&mut app, &[far]);
    assert_eq!(board(&app).len(), 1);
}

#[test]
fn concerns_expire_after_their_ttl() {
    let mut app = scene();
    send(&mut app, &[change(CHANGE_SNUFFED, 20, None, None)]);
    // 600 s at 60 Hz.
    for _ in 0..(600 * 60) {
        step(&mut app);
    }
    assert!(board(&app).is_empty());
}

#[test]
fn the_tunables_reach_the_board_through_the_store() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ConsolePlugin));
    app.init_resource::<Walls>();
    app.add_plugins((AiSightPlugin::<Walls>::default(), AiConcernPlugin::<Walls>::default()));
    app.update();
    assert_eq!(app.world().resource::<AiConcernBoard>().board.config(), sf_ai::ConcernConfig::default());
    for (name, value) in [("ai.concern.cap_per_cell", "2"), ("ai.concern.cell_shift", "0"), ("ai.concern.known_cap", "4")] {
        app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    }
    app.update();
    let cfg = app.world().resource::<AiConcernBoard>().board.config();
    assert_eq!((cfg.cap_per_cell, cfg.cell_shift, cfg.known_cap), (2, 0, 4));
    // AI20b: the notice rate limit and investigation length.
    assert_eq!(app.world().resource::<AiNoticeConfig>().0, sf_ai::NoticeConfig::default());
    for (name, value) in [("ai.notice.repeat_s", "12.5"), ("ai.notice.investigate_min", "3")] {
        app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    }
    app.update();
    let n = app.world().resource::<AiNoticeConfig>().0;
    assert_eq!((n.repeat_s, n.investigate_min), (12.5, 3));
}

#[test]
fn the_loader_reads_the_rules_beside_the_feeds_and_a_mod_row_wins() {
    use sf_ai::{ConcernRelation, Rung};
    use sf_records::{RecordDb, RecordFormat, apply_record_file};
    let mut app = scene();
    assert_eq!(app.world().resource::<AiConcernRules>().0, sf_ai::ConcernRules::defaults(), "the plugin's defaults");
    let mut db = RecordDb::new();
    sf_ai::register_concern_kinds(&mut db).unwrap();
    let base = db.add_source("sf_ai", &[]);
    assert!(sf_ai::apply_default_concerns(&mut db, base).unwrap().errors.is_empty());
    let m = db.add_source("a mod", &[]);
    let text = r#"[
        define(kind: "sf.ai.concern_rule", id: "harm.stranger.unknown", value: (rung: Flee)),
        define(kind: "sf.ai.concern_rule", id: "nope.owner.any", value: (rung: Flee)),
        define(kind: "sf.ai.callout", id: "zorp/lost", value: (on: Loses, say: "zorp.lost", urgency: Alarm)),
        define(kind: "sf.ai.callout", id: "zorp/odd", value: (on: Loses, say: "zorp.odd", urgency: Alarm, chance: 2.0)),
    ]"#;
    assert!(apply_record_file(&mut db, m, text, RecordFormat::Ron).unwrap().errors.is_empty());
    assert_eq!(load_concern_feeds(app.world_mut(), &db), 2, "the unknown kind's row and the call-out with an impossible chance are refused");
    let mut callouts = crate::AiCallouts::default();
    assert_eq!(callouts.read(&db).len(), 1);
    assert_ne!(callouts, crate::AiCallouts::default(), "one is left");
    assert_eq!(*app.world().resource::<crate::AiCallouts>(), callouts);
    let harm = app.world().resource::<AiConcernFeeds>().table.kind("harm").unwrap();
    let rules = &app.world().resource::<AiConcernRules>().0;
    assert_eq!(rules.rung(harm, ConcernRelation::Stranger, false), Rung::Flee);
    assert_eq!(rules.rung(harm, ConcernRelation::Owner, true), Rung::Confront);
}

/// One concern's kind name, severity and ttl.
fn kind_of(app: &App, object: u128) -> Option<(String, f32, f32, u32)> {
    let feeds = app.world().resource::<AiConcernFeeds>();
    let b = app.world().resource::<AiConcernBoard>();
    b.board
        .iter()
        .find(|c| c.object == Some(ConcernObject::Placement(PlacementId(object))))
        .map(|c| (feeds.table.name(c.kind).unwrap().to_owned(), c.severity, c.ttl_s, c.count))
}

/// `AI28a`: the world-change kinds of the shipped table, one concern per trigger with its exact kind, severity and
/// ttl (`superfargoth/base/framework/records/sf_ai_concerns.ron`): a snuffed lamp is `darkened`, a fire `fire` (one per room), an opened or
/// unlocked owned door `trespass` (a faction's door too; its owner opening it raises none), a bashed object
/// `nuisance`.
#[test]
fn world_change_kinds_raise_their_concern_with_the_shipped_severity() {
    use sf_interaction::{CHANGE_BASHED, CHANGE_IGNITED, CHANGE_UNLOCKED};
    let mut app = scene();
    let faction = Some(ChangeOwner::Group(TagId::of("a guild")));
    let own = Some(ChangeOwner::Actor(OWNER));
    let mut fire_a = change(CHANGE_IGNITED, 50, Some(ME), None);
    fire_a.home = Some(PlacementId(900));
    let mut fire_b = change(CHANGE_IGNITED, 51, None, None);
    fire_b.home = Some(PlacementId(900));
    let mut fire_elsewhere = change(CHANGE_IGNITED, 52, None, None);
    fire_elsewhere.home = Some(PlacementId(901));
    send(
        &mut app,
        &[
            change(CHANGE_SNUFFED, 20, Some(ME), None),
            fire_a,
            fire_b,
            fire_elsewhere,
            change(CHANGE_OPENED, 60, Some(ME), own),
            change(CHANGE_OPENED, 61, Some(ME), faction),
            change(CHANGE_UNLOCKED, 62, Some(ME), own),
            change(CHANGE_UNLOCKED, 63, Some(UserKey::Actor(OWNER)), own),
            change(CHANGE_OPENED, 64, Some(UserKey::Actor(OWNER)), own),
            change(CHANGE_BASHED, 70, Some(ME), None),
        ],
    );
    let s = |k: &str, sev: f32, ttl: f32, n: u32| Some((k.to_owned(), sev, ttl, n));
    assert_eq!(kind_of(&app, 20), s("darkened", 0.3, 600.0, 1));
    assert_eq!(kind_of(&app, 50), s("fire", 0.9, 300.0, 2), "two fires in one room are one blaze");
    assert_eq!(kind_of(&app, 51), None, "merged into the room's fire");
    assert_eq!(kind_of(&app, 52), s("fire", 0.9, 300.0, 1), "another room's fire is its own");
    assert_eq!(kind_of(&app, 60), s("trespass", 0.4, 300.0, 1));
    assert_eq!(kind_of(&app, 61), s("trespass", 0.4, 300.0, 1), "a group owner always counts");
    assert_eq!(kind_of(&app, 62), s("trespass", 0.5, 600.0, 1));
    assert_eq!(kind_of(&app, 63), None, "the owner unlocking its own door");
    assert_eq!(kind_of(&app, 64), None, "the owner opening its own door");
    assert_eq!(kind_of(&app, 70), s("nuisance", 0.3, 60.0, 1));
    assert_eq!(app.world().resource::<AiConcernBoard>().board.iter().count(), 7);
    let b = app.world().resource::<AiConcernBoard>();
    let guild_door = b.board.iter().find(|c| c.object == Some(ConcernObject::Placement(PlacementId(61)))).unwrap();
    assert_eq!((guild_door.owner, guild_door.owner_group), (None, Some(group_key(TagId::of("a guild")))));
}
