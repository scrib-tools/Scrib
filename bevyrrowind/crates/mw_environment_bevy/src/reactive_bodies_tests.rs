//! The host half of the reacting water (RF-5): through the real systems (`swim_bodies`, the floaters, `feed_bodies`) the player in
//! the water, wading or swimming, is in `WaterBodies` every frame, on dry ground it is not, a dropped item is while it falls and
//! floats, and once settled it moves at less than `water.reactive.rest_mps` against the water, which is the rule that makes
//! `sf_water_bevy::reactive::follow` drop it (`foam_field_app_tests.rs` proves that drop with a resting body). A flat lake at y 0
//! over a bed at y -3.5 (`float_tests.rs`).

use bevy_app::App;
use bevy_ecs::prelude::*;
use glam::Vec3;
use mw_game_core::player::PlayerBody;
use sf_action_bevy::ActionBody;
use sf_controller_bevy::{Locomotion, MoverMode, MoverParams, SfControllerPlugin};
use sf_coords::WorldPos;
use sf_physics_bevy::Physics;
use sf_water_bevy::reactive::{WaterBodies, WaterBody, WaterReactiveSettings};
use sf_water_bevy::WaterQuality;

use crate::float::tests::{app, cooked_box, exterior, item, run, wake};

fn world() -> App {
    let mut app = app(&exterior());
    app.add_plugins(SfControllerPlugin::<Physics>::default())
        .init_resource::<WaterQuality>()
        .init_resource::<WaterReactiveSettings>()
        .init_resource::<WaterBodies>();
    crate::swim::add(&mut app, None);
    crate::reactive_bodies::add(&mut app);
    app
}

/// The player's body, feet at (10, `y`, 0), moving at `speed` m/s along X.
fn player(app: &mut App, y: f32, speed: f32) -> Entity {
    let mut body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN.offset(Vec3::new(10.0, y, 0.0)), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    body.loco.motion.velocity = Vec3::new(speed, 0.0, 0.0);
    app.world_mut().spawn((body, PlayerBody)).id()
}

fn listed(app: &App, key: u64) -> Option<WaterBody> {
    app.world().resource::<WaterBodies>().bodies.iter().find(|b| b.key == key).copied()
}

#[test]
fn the_player_in_water_is_listed_every_frame_and_on_dry_ground_it_is_not() {
    for (feet, swims) in [(-0.6, false), (-1.5, true)] {
        let mut app = world();
        let e = player(&mut app, feet, 1.5);
        for frame in 0..30 {
            app.update();
            let bodies = app.world().resource::<WaterBodies>();
            let mine = listed(&app, e.to_bits()).unwrap_or_else(|| panic!("feet {feet}: frame {frame}: not listed"));
            assert!(bodies.focus.is_some() && mine.draft > 0.5 && (mine.velocity.x - 1.5).abs() < 1e-3, "{mine:?}");
        }
        let mode = app.world().get::<ActionBody>(e).unwrap().loco.mode;
        assert_eq!(matches!(mode, MoverMode::Swim { .. }), swims, "feet {feet}: {mode:?}");
    }
    let mut app = world();
    player(&mut app, 0.5, 4.0);
    for _ in 0..5 {
        app.update();
        let bodies = app.world().resource::<WaterBodies>();
        assert!(bodies.focus.is_some() && bodies.bodies.is_empty(), "dry feet: {:?}", bodies.bodies);
    }
}

#[test]
fn a_dropped_item_pushes_while_it_falls_and_floats_and_is_at_rest_once_settled() {
    let mut app = world();
    player(&mut app, 0.5, 0.0);
    let hull = cooked_box(0.6);
    let (crate_e, crate_id) = item(&mut app, 1, "test_crate", &hull, Vec3::new(2.0, 1.5, 0.0));
    let (anvil_e, anvil_id) = item(&mut app, 2, "test_anvil", &cooked_box(0.3), Vec3::new(-2.0, 0.6, 0.0));
    wake(&mut app, crate_id);
    wake(&mut app, anvil_id);
    let (mut fell, mut sank) = (false, false);
    for _ in 0..180 {
        app.update();
        fell |= listed(&app, crate_e.to_bits()).is_some_and(|b| b.velocity.y < -0.5 && b.draft > 0.0);
        sank |= listed(&app, anvil_e.to_bits()).is_some_and(|b| b.velocity.y < -0.5);
    }
    assert!(fell && sank, "falling in: crate {fell}, anvil {sank}");
    run(&mut app, 15.0);
    let rest = app.world().resource::<WaterReactiveSettings>().rest_mps;
    let c = listed(&app, crate_e.to_bits()).expect("a floating crate is still listed");
    eprintln!("settled crate: draft {:.3} m, velocity {:?}, half {:?}, rest_mps {rest}", c.draft, c.velocity, c.half);
    assert!(c.velocity.length() <= rest && c.draft > 0.05, "the crate does not rest: {c:?}");
    // Under the lake's bed-side 3 m the anvil lies deeper than a ripple reaches: left out.
    assert!(listed(&app, anvil_e.to_bits()).is_none(), "the sunken anvil is listed");
}
