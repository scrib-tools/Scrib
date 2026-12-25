//! Action bodies that went down for good (feature `controller`): the dead, and who fell out of the world. What follows is the
//! host's: when a dead one lies, and whether one who fell out dies or is put back.

use bevy_app::App;
use bevy_ecs::entity::EntityHashSet;
use bevy_ecs::prelude::*;
use sf_action_bevy::{ActionBody, AwaitingGround, PhysicsHeld};
use sf_coords::WorldPos;
use sf_physics::PhysicsWorld;
use sf_world_bevy::ActiveWorldspace;

use crate::{CharacterCapsule, Physics};

pub(crate) fn add(app: &mut App) {
    app.add_message::<BodyFellOut>();
}

/// A dead action body that lies ([`lie_down`]): where, and the capsule it had. The host may take its [`ActionBody`] away.
#[derive(Component, Clone, Copy, Debug)]
pub struct CorpseShape {
    pub feet: WorldPos,
    pub radius: f32,
    pub height: f32,
}

/// `body` lies where it is from now on ([`CorpseShape`]) and is in nobody's way: nobody walks into it, and it has no capsule
/// that props and doors meet.
pub fn lie_down(commands: &mut Commands, entity: Entity, body: &ActionBody) {
    let shape = CorpseShape { feet: body.loco.position, radius: body.params.radius, height: body.params.height };
    commands.entity(entity).insert((shape, PhysicsHeld)).remove::<CharacterCapsule>();
}

/// An action body fell below the active world's kill height ([`PhysicsWorld::kill_height`]). Told once per fall. Unlike a mover
/// ([`crate::CharacterFellOut`]), nothing was done about it yet.
#[derive(Message, Clone, Copy, Debug)]
pub struct BodyFellOut {
    pub entity: Entity,
    /// Its feet when it was seen there.
    pub at: WorldPos,
}

/// Bodies that can fall: none waits for its ground, lies or is a physics layer's.
type Falling = (Without<AwaitingGround>, Without<PhysicsHeld>);

/// Tells of each action body that fell out of the world ([`BodyFellOut`]). The host adds it, after the bodies moved and where
/// they stand in the active world: not between a change of worldspace and the arrival of the bodies there.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn report_fallen(
    active: Res<ActiveWorldspace>,
    physics: Res<Physics>,
    bodies: Query<(Entity, &ActionBody), Falling>,
    mut told: Local<EntityHashSet>,
    mut out: MessageWriter<BodyFellOut>,
) {
    let bottom = active.0.as_ref().and_then(|ws| physics.world(ws)).and_then(PhysicsWorld::kill_height);
    let fell = |body: &ActionBody| body.loco.grounded.is_none() && bottom.is_some_and(|b| body.loco.position.to_f64().y < b);
    told.retain(|e| bodies.get(*e).is_ok_and(|(_, body)| fell(body)));
    for (entity, body) in &bodies {
        if fell(body) && told.insert(entity) {
            out.write(BodyFellOut { entity, at: body.loco.position });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy_math::Vec3;
    use bevy_time::{TimePlugin, TimeUpdateStrategy};
    use sf_controller::MoverParams;
    use sf_controller_bevy::{BlockingBodies, Locomotion};
    use sf_coords::WorldTransform;
    use sf_physics::{BodyDesc, CharacterShape, Layer, ShapeRef};
    use sf_world::WorldspaceId;

    use super::*;
    use crate::{CharacterStats, PhysicsPlugin};

    fn at(x: f32, y: f32) -> WorldPos {
        WorldPos::ORIGIN.offset(Vec3::new(x, y, 0.0))
    }

    fn body(x: f32, y: f32) -> ActionBody {
        ActionBody::new(Locomotion::new(at(x, y), 0.0), MoverParams::default(), WorldPos::ORIGIN)
    }

    /// A made-up world with a floor whose bottom is at -1 m.
    fn app() -> App {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::new);
        let ws = WorldspaceId::new("made up");
        let mut app = App::new();
        app.add_plugins((TimePlugin, PhysicsPlugin::default())).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0))).insert_resource(ActiveWorldspace(Some(ws.clone())));
        let floor = BodyDesc::fixed(WorldTransform::from_pos(at(0.0, -0.5)), ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)), Layer::STATIC);
        app.world_mut().resource_mut::<Physics>().insert(&ws, &floor);
        app
    }

    #[test]
    fn a_dead_one_lies_there_and_blocks_nobody() {
        let mut app = app();
        let [stands, dead] = [1.0, 3.0].map(|x| {
            let capsule = CharacterCapsule { feet: at(x, 0.0), lead: Vec3::ZERO, shape: CharacterShape { radius: 0.3, height: 1.8 }, intent: Vec3::ZERO };
            app.world_mut().spawn((body(x, 0.0), capsule)).id()
        });
        let blocking = |app: &mut App| {
            app.update();
            app.update();
            (app.world().resource::<BlockingBodies>().0.len(), app.world().resource::<CharacterStats>().capsules)
        };
        assert_eq!(blocking(&mut app), (2, 2), "alive, both are in the way");
        app.world_mut().run_system_cached_with(|In(e): In<Entity>, mut commands: Commands, bodies: Query<&ActionBody>| lie_down(&mut commands, e, bodies.get(e).unwrap()), dead).unwrap();
        assert_eq!(blocking(&mut app), (1, 1), "dead, only the other one is");
        let lies = app.world().get::<CorpseShape>(dead).expect("it lies there");
        let params = MoverParams::default();
        assert!(lies.feet.delta_f32(at(3.0, 0.0)).length() < 1e-5 && (lies.radius, lies.height) == (params.radius, params.height));
        assert!(app.world().get::<CorpseShape>(stands).is_none());
        // Without its body the host's corpse still is in nobody's way.
        app.world_mut().entity_mut(dead).remove::<ActionBody>();
        assert_eq!(blocking(&mut app), (1, 1));
    }

    fn told(app: &mut App) -> Vec<Entity> {
        app.world_mut().run_system_cached(report_fallen).unwrap();
        app.world_mut().resource_mut::<Messages<BodyFellOut>>().drain().map(|m| m.entity).collect()
    }

    fn put(app: &mut App, e: Entity, y: f32) {
        app.world_mut().get_mut::<ActionBody>(e).unwrap().loco.position = at(30.0, y);
    }

    #[test]
    fn one_that_falls_out_is_told_once_and_one_that_waits_for_its_ground_is_not() {
        let mut app = app();
        let kill = app.world().resource::<Physics>().worlds.iter().find_map(|(_, w)| w.kill_height()).expect("the floor sets it");
        #[expect(clippy::cast_possible_truncation, reason = "a few meters")]
        let kill = kill as f32;
        let falls = app.world_mut().spawn(body(30.0, kill + 0.5)).id();
        let waits = app.world_mut().spawn((body(31.0, kill - 0.5), AwaitingGround)).id();
        app.world_mut().spawn((body(32.0, kill - 0.5), PhysicsHeld));
        assert!(told(&mut app).is_empty(), "still over the bottom");
        put(&mut app, falls, kill - 0.5);
        assert_eq!(told(&mut app), [falls]);
        put(&mut app, falls, kill - 5.0);
        assert!(told(&mut app).is_empty(), "the same fall");
        // Put back by its host, it may fall again.
        put(&mut app, falls, 0.0);
        assert!(told(&mut app).is_empty());
        put(&mut app, falls, kill - 0.5);
        assert_eq!(told(&mut app), [falls], "another fall");
        app.world_mut().entity_mut(waits).remove::<AwaitingGround>();
        assert_eq!(told(&mut app), [waits], "it waits no more");
    }
}
