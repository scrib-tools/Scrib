//! `LW11a` part 3 over the real install (skipped without one): a lockpick in the player's hand opens a locked object
//! through the approved `pick` use, wears by one, trains Security; empty hands do nothing; the last use is the piece's end.

use bevy_ecs::system::SystemState;
use mw_game_core::player::HOST_KEY;
use mw_interaction::data::{HOLDING_LOCKPICK, VERB_PICK};
use mw_rpg::{ATTR_HEALTH, MwEquipRules, MwSlot, item_health};
use sf_crime::{LockOutcome, LockState, ObjectLaw};
use sf_crime_bevy::{LockAttempted, LockSkillUsed};
use sf_interaction_bevy::{InteractionUser, UseApproved};
use sf_rpg::{AttrValue, Attrs};
use sf_script_bevy::Activated;
use sf_script_bevy::sf_script::Handle;
use sf_stats_bevy::sf_stats::{Cause, CauseKind, StatOp};
use sf_stats_bevy::{StatRules, StatTableRes, Stats};

use super::*;
use crate::tests::{app, install_db};

const CHEST: PlacementId = PlacementId(5);
const PICK: &str = "pick_journeyman_01";

fn locked(app: &mut App) {
    let lock = LockState { level: 1, locked: true, key: None, hp: 1, broken: false, impossible: false };
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(CHEST, ObjectLaw { lock: Some(lock), ..ObjectLaw::default() });
}

fn pick(app: &mut App) -> Vec<LockOutcome> {
    let mut reader = SystemState::<MessageReader<LockAttempted>>::new(app.world_mut());
    let _ = reader.get(app.world()).map(|mut r| r.read().count());
    let activation = Activated { target: Handle(CHEST.0), actor: PLAYER, verb: Some(TagId::of(VERB_PICK).0) };
    app.world_mut().write_message(UseApproved { activation, verb: Some(TagId::of(VERB_PICK)), slot: None });
    app.world_mut().run_schedule(Update);
    for _ in 0..3 {
        app.world_mut().run_schedule(FixedUpdate);
    }
    reader.get(app.world()).map(|mut r| r.read().map(|a| a.outcome).collect()).unwrap_or_default()
}

fn held(app: &App) -> Option<(String, i32)> {
    let pc = &app.world().resource::<Rpg>().state.pc;
    let s = pc.loadout.inventory().get(pc.loadout.slot(MwSlot::CarriedRight.id())?)?;
    Some((s.item.as_str().to_owned(), item_health(&s.attrs, -1)))
}

fn hold(app: &mut App, db: &RecordDb, uses: i64) {
    let mut attrs = Attrs::new();
    attrs.set(RecordId::new(ATTR_HEALTH), AttrValue::Int(uses));
    let loadout = &mut app.world_mut().resource_mut::<Rpg>().state.pc.loadout;
    let stack = loadout.add(RecordId::new(PICK), 1, attrs).expect("added");
    MwEquipRules::from_records(db).equip(loadout, stack).expect("a pick goes in the right hand");
}

/// The crime app over the install with a player whose Security is `skill`.
pub(crate) fn thief(db: &Arc<RecordDb>, skill: f32) -> App {
    let mut app = app(db.clone());
    app.insert_resource(Rpg::new(db.clone()).expect("an Rpg over the install"));
    app.world_mut().spawn((PlayerBody, InteractionUser { user: sf_interaction::UserKey::Player(HOST_KEY), actor: PLAYER, priority: 0, tags: <_>::default() }));
    app.update();
    // The game's stat table, rules and new player, from the stats plugin (its own systems are not run here).
    let mut stats = App::new();
    mw_rpg_bevy::stats::add(&mut stats, Some(db.clone()));
    let (table, rules) = (stats.world().resource::<StatTableRes>().0.clone(), stats.world().resource::<StatRules>().0.clone());
    let player = stats.world_mut().query_filtered::<Entity, With<PlayerCharacter>>().single(stats.world()).expect("the new player");
    let mut sheet = stats.world_mut().entity_mut(player).take::<Stats>().expect("its sheet");
    let op = StatOp::SetBase { stat: table.find("security").expect("the skill"), value: skill };
    sheet.apply(&table, &rules, &[op], Cause { kind: CauseKind::Rules, source: None, tick: 0 }, &mut Vec::new());
    app.insert_resource(StatTableRes(table));
    app.world_mut().spawn((PlayerCharacter { key: HOST_KEY }, sheet));
    app
}

#[test]
fn a_held_pick_opens_a_lock_wears_and_trains_and_its_last_use_ends_it() {
    let Some(db) = install_db().map(Arc::new) else { return };
    let mut app = thief(&db, 100.0);
    locked(&mut app);
    assert_eq!(pick(&mut app), [], "empty hands: nothing happens");

    hold(&mut app, &db, 2);
    assert_eq!(pick(&mut app), [LockOutcome::Unlocked]);
    assert_eq!(held(&app), Some((PICK.to_owned(), 1)), "one use spent");
    let tagged = |app: &mut App| {
        let mut q = app.world_mut().query::<&InteractionUser>();
        q.iter(app.world()).any(|u| u.tags.contains(&TagId::of(HOLDING_LOCKPICK)))
    };
    assert!(tagged(&mut app), "the pick verb's user tag");
    assert!(app.world().resource::<Messages<LockSkillUsed>>().iter_current_update_messages().count() > 0, "Security is trained");

    app.world_mut().write_message(sf_crime_bevy::CrimeCommand::Lock { object: CHEST, level: Some(1) });
    app.world_mut().run_schedule(FixedUpdate);
    assert_eq!(pick(&mut app), [LockOutcome::Unlocked]);
    assert_eq!(held(&app), None, "the last use: the piece is gone");
    app.world_mut().run_schedule(FixedUpdate);
    assert!(!tagged(&mut app), "empty hands again");
}

