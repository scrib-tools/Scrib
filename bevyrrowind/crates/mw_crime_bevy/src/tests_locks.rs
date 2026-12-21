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

#[test]
fn a_held_pick_opens_a_lock_wears_and_trains_and_its_last_use_ends_it() {
    let Some(db) = install_db().map(Arc::new) else { return };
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
    let op = StatOp::SetBase { stat: table.find("security").expect("the skill"), value: 100.0 };
    sheet.apply(&table, &rules, &[op], Cause { kind: CauseKind::Rules, source: None, tick: 0 }, &mut Vec::new());
    app.insert_resource(StatTableRes(table));
    app.world_mut().spawn((PlayerCharacter { key: HOST_KEY }, sheet));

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
