//! Bodies that don't walk through each other (feature `controller`; BG-28, BG-431). Two systems move characters: action
//! bodies ([`ActionBody`]: the player, fighters) and [`Mover`]s (townspeople, animals). Neither is in the other's world cast,
//! so each tick the standing ones of each side are listed for the other: [`OtherBodies`] before the action bodies move,
//! [`BlockingBodies`] before the movers do. Whoever walks into the other goes back, at most as far as it came
//! (`sf_controller::block_by`): a body that stands still is never pushed. The movers run after the action bodies in the
//! tick, so what an action body meets is one tick old: 2 cm at a walk.
//!
//! Live switches ([`TUNABLES`]): the blocking, and the slide off an edge of every body of both kinds.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_action_bevy::{ActionBody, ActionSystems, ListOthers, NoClip, OtherBodies, OtherBody, PhysicsHeld};
use sf_controller_bevy::{BlockingBodies, BlockingBody, ControllerSystems, Held, Mover};
use sf_controller::EDGE_SLIDE;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_world::WorldspaceId;
use sf_world_bevy::ActiveWorldspace;

/// The worldspace a [`Mover`] lives in ([`WorldPos`](sf_coords::WorldPos) carries none). One without it is taken to be where
/// the action bodies are, as in a game with a single space.
#[derive(Component, Clone, Debug)]
pub struct BodySpace(pub WorldspaceId);

/// Whether the two kinds of body block each other. Off: both lists stay empty.
pub const BODIES_BLOCK: Def<bool> = def!(bool "move.bodies_block.enabled" = true)
    .help("The player and fighters don't walk through townspeople and animals, nor they through them; off: they pass through each other")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This module's tunables (the game's catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&BODIES_BLOCK, &EDGE_SLIDE];

fn on(tunables: Option<&Tunables>, def: &Def<bool>) -> bool {
    tunables.and_then(|t| t.id_of(def).ok().map(|id| t.read(id))).unwrap_or(def.default_value())
}

pub(crate) fn add(app: &mut App) {
    app.register_tunables(TUNABLES).init_resource::<OtherBodies>()
        .init_resource::<BlockingBodies>()
        .add_systems(FixedUpdate, (list_movers.in_set(ListOthers), tune_edge_slide).before(ActionSystems::Move))
        .add_systems(FixedUpdate, list_action_bodies.after(ActionSystems::Move).before(ControllerSystems::Step));
}

/// The switch onto every body, one spawned later too.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tune_edge_slide(tunables: Option<Res<Tunables>>, mut movers: Query<&mut Mover>, mut bodies: Query<&mut ActionBody>) {
    let slide = on(tunables.as_deref(), &EDGE_SLIDE);
    for mut m in &mut movers {
        if m.params.edge_slide != slide {
            m.params.edge_slide = slide;
        }
    }
    for mut b in &mut bodies {
        if b.params.edge_slide != slide {
            b.params.edge_slide = slide;
        }
    }
}

/// Every mover of the active worldspace who stands on its feet. [`Held`] is dead or knocked down: walked over. A dormant one
/// still stands there.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn list_movers(tunables: Option<Res<Tunables>>, active: Option<Res<ActiveWorldspace>>, movers: Query<(&Mover, Option<&BodySpace>), Without<Held>>, mut out: ResMut<OtherBodies>) {
    let here = active.as_deref().and_then(|a| a.0.as_ref());
    out.0.clear();
    if !on(tunables.as_deref(), &BODIES_BLOCK) {
        return;
    }
    out.0.extend(
        movers.iter().filter(|(_, space)| space.is_none_or(|s| here == Some(&s.0))).map(|(m, _)| OtherBody { position: m.loco.position, radius: m.params.radius }),
    );
}

/// An action body somebody can walk into: no ghost, none a physics layer holds (it lies there).
type Standing = (Without<NoClip>, Without<PhysicsHeld>);

