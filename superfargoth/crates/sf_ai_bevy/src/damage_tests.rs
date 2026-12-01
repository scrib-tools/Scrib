//! Headless tests for damage as a stimulus (`MA15b`): a hit from behind (out of sight) alerts the
//! victim toward its attacker on the hit's tick, the attacker's feet as its last-known position,
//! and forces the next sight check; an NPC attacker by its actor key; an unknown source only wakes.

use glam::Vec3;
use bevy_app::App;
use sf_ai::{AwarenessBand, PerceptTarget};
use sf_ids::ActorKey;

use super::*;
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
