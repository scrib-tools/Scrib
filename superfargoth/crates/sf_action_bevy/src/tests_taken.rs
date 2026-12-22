//! A body taken out of a warped traversal (a blow, a knockdown) ends beside or on the thing it was
//! crossing, never inside it: the warp moves without collision, so where it is stopped the body may
//! be in the lip or the wall.

use std::time::Duration;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3};
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use sf_action::{ActionClass, ActionState, CharacterId, CharacterParams, Command, Forced, RuleKey};
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;

use crate::tests_mantle::{Course, course, rules_and, vault_course};
use crate::*;

const HIT: &str = r#"[(id: "test.hit", kind: Forced, category: Forced, slots: ["test.hit"])]"#;

/// Up pressed at the face, then nothing.
fn forward_and_up(tick: Res<ActionTick>, mut characters: Query<&mut ActionCharacter>) {
    for mut c in &mut characters {
        let mut cmd = Command::empty(tick.0);
        if tick.0.0 <= 10 {
            cmd.stick = Vec2::Y;
        }
        if tick.0.0 == 10 {
            cmd.buttons.pressed.insert(ActionClass::Up);
        }
        c.command = cmd;
    }
}

#[derive(Clone, Copy, Debug)]
enum Taken {
    /// A reaction takes the body over.
    Hit,
    /// A physics layer holds it a while and gives it back where it was.
    Held,
}

/// How deep the capsule above the step height is in the box at `z` from 2 to `far`, `top` high.
fn depth_in(p: Vec3, top: f32, far: f32) -> f32 {
    let m = MoverParams::default();
    let side = (2.0 - p.z).max(p.z - far);
    let above = p.y + m.step_up + m.radius - top;
    let to_box = if side > 0.0 { side.hypot(above.max(0.0)) } else { side.max(above) };
    (m.radius - to_box).max(0.0)
}

/// Taken `after` ticks into the traversal: whether it was still in it, the feet at the end, the
/// deepest it was in the box from the tick after it was taken, and the longest drawn step.
fn taken(course: Course, top: f32, far: f32, after: u32, how: Taken) -> Option<(Vec3, f32, f32)> {
    let mut app = App::new();
    app.add_plugins((TimePlugin, SfActionPlugin::<Course>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(course)
        .insert_resource(rules_and(HIT))
        .add_systems(FixedUpdate, forward_and_up.in_set(ActionSystems::Command));
    let c = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN.offset(Vec3::Z), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let e = app.world_mut().spawn((c, body, Transform::default())).id();
    let warps = |app: &App| app.world().get::<ActionCharacter>(e).unwrap().output.warp.is_some();
    let feet = |app: &App| WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(e).unwrap().loco.position);
    let drawn = |app: &App| app.world().get::<Transform>(e).unwrap().translation;
    for _ in 0..40 {
        app.update();
        if warps(&app) {
            break;
        }
    }
    assert!(warps(&app), "the traversal began");
    for _ in 0..after {
        app.update();
    }
    if !warps(&app) {
        return None;
    }
    match how {
        Taken::Hit => app.world_mut().get_mut::<ActionCharacter>(e).unwrap().state.forced = Some(Forced { rule: RuleKey::of("test.hit"), side: 0 }),
        Taken::Held => {
            app.world_mut().entity_mut(e).insert(PhysicsHeld);
            app.world_mut().get_mut::<ActionCharacter>(e).unwrap().state.forced = Some(Forced { rule: RuleKey::of("test.hit"), side: 0 });
            for _ in 0..20 {
                app.update();
            }
            app.world_mut().entity_mut(e).remove::<PhysicsHeld>();
        }
    }
    let (mut deepest, mut step) = (0.0_f32, 0.0_f32);
    let mut last = drawn(&app);
    for _ in 0..180 {
        app.update();
        deepest = deepest.max(depth_in(feet(&app), top, far));
        step = step.max((drawn(&app) - last).length());
        last = drawn(&app);
    }
    let body = app.world().get::<ActionBody>(e).unwrap();
    assert!(body.loco.grounded.is_some(), "stands after {after}: {}", feet(&app));
    Some((feet(&app), deepest, step))
}

fn sweep(make: impl Fn() -> Course, top: f32, far: f32, how: Taken) {
    let (mut worst, mut fastest, mut runs) = (0.0_f32, 0.0_f32, 0);
    for after in 0..100 {
        let Some((p, deepest, step)) = taken(make(), top, far, after, how) else { break };
        println!("{how:?} top {top} after {after:2}: ends {p:.2}, deepest {deepest:.3}, drawn step {step:.3}");
        worst = worst.max(deepest);
        fastest = fastest.max(step);
        runs += 1;
        let on_top = (p.y - top).abs() < 0.05 && p.z > 1.99 && p.z < far + 0.01;
        let on_floor = p.y.abs() < 0.05 && depth_in(p, top, far) < 0.02;
        assert!(on_top || on_floor, "after {after}: ends at {p}");
    }
    assert!(runs > 10, "{runs}");
    assert!(worst < 0.02, "inside by {worst}");
    // A fall from 2 m is 6.3 m/s, a little over 0.1 m a tick.
    assert!(fastest < 0.16, "drawn {fastest} m in a tick");
}

#[test]
fn a_blow_in_the_middle_of_a_mantle_leaves_the_body_beside_or_on_the_ledge() {
    for top in [1.0, 2.0] {
        sweep(|| course(top), top, 6.0, Taken::Hit);
    }
}

#[test]
fn a_blow_in_the_middle_of_a_vault_leaves_the_body_beside_or_on_the_wall() {
    sweep(|| vault_course(1.0, 0.4, None), 1.0, 2.4, Taken::Hit);
}

#[test]
fn a_body_given_back_by_a_physics_layer_is_not_left_in_the_ledge() {
    sweep(|| course(1.0), 1.0, 6.0, Taken::Held);
    sweep(|| vault_course(1.0, 0.4, None), 1.0, 2.4, Taken::Held);
}
