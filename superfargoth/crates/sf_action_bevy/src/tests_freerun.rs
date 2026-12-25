//! Free-run moves with the real mover and probes (parkour.md): under a beam, along a wall.

use std::time::Duration;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3};
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use sf_action::{ActionClass, ActionState, CharacterId, CharacterParams, Command, FREERUN_RULES, RuleKey};
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;

use crate::tests_mantle::{Course, course_boxes, rules_and};
use crate::*;

/// Sprints ahead (+Z) and presses this class on this tick, held for a few.
#[derive(Resource, Clone, Copy)]
struct Press(ActionClass, u32);

fn sprint(tick: Res<ActionTick>, press: Res<Press>, mut characters: Query<&mut ActionCharacter>) {
    for mut c in &mut characters {
        let mut cmd = Command::empty(tick.0);
        cmd.stick = Vec2::Y;
        cmd.buttons.held.insert(ActionClass::Sprint);
        if tick.0.0 == press.1 {
            cmd.buttons.pressed.insert(press.0);
        }
        if (press.1..press.1 + 5).contains(&tick.0.0) {
            cmd.buttons.held.insert(press.0);
        }
        c.command = cmd;
    }
}

/// The feet each tick with the move that played.
fn run(boxes: &[(Vec3, Vec3)], press: Press, freerun: bool, ticks: usize) -> Vec<(Vec3, RuleKey)> {
    let mut app = App::new();
    app.add_plugins((TimePlugin, SfActionPlugin::<Course>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(course_boxes(boxes))
        .insert_resource(rules_and(&FREERUN_RULES))
        .insert_resource(press)
        .add_systems(FixedUpdate, sprint.in_set(ActionSystems::Command));
    let mut params = CharacterParams::default();
    params.freerun.enabled = freerun;
    let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), params);
    let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let e = app.world_mut().spawn((character, body, Transform::default())).id();
    (0..ticks)
        .map(|_| {
            app.update();
            let feet = WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(e).unwrap().loco.position);
            assert!(feet.is_finite() && feet.y > -0.05, "{feet}");
            (feet, app.world().get::<ActionCharacter>(e).unwrap().state.mov)
        })
        .collect()
}

#[test]
fn a_slide_passes_under_a_beam_that_stops_a_standing_body() {
    // A beam 1.2 m up and 3 m deep.
    let beam = [(Vec3::new(-5.0, 1.2, 10.0), Vec3::new(5.0, 4.0, 13.0))];
    let press = Press(ActionClass::Sneak, 75);
    let slid = run(&beam, press, true, 400);
    let slide = RuleKey::of("move.slide");
    let (past, stood) = (slid.last().unwrap().0.z, run(&beam, press, false, 400).last().unwrap().0.z);
    println!("slid to {past}, without the switch {stood}");
    assert!(slid.iter().any(|s| s.1 == slide), "no slide");
    assert!(past > 14.0, "stuck at {past}");
    assert!(stood < 10.5, "a standing body went under: {stood}");
    for (feet, mov) in &slid {
        assert!(*mov == slide || !(10.5..12.5).contains(&feet.z), "stood up under the beam at {feet}");
    }
}

#[test]
fn a_wall_beside_a_running_jump_carries_it_and_the_body_stays_out_of_it() {
    // Face at x = 0.6, along the way.
    let wall = [(Vec3::new(0.6, 0.0, 5.0), Vec3::new(1.6, 6.0, 60.0))];
    let press = Press(ActionClass::Jump, 90);
    let on = run(&wall, press, true, 260);
    let key = RuleKey::of("wall.run");
    let ticks = on.iter().filter(|s| s.1 == key).count();
    println!("{ticks} ticks on the wall, highest {}", on.iter().map(|s| s.0.y).fold(0.0, f32::max));
    assert!(ticks > 40, "{ticks} ticks on the wall");
    let radius = MoverParams::default().radius;
    assert!(on.iter().all(|s| s.0.x <= 0.6 - radius + 0.02), "into the wall");
    assert!(run(&wall, press, false, 260).iter().all(|s| s.1 != key), "a wall run with the switch off");
}
