//! `MA10a`: the Fight rating as hostility on sight, and `AI37` the Flee rating as flight, headless on the search harness (synthetic settings, no records).

use bevy_app::App;
use bevy_math::Vec3;
use mw_ai::settings::FightGmst;
use sf_ai::{AwarenessBand, HostileReason};
use sf_ai_bevy::{AiCombat, AiConcernPlugin, AiFlight, AiHostilities, Perceivable, PerceivablePose};
use sf_ids::ActorKey;

use super::drive_tests::{Floor, home};
use super::search_tests::{HZ, TARGET, app as search_app, raise, spawn_stationary_at};
use crate::fight_sight::{FightSetting, hostile_on_sight_of};

const AGGRESSIVE: u128 = 3;
const PEACEFUL: u128 = 4;

fn setting(fight: i32) -> FightSetting {
    FightSetting { fight, flee: 0, disposition: 50, npc: true, ignore_height: false }
}

fn app() -> App {
    let mut app = search_app(true);
    app.add_plugins(AiConcernPlugin::<Floor>::default());
    crate::fight_sight::add(&mut app);
    // The player's body: a sight target 6 m east of the actors' post.
    app.world_mut().spawn((
        Perceivable { target: TARGET, chest_m: 1.2, head_m: 1.6 },
        PerceivablePose { feet: home().offset(Vec3::new(6.0, 0.0, 0.0)), velocity: Vec3::ZERO },
    ));
    app
}

fn run(app: &mut App, secs: usize) {
    for _ in 0..secs * HZ {
        app.update();
    }
}

#[test]
fn the_rule_is_the_fight_rating_gated_by_sight() {
    let g = FightGmst::default();
    assert!(hostile_on_sight_of(&setting(100), 100.0, true, &g), "Fight 100 attacks on sight");
    assert!(!hostile_on_sight_of(&setting(100), 100.0, false, &g), "unseen: no");
    assert!(!hostile_on_sight_of(&setting(0), 100.0, true, &g), "Fight 0 never");
    // A creature (disposition counts as 50) with Fight 90 at point blank crosses 100 through the distance bias.
    let creature = FightSetting { npc: false, ..setting(90) };
    assert!(hostile_on_sight_of(&creature, 0.0, true, &g));
    assert!(!hostile_on_sight_of(&creature, 5000.0, true, &g), "far away the bias is gone");
}

#[test]
fn an_aggressive_actor_that_sees_the_player_turns_hostile_and_engages_a_peaceful_one_does_not() {
    let mut app = app();
    let a = spawn_stationary_at(&mut app, home(), 0.0, AGGRESSIVE);
    let p = spawn_stationary_at(&mut app, home(), 0.0, PEACEFUL);
    app.world_mut().entity_mut(a).insert(setting(100));
    app.world_mut().entity_mut(p).insert(setting(0));
    run(&mut app, 1);
    // Nothing noticed yet: nobody is hostile.
    assert!(app.world().resource::<AiHostilities>().is_empty());
    for _ in 0..10 {
        raise(&mut app, a, AwarenessBand::Alerted);
        raise(&mut app, p, AwarenessBand::Alerted);
        run(&mut app, 1);
    }
    let h = app.world().resource::<AiHostilities>();
    let entry = h.get(ActorKey(AGGRESSIVE)).and_then(|l| l.get(TARGET)).expect("the aggressive actor is hostile to the player");
    assert_eq!(entry.reason, HostileReason::Rating);
    assert!(!h.hostile(ActorKey(PEACEFUL), TARGET), "Fight 0 stays peaceful");
    assert!(app.world().get::<AiCombat>(a).is_some_and(|c| c.target.target == TARGET), "the combat drive engages");
    assert!(app.world().get::<AiCombat>(p).is_none());
}

