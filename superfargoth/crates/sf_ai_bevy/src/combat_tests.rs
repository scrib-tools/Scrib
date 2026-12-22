//! `AI15a2` headless tests for [`crate::combat`]: a hit answered per temperament (fight back = an `Attacked`
//! hostile with the hit's harm as threat and Alerted toward the attacker; flee = a flee request and no hostility;
//! freeze = neither), forgetting an unseen hostile while a seen one stays, hostility making sight concerned, the
//! store binding the tunables, and the save carrying the lists (rebased on load).

// Exact assertions on purpose (threat is the harm handed in, bit for bit).
#![allow(clippy::float_cmp)]

use std::collections::BTreeMap;

use bevy::MinimalPlugins;
use bevy_app::App;
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_ai::{AwarenessBand, Concern, ConcernRelation, HostileReason, RelationOf, TemperamentId};
use sf_ids::ActorKey;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::sight_tests::{PLAYER, Walls, app as sight_app, mover, step, target, wpos};
use crate::{
    AiActor, AiAwareness, AiCombatConfig, AiConcernPlugin, AiConcernRules, AiDamaged, AiFleeRequest, AiHostilities,
    AiObserver, AiPerceptClock, AiRelations, AiSightPlugin, ai_load, ai_save,
};

/// Temperaments by actor (the host's hook); everyone is a stranger to everything.
struct Tempers(BTreeMap<ActorKey, TemperamentId>);

impl RelationOf for Tempers {
    fn relation(&self, _observer: ActorKey, _concern: &Concern) -> ConcernRelation {
        ConcernRelation::Stranger
    }

    fn temperament(&self, observer: ActorKey) -> Option<TemperamentId> {
        self.0.get(&observer).copied()
    }
}

/// The sight test app plus the concern plugin (which adds hostility), with `tempers` as (actor, temperament name).
fn combat_app(tempers: &[(u128, &str)]) -> App {
    let mut app = sight_app(60.0);
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    let ids: BTreeMap<_, _> = {
        let rules = &app.world().resource::<AiConcernRules>().0;
        tempers.iter().map(|&(k, name)| (ActorKey(k), rules.temperaments().id(name).expect("shipped temperament"))).collect()
    };
    app.insert_resource(AiRelations(Box::new(Tempers(ids))));
    app
}

/// An NPC at `at` facing +Z, not on watch (only hostility or a concerning target makes sight climb).
fn npc(app: &mut App, key: u128, at: Vec3) -> Entity {
    app.world_mut().spawn((AiActor(ActorKey(key)), AiObserver { eye_m: crate::sight_tests::EYE }, mover(at, 0.0))).id()
}

fn hit(app: &mut App, victim: Entity, by: Entity, harm: f32) {
    app.world_mut().write_message(AiDamaged { victim, by: Some(by), at: wpos(Vec3::ZERO), harm });
}

fn book(app: &App) -> &AiHostilities {
    app.world().resource::<AiHostilities>()
}

fn flee_requests(app: &App) -> Vec<AiFleeRequest> {
    app.world().resource::<Messages<AiFleeRequest>>().iter_current_update_messages().copied().collect()
}

#[test]
fn a_fighter_hit_by_the_player_turns_hostile_with_the_harm_as_threat_and_is_alerted() {
    let mut app = combat_app(&[(1, "fight")]);
    let guard = npc(&mut app, 1, Vec3::ZERO);
    // Behind it: the hit alone tells it who.
    let player = target(&mut app, Vec3::new(0.0, 0.0, -1.5));
    step(&mut app);
    let tick = app.world().resource::<AiPerceptClock>().tick;
    hit(&mut app, guard, player, 0.25);
    step(&mut app);
    let h = book(&app).get(ActorKey(1)).expect("hostile after the hit").get(PLAYER).expect("to the player");
    assert_eq!((h.reason, h.since_tick, h.threat), (HostileReason::Attacked, tick + 1, 0.25));
    assert_eq!(app.world().get::<AiAwareness>(guard).unwrap().0.band(PLAYER), AwarenessBand::Alerted);
    hit(&mut app, guard, player, 0.25);
    step(&mut app);
    let h = book(&app).get(ActorKey(1)).unwrap().get(PLAYER).unwrap();
    assert!(h.threat > 0.49 && h.threat <= 0.5, "a second hit adds its harm (one tick of decay): {}", h.threat);
    assert!(flee_requests(&app).is_empty());
}