fn list_action_bodies(tunables: Option<Res<Tunables>>, bodies: Query<&ActionBody, Standing>, mut out: ResMut<BlockingBodies>) {
    out.0.clear();
    if !on(tunables.as_deref(), &BODIES_BLOCK) {
        return;
    }
    out.0.extend(bodies.iter().map(|b| BlockingBody { position: b.loco.position, radius: b.params.radius }));
}

#[cfg(test)]
mod tests {
    use bevy_math::Vec3;
    use sf_controller::MoverParams;
    use sf_controller_bevy::Locomotion;
    use sf_coords::WorldPos;
    use sf_tunables::{SetBy, Value};

    use super::*;

    fn at(x: f32) -> WorldPos {
        WorldPos::ORIGIN.offset(Vec3::X * x)
    }

    fn x_of(p: WorldPos) -> f32 {
        WorldPos::ORIGIN.delta_f32(p).x
    }

    fn mover(x: f32) -> Mover {
        Mover::new(at(x), 0.0, MoverParams::default(), WorldPos::ORIGIN)
    }

    #[test]
    fn the_standing_movers_of_this_worldspace_block_action_bodies() {
        let (here, elsewhere) = (WorldspaceId::new("here"), WorldspaceId::new("elsewhere"));
        let mut app = App::new();
        app.insert_resource(ActiveWorldspace(Some(here.clone())));
        add(&mut app);
        app.world_mut().spawn((mover(1.0), BodySpace(here.clone())));
        app.world_mut().spawn((mover(2.0), BodySpace(here), Held));
        app.world_mut().spawn((mover(3.0), BodySpace(elsewhere)));
        app.world_mut().spawn(mover(4.0));
        for _ in 0..2 {
            app.world_mut().run_schedule(FixedUpdate);
        }
        let mut xs: Vec<f32> = app.world().resource::<OtherBodies>().0.iter().map(|b| x_of(b.position)).collect();
        xs.sort_by(f32::total_cmp);
        assert!(xs.len() == 2 && (xs[0] - 1.0).abs() < 1e-5 && (xs[1] - 4.0).abs() < 1e-5, "{xs:?}");
    }

    #[test]
    fn the_switches_empty_both_lists_and_reach_every_body() {
        let mut app = App::new();
        app.init_resource::<Tunables>();
        add(&mut app);
        let set = |app: &mut App, value: bool| {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            for def in [&BODIES_BLOCK, &EDGE_SLIDE] {
                let id = t.id_of(def).expect("registered").untyped();
                t.0.set_by(id, Value::Bool(value), SetBy::Console).expect("a switch");
            }
        };
        let m = app.world_mut().spawn(mover(1.0)).id();
        let b = app.world_mut().spawn(ActionBody::new(Locomotion::new(at(5.0), 0.0), MoverParams::default(), WorldPos::ORIGIN)).id();
        for (value, listed) in [(true, 1), (false, 0), (true, 1)] {
            set(&mut app, value);
            app.world_mut().run_schedule(FixedUpdate);
            let w = app.world();
            assert_eq!((w.resource::<OtherBodies>().0.len(), w.resource::<BlockingBodies>().0.len()), (listed, listed));
            let slides = [w.get::<Mover>(m).unwrap().params.edge_slide, w.get::<ActionBody>(b).unwrap().params.edge_slide];
            assert_eq!(slides, [value; 2]);
        }
    }

    #[test]
    fn standing_action_bodies_block_movers_and_ghosts_and_the_fallen_do_not() {
        let mut app = App::new();
        add(&mut app);
        let body = |x: f32| ActionBody::new(Locomotion::new(at(x), 0.0), MoverParams::default(), WorldPos::ORIGIN);
        app.world_mut().spawn(body(1.0));
        app.world_mut().spawn((body(2.0), NoClip { look: Vec3::X }));
        app.world_mut().spawn((body(3.0), PhysicsHeld));
        app.world_mut().run_schedule(FixedUpdate);
        let list = &app.world().resource::<BlockingBodies>().0;
        assert!(list.len() == 1 && (x_of(list[0].position) - 1.0).abs() < 1e-5, "{list:?}");
    }
}