/// BG-428: nobody put these actors on watch, as in the game: the rating alone makes one notice the player and attack, as a walker
/// and as a fighter (an action body without a mover). The peaceful one stays off watch.
#[test]
fn an_aggressive_actor_nobody_put_on_watch_attacks_on_sight() {
    for fighter in [false, true] {
        let mut app = app();
        let facing = std::f32::consts::FRAC_PI_2;
        let a = spawn_stationary_at(&mut app, home(), facing, AGGRESSIVE);
        let p = spawn_stationary_at(&mut app, home(), facing, PEACEFUL);
        app.world_mut().entity_mut(a).remove::<sf_ai_bevy::AiWatchful>().insert(setting(100));
        app.world_mut().entity_mut(p).remove::<sf_ai_bevy::AiWatchful>().insert(setting(0));
        if fighter {
            let m = app.world().get::<sf_controller_bevy::Mover>(a).unwrap();
            let body = sf_action_bevy::ActionBody::new(m.loco.clone(), m.params, m.frame_origin);
            app.world_mut().entity_mut(a).remove::<sf_controller_bevy::Mover>().insert(body);
        }
        run(&mut app, 8);
        let h = app.world().resource::<AiHostilities>();
        assert!(h.hostile(ActorKey(AGGRESSIVE), TARGET), "fighter {fighter}: it never noticed the player");
        assert!(!h.hostile(ActorKey(PEACEFUL), TARGET));
        assert!(app.world().get::<sf_ai_bevy::AiWatchful>(p).is_none());
    }
}

#[test]
fn the_flee_rating_runs_at_100_and_health_counts_as_the_records_weigh_it() {
    let g = mw_ai::settings::FleeGmst::default();
    let flees = |flee: i32, health: (f32, f32), g: &_| crate::flee_rating::flees_of(&FightSetting { flee, npc: false, ..setting(90) }, health, 100.0, g);
    assert!(flees(100, (20.0, 20.0), &g), "Flee 100 runs unhurt");
    assert!(!flees(99, (1.0, 20.0), &g), "the shipped weights never reach 100 below it");
    let timid = mw_ai::settings::FleeGmst { health_mult: 120.0, ..g };
    assert!(flees(0, (1.0, 20.0), &timid) && !flees(0, (18.0, 20.0), &timid), "wounded it runs, whole it does not");
}

/// `AI37`: struck by the player, a creature with Flee 100 runs; one with Flee 0 and a guard (its temperament fights, whatever
/// its record's Flee) fight back.
#[test]
fn a_creature_with_flee_100_runs_a_guard_does_not() {
    const TIMID: u128 = 5;
    const BOLD: u128 = 6;
    const GUARD: u128 = 7;
    struct Guard(sf_ai::TemperamentId);
    impl sf_ai::RelationOf for Guard {
        fn relation(&self, _: ActorKey, _: &sf_ai::Concern) -> sf_ai::ConcernRelation {
            sf_ai::ConcernRelation::Stranger
        }

        fn temperament(&self, observer: ActorKey) -> Option<sf_ai::TemperamentId> {
            (observer == ActorKey(GUARD)).then_some(self.0)
        }
    }
    let mut app = app();
    let fights = app.world().resource::<sf_ai_bevy::AiConcernRules>().0.temperaments().id("fight").expect("a shipped temperament");
    app.insert_resource(sf_ai_bevy::AiRelations(Box::new(Guard(fights))));
    let of = |flee: i32, npc: bool| FightSetting { flee, npc, ..setting(0) };
    let all = [(TIMID, of(100, false)), (BOLD, of(0, false)), (GUARD, of(100, true))].map(|(key, s)| {
        let e = spawn_stationary_at(&mut app, home(), 0.0, key);
        app.world_mut().entity_mut(e).insert(s);
        e
    });
    let player = app.world_mut().query_filtered::<bevy_ecs::entity::Entity, bevy_ecs::query::With<Perceivable>>().single(app.world()).unwrap();
    run(&mut app, 1);
    app.world_mut().resource_mut::<sf_ai_bevy::AiFlightConfig>().enabled = true;
    for victim in all {
        app.world_mut().write_message(sf_ai_bevy::AiDamaged { victim, by: Some(player), at: home(), harm: 0.2 });
    }
    for _ in 0..HZ {
        app.update();
        assert!(app.world().get::<AiCombat>(all[0]).is_none(), "never a fight");
    }
    let w = app.world();
    let runs = all.map(|e| w.get::<AiFlight>(e).is_some_and(|f| f.flees(TARGET)));
    assert_eq!(runs, [true, false, false]);
    let hostile = [TIMID, BOLD, GUARD].map(|k| w.resource::<AiHostilities>().hostile(ActorKey(k), TARGET));
    assert_eq!(hostile, [false, true, true]);
}
