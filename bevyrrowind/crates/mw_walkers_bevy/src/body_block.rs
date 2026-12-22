//! The bodies the player and the fighters don't walk through (BG-28): everybody a [`Mover`] moves is in no world cast and
//! not in the action mover's step, so each tick their positions go into [`OtherBodies`], which blocks an action body and
//! never moves the other. The movers run after the action bodies in the tick (`walkers::add`), so a position is one tick
//! old: 2 cm at a walk.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_action_bevy::{ActionSystems, OtherBodies, OtherBody};
use sf_controller_bevy::{Held, Mover};
use sf_world_bevy::ActiveWorldspace;

use crate::walkers::ActorSpace;

pub(crate) fn add(app: &mut App) {
    app.init_resource::<OtherBodies>().add_systems(FixedUpdate, gather.before(ActionSystems::Move));
}

/// Everybody of the player's worldspace who stands on their feet ([`WorldPos`](sf_coords::WorldPos) carries no worldspace).
/// [`Held`] is dead or knocked down: walked over. A dormant one still stands there.
#[allow(clippy::needless_pass_by_value)]
fn gather(active: Option<Res<ActiveWorldspace>>, movers: Query<(&Mover, &ActorSpace), Without<Held>>, mut out: ResMut<OtherBodies>) {
    out.0.clear();
    let Some(here) = active.as_deref().and_then(|a| a.0.as_ref()) else { return };
    out.0.extend(movers.iter().filter(|(_, space)| space.0 == *here).map(|(m, _)| OtherBody { position: m.loco.position, radius: m.params.radius }));
}

#[cfg(test)]
mod tests {
    use bevy_math::Vec3;
    use sf_controller::MoverParams;
    use sf_coords::WorldPos;
    use sf_world::WorldspaceId;

    use super::*;

    #[test]
    fn the_standing_people_of_this_worldspace_block() {
        let (here, elsewhere) = (WorldspaceId::new("here"), WorldspaceId::new("elsewhere"));
        let mut app = App::new();
        app.insert_resource(ActiveWorldspace(Some(here.clone())));
        add(&mut app);
        let at = |x: f32| {
            let p = WorldPos::ORIGIN.offset(Vec3::X * x);
            Mover::new(p, 0.0, MoverParams::default(), WorldPos::ORIGIN)
        };
        app.world_mut().spawn((at(1.0), ActorSpace(here.clone())));
        app.world_mut().spawn((at(2.0), ActorSpace(here), Held));
        app.world_mut().spawn((at(3.0), ActorSpace(elsewhere)));
        for _ in 0..2 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        let list = &app.world().resource::<OtherBodies>().0;
        assert_eq!(list.len(), 1, "{list:?}");
        assert!((WorldPos::ORIGIN.delta_f32(list[0].position).x - 1.0).abs() < 1e-5);
    }
}
