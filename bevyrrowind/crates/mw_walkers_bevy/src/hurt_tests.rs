//! `MA15b`: a landed hit ([`HitLanded`], written in `CombatSystems::Apply` as the combat step does)
//! reaches the defender's perception through [`sf_ai_bevy::damage`] with the game's real sight wiring
//! ([`crate::sight::add`] on `sf_physics_bevy::Physics`, the `AI-13` harness): an NPC hit from
//! behind by a player it never saw is Alerted toward the player on the hit's tick, the player's
//! feet its last-known position, and its next sight check is forced.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use sf_action::TagId;
use sf_action_bevy::ActionBody;
use sf_ai::{AwarenessBand, PerceptTarget};
use sf_ai_bevy::{AiActor, AiAwareness, AiPerceptClock, AiSightTimer};
use sf_combat::{Dealt, GuardResult, Side, Tier};
use sf_combat_bevy::{CombatSystems, HitLanded};
use sf_controller::Locomotion;
use sf_controller_bevy::{MoveIntent, Mover, MoverParams};
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::ActorKey;
use sf_physics::{BodyDesc, Layer, PhysicsParams, PhysicsWorlds, ShapeRef};
use sf_physics_bevy::Physics;

use super::ActorSpace;
use super::drive_tests::{app_with, home, nav_ws};

const PLAYER: PerceptTarget = PerceptTarget::Player(HOST_KEY);
const KEY: u128 = 2;
/// The player stands this far behind the NPC (it faces +Z), meters.
const BEHIND_M: f32 = 1.5;

/// The hit the combat step lands on the next fixed tick, if any.
#[derive(Resource, Default)]
struct NextHit(Option<HitLanded>);

/// Stands in for the combat step: writes [`NextHit`] in `CombatSystems::Apply`.
fn land(mut next: ResMut<NextHit>, mut out: MessageWriter<HitLanded>) {
    if let Some(hit) = next.0.take() {
        out.write(hit);
    }
}

/// The drive harness with the game's sight on a physics floor and the hit bridge's message.
fn app() -> App {
    app_with(|app| {
        let ws = nav_ws();
        let mut physics = Physics { worlds: PhysicsWorlds::default(), params: PhysicsParams::default(), terrain: None };
        let at = WorldTransform { pos: home().offset(Vec3::new(0.0, -0.5, 0.0)), ..WorldTransform::IDENTITY };
        physics.insert(&ws, &BodyDesc::fixed(at, ShapeRef::Box(Vec3::new(30.0, 0.5, 30.0)), Layer::STATIC));
        physics.worlds.set_active(Some(ws));
        physics.worlds.active_world_mut().expect("active world").refresh_queries();
        app.insert_resource(physics)
            .add_message::<HitLanded>()
            .init_resource::<NextHit>()
            .add_systems(FixedUpdate, land.in_set(CombatSystems::Apply));
        crate::sight::add::<Physics>(app);
    })
}

/// A placed NPC with the game's observer, at home facing +Z.
fn npc(app: &mut App) -> Entity {
    let params = MoverParams::default();
    app.world_mut()
        .spawn((
            Mover::new(home(), 0.0, params, WorldPos::ORIGIN),
            MoveIntent::default(),
            ActorSpace(nav_ws()),
            AiActor(ActorKey(KEY)),
            crate::sight::observer(params.height),
        ))
        .id()
}

fn hit(attacker: Entity, defender: Entity, point: WorldPos) -> HitLanded {
    HitLanded {
        attacker,
        defender,
        hit: 0,
        point,
        kind: TagId::of("slash"),
        tier: Tier::Small,
        side: Side::Back,
        guard: GuardResult::Unguarded,
        feel: sf_combat::feel::MEDIUM,
        credit: Some(attacker),
        damage: Dealt::default(),
        buildup: Dealt::default(),
        push: 0.0,
        note: None,
        token: None,
        raw: 0.0,
        absorbed: 0.0,
    }
}

#[test]
fn an_npc_hit_from_behind_is_alerted_toward_its_attacker_on_the_hits_tick() {
    let mut app = app();
    let e = npc(&mut app);
    let feet = home().offset(Vec3::new(0.0, 0.0, -BEHIND_M));
    let body = ActionBody::new(Locomotion::new(feet, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let player = app.world_mut().spawn((PlayerBody, body)).id();
    for _ in 0..60 {
        app.update();
    }
    let meter = |app: &App| app.world().get::<AiAwareness>(e).expect("observer brings its meter").0.clone();
    assert_eq!(meter(&app).band(PLAYER), AwarenessBand::Unaware, "behind it: never seen");

    app.world_mut().resource_mut::<NextHit>().0 = Some(hit(player, e, home().offset(Vec3::new(0.0, 1.2, -0.5))));
    let before = app.world().resource::<AiPerceptClock>().tick;
    app.update();
    let tick = app.world().resource::<AiPerceptClock>().tick;
    assert_eq!(tick, before + 1, "one fixed tick per update");
    let m = meter(&app);
    let a = m.get(PLAYER).expect("the attacker is known on the hit's tick");
    assert_eq!(a.band, AwarenessBand::Alerted);
    assert_eq!(a.last_contact, Some(tick));
    assert_eq!(a.last_seen.pos, feet, "the attacker's feet, not the hit point");
    assert!(app.world().get::<AiSightTimer>(e).unwrap().0.is_forced(), "its next sight check is forced");
}

#[test]
fn a_hit_on_a_defender_without_perception_changes_nothing() {
    let mut app = app();
    let e = npc(&mut app);
    let dummy = app.world_mut().spawn_empty().id();
    app.update();
    app.world_mut().resource_mut::<NextHit>().0 = Some(hit(e, dummy, home()));
    app.update();
    assert!(app.world().get::<AiAwareness>(e).unwrap().0.entries().is_empty(), "the attacker learns nothing");
}