#[test]
fn a_fleer_asks_to_flee_and_a_freezer_cowers_neither_turns_hostile() {
    let mut app = combat_app(&[(1, "flee"), (2, "freeze")]);
    let scholar = npc(&mut app, 1, Vec3::ZERO);
    let clerk = npc(&mut app, 2, Vec3::new(4.0, 0.0, 0.0));
    let player = target(&mut app, Vec3::new(0.0, 0.0, -1.5));
    step(&mut app);
    hit(&mut app, scholar, player, 0.3);
    hit(&mut app, clerk, player, 0.3);
    step(&mut app);
    assert!(book(&app).is_empty(), "no hostility: {:?}", book(&app));
    assert_eq!(flee_requests(&app), [AiFleeRequest { victim: scholar, actor: ActorKey(1), from: Some(PLAYER), at: None }]);
    // Both still know who hit them.
    for e in [scholar, clerk] {
        assert_eq!(app.world().get::<AiAwareness>(e).unwrap().0.band(PLAYER), AwarenessBand::Alerted);
    }
}

#[test]
fn an_unknown_source_makes_no_one_hostile() {
    let mut app = combat_app(&[(1, "fight")]);
    let guard = npc(&mut app, 1, Vec3::ZERO);
    let trap = app.world_mut().spawn_empty().id();
    hit(&mut app, guard, trap, 0.5);
    step(&mut app);
    assert!(book(&app).is_empty());
}

#[test]
fn an_unseen_hostile_is_forgotten_after_forget_s_and_a_seen_one_is_kept() {
    let mut app = combat_app(&[(1, "fight"), (2, "fight")]);
    app.world_mut().resource_mut::<AiCombatConfig>().0.forget_s = 1.0;
    // NPC 1 has the player 1.5 m behind it; NPC 2 faces the player 13 m ahead of it (both face +Z).
    let blind = npc(&mut app, 1, Vec3::ZERO);
    let watcher = npc(&mut app, 2, Vec3::new(0.0, 0.0, -14.5));
    let player = target(&mut app, Vec3::new(0.0, 0.0, -1.5));
    step(&mut app);
    hit(&mut app, blind, player, 0.1);
    hit(&mut app, watcher, player, 0.1);
    step(&mut app);
    assert!(book(&app).hostile(ActorKey(1), PLAYER) && book(&app).hostile(ActorKey(2), PLAYER));
    // It slips away behind NPC 1's back, past `ai.perception.keep_m` of where that one last knew it, in NPC 2's sight.
    app.world_mut().get_mut::<sf_controller_bevy::Mover>(player).unwrap().loco.position = wpos(Vec3::new(0.0, 0.0, -8.0));
    // 1 s at 60 Hz, plus slack for the first sight period.
    for _ in 0..70 {
        step(&mut app);
    }
    assert!(!book(&app).hostile(ActorKey(1), PLAYER), "unseen for forget_s: forgotten");
    assert!(book(&app).hostile(ActorKey(2), PLAYER), "seen every check: kept");
}

#[test]
fn hostility_makes_sight_of_that_target_climb_past_the_unconcerned_cap() {
    let mut app = combat_app(&[]);
    let hostile = npc(&mut app, 1, Vec3::ZERO);
    let calm = npc(&mut app, 2, Vec3::new(1.0, 0.0, 0.0));
    let _player = target(&mut app, Vec3::new(0.5, 0.0, 4.0));
    let clock = app.world().resource::<AiPerceptClock>().clock();
    let cfg = app.world().resource::<AiCombatConfig>().0;
    app.world_mut().resource_mut::<AiHostilities>().entry(ActorKey(1)).add(PLAYER, HostileReason::Script, clock, &cfg);
    for _ in 0..120 {
        step(&mut app);
    }
    let band = |e: Entity| app.world().get::<AiAwareness>(e).unwrap().0.band(PLAYER);
    assert_eq!(band(hostile), AwarenessBand::Alerted, "a hostile target concerns it");
    assert_eq!(band(calm), AwarenessBand::Unaware, "the same sight, not hostile: capped");
}