/// `LW11b`: with the UI the same use opens the minigame's screen; the player's hands find the spot and turn, a snapped
/// or used-up pick gives way to the next, Back leaves at no cost.
#[test]
fn with_the_ui_a_lock_is_picked_by_hand() {
    use sf_crime::sweet_spot::SweetSpotSolver;
    use sf_crime_bevy::ChallengeSessions;
    use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
    use sf_ui_screens::{SweetSpotEvent, SweetSpotScreen};

    let Some(db) = install_db().map(Arc::new) else { return };
    let mut app = thief(&db, 100.0);
    let mut ui = RecordDb::new();
    sf_ui::register_kinds(&mut ui).expect("UI kinds");
    app.insert_resource(UiRegistryRes(sf_ui::UiRegistry::build(&ui).0)).init_resource::<ScreenStackRes>();
    app.insert_resource(mw_rpg_bevy::item_use::PcEquip(MwEquipRules::from_records(&db)));
    // The framework's challenge records, which the game's mod loader reads beside the install.
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../superfargoth/base/framework/records/challenges.ron");
    let mut kinds = RecordDb::new();
    sf_crime::challenge::register_kinds(&mut kinds).expect("challenge kinds");
    let source = kinds.add_source("framework", &[]);
    let text = std::fs::read_to_string(file).expect("the framework's records");
    let read = sf_records::apply_record_file(&mut kinds, source, &text, sf_records::RecordFormat::Ron).expect("challenges.ron");
    assert!(read.errors.is_empty(), "{:?}", read.errors);
    app.insert_resource(locks::challenge_kinds(&kinds));
    lock_view::add(&mut app);
    locked(&mut app);
    hold(&mut app, &db, 1);

    let frame = |app: &mut App, aim_deg: f32, turn: bool| {
        app.world_mut().write_message(SweetSpotEvent::Input { screen: Entity::PLACEHOLDER, aim_deg, turn });
        app.world_mut().run_schedule(Update);
        app.world_mut().run_schedule(FixedUpdate);
    };
    // Switched off, the roll opens it as before.
    assert_eq!(pick(&mut app), [LockOutcome::Unlocked]);
    app.world_mut().write_message(sf_crime_bevy::CrimeCommand::Lock { object: CHEST, level: Some(1) });
    hold(&mut app, &db, 1);
    let mut spare = Attrs::new();
    spare.set(RecordId::new(ATTR_HEALTH), AttrValue::Int(7));
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new(PICK), 1, spare).expect("a spare");
    app.world_mut().resource_mut::<sf_crime_bevy::ChallengeSettings>().by_hand = true;
    frame(&mut app, 0.0, false);
    let is_open = |app: &App| app.world().resource::<ScreenStackRes>().0.is_open(lock_view::LOCKPICK);
    assert_eq!(pick(&mut app), [], "no roll: the lock waits for the player's hands");
    app.world_mut().run_schedule(Update);
    assert!(is_open(&app));

    // Back leaves; the same lock opens again.
    app.world_mut().write_message(SweetSpotEvent::Leave { screen: Entity::PLACEHOLDER });
    frame(&mut app, 0.0, false);
    frame(&mut app, 0.0, false);
    assert!(!is_open(&app));
    assert_eq!(held(&app), Some((PICK.to_owned(), 1)), "leaving costs nothing");
    assert_eq!(pick(&mut app), []);
    frame(&mut app, 0.0, false);

    // Far off the spot: a jam takes the last use, the spare comes to the hand and the session goes on.
    let spot = |app: &App| {
        let s = app.world().resource::<ChallengeSessions>().on(CHEST).expect("a session");
        SweetSpotSolver::spot_deg(s.state().0, &s.start, s.state().1)
    };
    let away = if spot(&app) > 0.0 { -85.0 } else { 85.0 };
    frame(&mut app, away, false);
    for _ in 0..12 {
        frame(&mut app, 0.0, false);
    }
    for _ in 0..45 {
        frame(&mut app, 0.0, true);
    }
    assert_eq!(held(&app), Some((PICK.to_owned(), 7)), "the spare is readied");
    // On the spot: it opens, trains, and the screen goes.
    let back = spot(&app) - away;
    for i in 0..40 {
        frame(&mut app, if i == 20 { back } else { 0.0 }, false);
    }
    let shown = app.world_mut().query::<&SweetSpotScreen>().iter(app.world()).map(|s| s.model.aim_deg).last();
    assert!(shown.is_some_and(|a| (a - spot(&app)).abs() < 1.0), "the view shows the pick on the spot: {shown:?}");
    for _ in 0..70 {
        frame(&mut app, 0.0, true);
    }
    assert!(app.world().resource::<ChallengeSessions>().on(CHEST).is_none());
    let law = app.world().resource::<ObjectLaws>().get(CHEST).and_then(|l| l.lock.clone()).expect("its lock");
    assert!(!law.locked, "open");
    frame(&mut app, 0.0, false);
    assert!(!is_open(&app));
}

#[test]
fn every_told_lock_outcome_has_its_words() {
    use sf_crime::LockOutcome as O;
    let words = include_str!("../../../base/l10n/en/bevyrrowind.ftl");
    let told: Vec<_> = [O::Unlocked, O::Failed, O::ToolBroken, O::Impossible, O::Disarmed, O::TrapSprung, O::Forced].into_iter().filter_map(lock_view::outcome_key).collect();
    assert_eq!(told.len(), 7);
    for key in told {
        assert!(words.lines().any(|l| l.starts_with(&format!("{key} = "))), "{key} has no words");
    }
}
