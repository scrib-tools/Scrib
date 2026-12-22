//! A long life of fights: every round a new foe closes in and lands a blow, then dies and is taken away, or is taken
//! away in the middle of the fight (its cell unloads); every fourth round its blow kills the player, who is brought
//! back. After the warm-up nothing may be held more of than before (`sf_diag_bevy::Levels`).
//!
//! Stood in for: the foe's death and the player's return (their health is set; the player's own death is the real
//! one, through the lethal blow and the death cycle), and what feeds the physics world its capsules from an action
//! body. The ground is the harness's.

use sf_combat_bevy::npc::TokenLedger;
use sf_physics::CharacterShape;
use sf_death_bevy::{DeathCycle, PlayerDeath};
use sf_diag_bevy::Levels;
use sf_physics_bevy::{CharacterCapsule, PhysicsPlugin};

use super::*;
use crate::dummy::LethalNextHit;

const ROUNDS: u32 = 40;

type Bodies<'w, 's> = Query<'w, 's, (Entity, &'static ActionBody)>;

/// The stand-in for the host's capsule feed.
fn capsules(bodies: Bodies, mut commands: Commands) {
    for (e, body) in &bodies {
        let shape = CharacterShape { radius: body.params.radius, height: body.params.height };
        commands.entity(e).insert(CharacterCapsule { feet: body.loco.position, lead: Vec3::ZERO, shape, intent: Vec3::ZERO });
    }
}

fn set_health(app: &mut App, who: Entity, share: f32) {
    let mut c = app.world_mut().get_mut::<Combatant>(who).expect("a fighter");
    let health = &mut c.fighter.vitals.health;
    health.cur = health.max * share;
}

fn foe(s: &mut Spar, index: u32, root: Entity) -> Entity {
    let feet = s.app.world().get::<ActionBody>(s.player).unwrap().loco.position;
    let at = (feet.offset(Vec3::Z * 1.2), std::f32::consts::PI);
    let foe = dummy::spawn_kind(&mut s.app.world_mut().commands(), index, DummyKind::Sparring, at, root);
    s.app.world_mut().flush();
    foe
}

#[test]
fn a_long_life_of_fights_holds_nothing_back() {
    let mut s = Spar::new(1.2, 0.0, ViewChoice::ThirdPerson, false);
    // The harness's app is finished: no plugin joins it, its systems still can.
    Plugin::build(&PhysicsPlugin::default(), &mut s.app);
    let ring = WorldspaceId::new("ring");
    let mut physics = s.app.world_mut().resource_mut::<Physics>();
    let params = physics.params.clone();
    physics.worlds.get_or_create(&ring, WorldPos::ORIGIN, &params);
    s.app.insert_resource(ActiveWorldspace(Some(ring)));
    s.app.add_systems(FixedUpdate, capsules);
    s.app.world_mut().entity_mut(s.player).insert(DeathCycle);
    let first = s.dummy;
    let root = s.app.world().get::<ChildOf>(first).unwrap().parent();
    s.app.world_mut().despawn(first);
    let mut levels = Levels::default()
        .name::<ActionBody>()
        .name::<Combatant>()
        .name::<Sparring>()
        .hold("bodies", |w| w.resource::<Physics>().worlds.body_count())
        .hold("token pools", |w| w.resource::<TokenLedger>().book.pools.len())
        .hold("token holders", |w| w.resource::<TokenLedger>().book.pools.values().map(|p| p.holders.len()).sum())
        .hold("token cooldowns", |w| w.resource::<TokenLedger>().book.cooldowns.len())
        .hold("token queue", |w| w.resource::<TokenLedger>().requests.len() + w.resource::<TokenLedger>().releases.len())
        .hold("swept blades", |w| w.resource::<CombatData>().trails.len());
    let mut deaths = 0;
    for i in 0..ROUNDS {
        *s.app.world_mut().resource_mut::<Log>() = Log::default();
        s.dummy = foe(&mut s, i + 1, root);
        let lethal = i % 4 == 3;
        s.app.world_mut().resource_mut::<LethalNextHit>().armed = lethal;
        s.until_hit(ticks(8.0));
        s.frames(10);
        assert_eq!(s.app.world().resource::<Physics>().worlds.body_count(), 2, "round {i}: the player and the foe");
        assert_eq!(s.app.world().resource::<PlayerDeath>().is_dead(), lethal, "round {i}");
        if i % 2 == 0 {
            // It dies where it stands, and lies there for a moment.
            let foe = s.dummy;
            set_health(&mut s.app, foe, 0.0);
            s.frames(30);
        }
        s.app.world_mut().despawn(s.dummy);
        if lethal {
            deaths += 1;
            s.frames(30);
        }
        let player = s.player;
        set_health(&mut s.app, player, 1.0);
        s.frames(ticks(2.0) as usize);
        assert!(!s.app.world().resource::<PlayerDeath>().is_dead(), "round {i}: the player is back");
        levels.sample(s.app.world_mut());
    }
    assert_eq!(deaths, ROUNDS / 4);
    println!("{}", levels.summary());
    assert_eq!(levels.grown(), [""; 0]);
}
