//! Headless tests for damage as a stimulus (`MA15b`): a hit from behind (out of sight) alerts the
//! victim toward its attacker on the hit's tick, the attacker's feet as its last-known position,
//! and forces the next sight check; an NPC attacker by its actor key; an unknown source only wakes.
//! And for combat's landed hits told as damage: who, where and how much, once per hit.

use glam::Vec3;
use bevy_app::App;
use sf_action::TagId;
use sf_ai::{AwarenessBand, PerceptTarget};
use sf_combat::{DamageType, Dealt, GuardResult, Side, Tier};
use sf_combat_bevy::{Combatant, HitLanded};
use sf_coords::WorldPos;
use sf_ids::ActorKey;

use super::*;
use crate::damage::{add_hits, hurt};
use crate::sight_tests::{PLAYER, app, mover, observer, step, target, wpos};

fn hit(app: &mut App, victim: Entity, by: Option<Entity>, at: Vec3) {
    app.world_mut().write_message(AiDamaged { victim, by, at: wpos(at), harm: 0.0 });
}

fn meter(app: &App, e: Entity) -> &sf_ai::AwarenessMeter {
    &app.world().get::<AiAwareness>(e).unwrap().0
}

fn forced(app: &App, e: Entity) -> bool {
    app.world().get::<AiSightTimer>(e).unwrap().0.is_forced()
}

#[test]
fn a_hit_from_behind_alerts_toward_the_attacker_on_the_hits_tick() {
    let mut app = app(60.0);
    let npc = observer(&mut app, 1, Vec3::ZERO);
    // Behind the NPC (it faces +Z): never in its cone.
    let player = target(&mut app, Vec3::new(0.0, 0.0, -1.5));
    step(&mut app);
    assert!(meter(&app, npc).get(PLAYER).is_none(), "out of the cone: unseen before the hit");
    let tick = app.world().resource::<AiPerceptClock>().tick;
    hit(&mut app, npc, Some(player), Vec3::new(0.0, 1.2, -0.5));
    step(&mut app);
    let a = meter(&app, npc).get(PLAYER).expect("the attacker is known on the hit's tick");
    assert_eq!(a.band, AwarenessBand::Alerted);
    assert_eq!(a.last_seen.tick, tick + 1);
    assert_eq!(a.last_seen.pos, wpos(Vec3::new(0.0, 0.0, -1.5)), "the attacker's feet, not the hit point");
    assert_eq!(a.last_contact, Some(tick + 1));
    assert!(forced(&app, npc), "the next tick's sight check is forced");
}

#[test]
fn an_npc_attacker_is_known_by_its_actor_key() {
    let mut app = app(60.0);
    let npc = observer(&mut app, 1, Vec3::ZERO);
    let other = app.world_mut().spawn((AiActor(ActorKey(7)), mover(Vec3::new(1.0, 0.0, 0.0), 0.0))).id();
    hit(&mut app, npc, Some(other), Vec3::new(0.5, 1.2, 0.0));
    step(&mut app);
    let a = meter(&app, npc).get(PerceptTarget::Actor(ActorKey(7))).expect("entry for the NPC attacker");
    assert_eq!(a.band, AwarenessBand::Alerted);
    assert_eq!(a.last_seen.pos, wpos(Vec3::new(1.0, 0.0, 0.0)));
}

#[test]
fn an_unknown_source_only_wakes_the_victim() {
    let mut app = app(60.0);
    let npc = observer(&mut app, 1, Vec3::ZERO);
    let trap = app.world_mut().spawn_empty().id();
    step(&mut app);
    app.world_mut().get_mut::<AiAwareness>(npc).unwrap().0.fall_asleep();
    hit(&mut app, npc, Some(trap), Vec3::new(0.0, 0.0, 1.0));
    step(&mut app);
    assert!(!meter(&app, npc).asleep(), "damage always wakes");
    assert!(meter(&app, npc).entries().is_empty(), "no entry for an unknown source");
    assert!(forced(&app, npc));
}

fn landed(world: &mut World, damage: &[(DamageType, f32)]) -> HitLanded {
    let attacker = world.spawn_empty().id();
    let defender = world.spawn_empty().id();
    HitLanded {
        attacker,
        defender,
        hit: 0,
        point: WorldPos::ORIGIN,
        kind: TagId::of("test.hit"),
        tier: Tier::default(),
        side: Side::default(),
        guard: GuardResult::default(),
        feel: TagId::of("test.feel"),
        credit: Some(attacker),
        damage: Dealt::from_packet(damage),
        buildup: Dealt::default(),
        push: 0.0,
        note: None,
        token: None,
        raw: 0.0,
        absorbed: 0.0,
    }
}

#[test]
fn a_hit_reports_its_damage_as_a_share_of_the_defenders_max_health() {
    let mut world = World::new();
    let hit = landed(&mut world, &[(DamageType::of("physical"), 12.0), (DamageType::of("fire"), 3.0)]);
    let d = hurt(&hit, Some(60.0));
    assert_eq!((d.victim, d.by, d.at), (hit.defender, Some(hit.attacker), WorldPos::ORIGIN));
    assert!((d.harm - 0.25).abs() < 1e-6, "15 of 60: {}", d.harm);
    assert!(hurt(&hit, None).harm.abs() < f32::EPSILON, "no health: no harm");
    assert!(hurt(&hit, Some(0.0)).harm.abs() < f32::EPSILON, "a zero max never divides");
}

/// Struck by a fighter (no mover, nobody looks out for it): told once, and known at the fighter's feet on the same tick.
#[test]
fn a_landed_hit_is_told_once_with_who_where_and_how_much() {
    let mut app = app(60.0);
    add_hits(&mut app);
    let npc = observer(&mut app, 1, Vec3::ZERO);
    step(&mut app);
    assert!(app.world().resource::<Messages<AiDamaged>>().is_empty(), "without combat's messages it does nothing");
    app.add_message::<HitLanded>();
    // 100 at full health.
    app.world_mut().entity_mut(npc).insert(Combatant::new(link_cross_tests::dead()));
    let feet = Vec3::new(0.0, 0.0, -1.5);
    let foe = app.world_mut().spawn((AiActor(ActorKey(7)), fighter_tests::action_body(7, feet))).id();
    let point = wpos(Vec3::new(0.0, 1.2, -0.3));
    let blow = landed(app.world_mut(), &[(DamageType::of("physical"), 20.0)]);
    app.world_mut().write_message(HitLanded { attacker: foe, credit: Some(foe), defender: npc, point, ..blow });
    step(&mut app);
    let a = *meter(&app, npc).get(PerceptTarget::Actor(ActorKey(7))).expect("known on the hit's tick");
    assert_eq!((a.band, a.last_seen.pos), (AwarenessBand::Alerted, wpos(feet)));
    step(&mut app);
    let told: Vec<_> = app.world_mut().resource_mut::<Messages<AiDamaged>>().drain().collect();
    assert_eq!(told, [AiDamaged { victim: npc, by: Some(foe), at: point, harm: 0.2 }]);
}
