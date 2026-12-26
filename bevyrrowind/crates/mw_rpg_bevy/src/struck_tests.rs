//! A strike on real sheets ([`crate::effects::test_records::spell_db`]): the victim loses the damage, NPC or player, and
//! perceives an attack by the thrower's body; a thing nobody threw has no attacker.

#![allow(clippy::float_cmp)]

use std::time::Duration;

use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use sf_coords::WorldPos;

use super::*;
use crate::bash::PLAYER_USER;
use crate::stats::MwStats;

const GUARD: sf_rpg::ActorKey = sf_rpg::ActorKey(77);

/// The player's sheet and body, and a guard with a copy of the sheet.
fn app() -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(crate::effects::test_records::spell_db(&[])));
    add(&mut app);
    app.update();
    let body = app.world_mut().spawn(PlayerBody).id();
    let mut sheet = app.world_mut().query_filtered::<&Stats, With<PlayerCharacter>>().single(app.world()).unwrap().clone();
    sheet.owner = StatOwner::Actor(GUARD);
    let guard = app.world_mut().spawn(sheet).id();
    app.update();
    (app, body, guard)
}

fn health(app: &mut App, owner: StatOwner) -> f32 {
    let stats = app.world().resource::<MwStats>().clone();
    let sheets = app.world_mut().query::<&Stats>().iter(app.world()).cloned().collect::<Vec<_>>();
    let sheet = sheets.iter().find(|s| s.owner == owner).unwrap();
    sheet.view(&stats.table.table).current(stats.table.idx.health)
}

/// Strikes `entity`, two frames later: the attacks its perception was told of.
fn strike(app: &mut App, entity: Entity, amount: f32, culprit: Option<UserKey>) -> Vec<AiDamaged> {
    app.world_mut().resource_mut::<Messages<AiDamaged>>().clear();
    app.world_mut().write_message(CharacterStruck { entity, amount, point: WorldPos::ORIGIN, dir: bevy_math::Vec3::X, culprit });
    app.update();
    let out = app.world_mut().resource_mut::<Messages<AiDamaged>>().drain().collect();
    app.update();
    out
}

#[test]
fn a_strike_costs_health_and_blames_the_thrower() {
    let (mut app, body, guard) = app();
    let (npc, host) = (StatOwner::Actor(GUARD), StatOwner::Player(HOST_KEY));
    let (npc_full, host_full) = (health(&mut app, npc), health(&mut app, host));
    assert!(npc_full > 6.0 && host_full > 6.0, "sheets with health");

    let told = strike(&mut app, guard, 3.0, Some(PLAYER_USER));
    let [hit] = told[..] else { panic!("one attack: {told:?}") };
    assert_eq!((hit.victim, hit.by), (guard, Some(body)), "the player's body did it");
    assert!((hit.harm - 3.0 / npc_full).abs() < 1.0e-3, "a share of its health: {}", hit.harm);
    assert_eq!((health(&mut app, npc), health(&mut app, host)), (npc_full - 3.0, host_full));

    // The body was hit, the character pays; an NPC threw it.
    let told = strike(&mut app, body, 4.0, Some(UserKey::Actor(GUARD)));
    assert_eq!(told.iter().map(|d| (d.victim, d.by)).collect::<Vec<_>>(), [(body, Some(guard))]);
    assert_eq!((health(&mut app, npc), health(&mut app, host)), (npc_full - 3.0, host_full - 4.0));

    // Nobody threw it: hurt all the same, down to 0 and no further.
    let told = strike(&mut app, guard, npc_full * 2.0, None);
    assert_eq!(told.iter().map(|d| d.by).collect::<Vec<_>>(), [None]);
    assert_eq!(health(&mut app, npc), 0.0);
    assert!(strike(&mut app, Entity::PLACEHOLDER, 3.0, None).is_empty(), "someone without a sheet");
}