#[test]
fn the_combat_tunables_bind_from_the_store() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin));
    app.init_resource::<Walls>();
    app.add_plugins((AiSightPlugin::<Walls>::default(), AiConcernPlugin::<Walls>::default()));
    app.update();
    assert_eq!(app.world().resource::<AiCombatConfig>().0, sf_ai::CombatConfig::default());
    for (name, value) in [("ai.combat.forget_s", "7.5"), ("ai.combat.max_hostile", "3"), ("ai.combat.switch_margin", "0.4")] {
        app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    }
    app.update();
    let c = app.world().resource::<AiCombatConfig>().0;
    assert_eq!((c.forget_s, c.max_hostile, c.switch_margin), (7.5, 3, 0.4));
}

#[test]
fn hostilities_round_trip_through_the_save_and_rebase_to_the_loading_clock() {
    let mut app = combat_app(&[(1, "fight")]);
    let guard = npc(&mut app, 1, Vec3::ZERO);
    let player = target(&mut app, Vec3::new(0.0, 0.0, -1.5));
    for _ in 0..50 {
        step(&mut app);
    }
    hit(&mut app, guard, player, 0.4);
    step(&mut app);
    let save = ai_save(app.world()).expect("a section with the hostility");
    assert!(save.combat().any(|(k, h)| k == ActorKey(1) && h.get(PLAYER).is_some()));

    // A fresh session: its clock is at 3 when the save loads.
    let mut other = combat_app(&[]);
    other.world_mut().resource_mut::<AiPerceptClock>().tick = 3;
    ai_load(other.world_mut(), save);
    let h = book(&other).get(ActorKey(1)).expect("loaded").get(PLAYER).expect("still hostile to the player");
    assert_eq!((h.reason, h.since_tick, h.last_seen_tick), (HostileReason::Attacked, 3, 3));
    assert!(h.threat > 0.0 && h.threat <= 0.4);
}

/// `AI15b`: the fighter facing the player it was hit by engages it, pinned, with one attack bark for the fight; the
/// fight ends with the hostility.
#[test]
fn a_hit_fighter_engages_pinned_with_one_attack_bark_and_stops_when_the_hostility_ends() {
    use sf_ai::{CombatMethod, Pin};
    use crate::AiCombat;
    use crate::alloc::AiPin;
    use crate::barks::{ATTACK, BarkCue};
    let mut app = combat_app(&[(1, "fight")]);
    let guard = npc(&mut app, 1, Vec3::ZERO);
    let player = target(&mut app, Vec3::new(0.0, 0.0, 4.0));
    step(&mut app);
    hit(&mut app, guard, player, 0.2);
    for _ in 0..30 {
        step(&mut app);
    }
    let fight = *app.world().get::<AiCombat>(guard).expect("the combat drive won");
    assert_eq!((fight.target.target, fight.method, fight.barked), (PLAYER, CombatMethod::Engage, true));
    assert_eq!(fight.goal, wpos(Vec3::new(0.0, 0.0, 4.0)), "the player's feet");
    assert_eq!(fight.ring_m, app.world().resource::<AiCombatConfig>().0.engage_m, "no reach: the ring is engage_m");
    assert_eq!(app.world().get::<AiPin>(guard).map(|p| p.0), Some(Pin::Combat));
    let attacks = app.world().resource::<Messages<BarkCue>>().iter_current_update_messages().filter(|c| c.concept.as_str() == ATTACK).count();
    assert_eq!(attacks, 1, "one attack bark per fight");

    let _ = app.world_mut().resource_mut::<AiHostilities>().remove(ActorKey(1));
    step(&mut app);
    step(&mut app);
    assert!(app.world().get::<AiCombat>(guard).is_none() && app.world().get::<AiPin>(guard).is_none());
}
