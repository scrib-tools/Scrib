//! Far emitters in turns (`FarRate`): how many are worked out per frame, and that none loses time.

use std::time::Duration;

use mw_nif::anim::Timing;
use mw_nif::glam::{Affine3A, Vec3 as NifVec3, Vec4 as NifVec4};
use mw_nif::particles::{EmitFrom, Particle, ParticleSystem, Simulation};
use sf_tunables_bevy::{SetBy, Tunables};

use super::*;

const FRAME: Duration = Duration::from_millis(10);

fn system(local_space: bool) -> ParticleSystem {
    ParticleSystem {
        node: 0,
        emitter: 0,
        emitter_transform: Affine3A::IDENTITY,
        emit_from: EmitFrom::Box,
        targets: Vec::new(),
        animated_emitter: false,
        material: 0,
        timing: Timing { stop: 1.0, ..Timing::default() },
        auto_play: true,
        random_start: false,
        local_space,
        max_particles: 1,
        birth_rate: 0.0,
        emit_start: 0.0,
        emit_stop: 0.0,
        lifespan: 1000.0,
        lifespan_variation: 0.0,
        speed: 1.0,
        speed_variation: 0.0,
        declination: 0.0,
        declination_variation: 0.0,
        planar_angle: 0.0,
        planar_angle_variation: 0.0,
        emitter_box: NifVec3::ZERO,
        initial_color: NifVec4::ONE,
        initial_size: 0.2,
        modifiers: Vec::new(),
    }
}

/// `at` metres from the camera, one emitter each, with one particle of age 0 that lives through the test.
fn scene(at: &[f32], local_space: bool) -> (App, Vec<Entity>) {
    let mut app = App::new();
    app.init_resource::<Time>().init_resource::<Tunables>().init_resource::<Assets<ShaderBuffer>>();
    add_tunables(&mut app);
    let mut animations = Assets::<NifAnimation>::default();
    let animation = animations.add(NifAnimation { controllers: Vec::new(), particles: vec![system(local_space)], materials: Vec::new() });
    app.insert_resource(animations).init_resource::<ParticleBuffers>();
    app.add_systems(Update, simulate_particles);
    app.world_mut().spawn((Camera3d::default(), GlobalTransform::IDENTITY));
    let parent = app.world_mut().spawn_empty().id();
    let emitters = at
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            let slot = app.world_mut().resource_mut::<ParticleBuffers>().allocate(1);
            let mut simulation = Simulation::new(1);
            simulation.particles.push(Particle {
                position: NifVec3::ZERO,
                velocity: NifVec3::Z,
                age: 0.0,
                lifetime: 1000.0,
                size: 0.2,
                color: NifVec4::ONE,
                angle: 0.0,
            });
            let instance = ParticleInstance {
                animation: animation.clone(),
                system: 0,
                simulation,
                slot,
                written: 0,
                phase: 0.0,
                sort: false,
                last: None,
                turn: u32::try_from(i).unwrap(),
                missed: None,
                range: None,
                live: None,
                actor: false,
                targets: Vec::new(),
            };
            let at = GlobalTransform::from_xyz(x, 0.0, 0.0);
            app.world_mut().spawn((instance, Aabb::default(), ChildOf(parent), at, InheritedVisibility::VISIBLE, Visibility::Inherited)).id()
        })
        .collect();
    (app, emitters)
}

fn set_every(app: &mut App, frames: i64) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.0.id(FAR_EVERY.name()).expect("registered");
    tunables.0.set_by(id, frames.into(), SetBy::Mod).unwrap();
}

/// One frame: how many emitters were worked out in it.
fn frame(app: &mut App, dt: Duration) -> usize {
    app.world_mut().resource_mut::<ParticleBuffers>().written.clear();
    app.world_mut().resource_mut::<Time>().advance_by(dt);
    app.update();
    app.world().resource::<ParticleBuffers>().written.len()
}

fn age(app: &App, emitter: Entity) -> f32 {
    app.world().get::<ParticleInstance>(emitter).unwrap().simulation.particles[0].age
}

#[test]
fn off_every_emitter_moves_every_frame() {
    let (mut app, _) = scene(&[100.0; 40], true);
    for _ in 0..8 {
        assert_eq!(frame(&mut app, FRAME), 40);
    }
}

#[test]
fn far_emitters_take_equal_turns_and_lose_no_time() {
    let mut at = vec![100.0; 40];
    at.push(5.0);
    let (mut app, emitters) = scene(&at, true);
    set_every(&mut app, 4);
    assert_eq!(frame(&mut app, FRAME), 41, "the first frame in view draws all");
    for f in 0..40 {
        assert_eq!(frame(&mut app, FRAME), 11, "frame {f}: a quarter of the far ones and the near one");
    }
    let want = 0.41;
    for &e in &emitters {
        let late = want - age(&app, e);
        assert!((-1e-4..0.0301).contains(&late), "at most three frames behind: {late}");
    }
    assert!((age(&app, emitters[40]) - want).abs() < 1e-4, "the near one is on time");
}

/// At a low frame rate no turn is waited for: a step is never longer than the limit.
#[test]
fn slow_frames_move_all() {
    let (mut app, emitters) = scene(&[100.0; 8], true);
    set_every(&mut app, 8);
    for _ in 0..10 {
        assert_eq!(frame(&mut app, Duration::from_millis(60)), 8);
    }
    assert!((age(&app, emitters[0]) - 0.6).abs() < 1e-4);
}

/// Particles that stay behind in the world while their node moves are carried every frame.
#[test]
fn a_moving_node_is_not_left_waiting() {
    let (mut app, emitters) = scene(&[100.0, 100.0], false);
    set_every(&mut app, 8);
    frame(&mut app, FRAME);
    let mut both = 0;
    for f in 1u8..=16 {
        *app.world_mut().get_mut::<GlobalTransform>(emitters[0]).unwrap() = GlobalTransform::from_xyz(100.0 + 0.1 * f32::from(f), 0.0, 0.0);
        let stepped = frame(&mut app, FRAME);
        assert!(stepped >= 1, "the moving one, every frame");
        both += usize::from(stepped == 2);
    }
    assert_eq!(both, 2, "the still one waits for its turn");
}

/// Hidden and seen again: worked out at once, not on its next turn.
#[test]
fn an_emitter_back_in_view_is_due_at_once() {
    let (mut app, emitters) = scene(&[100.0], true);
    set_every(&mut app, 8);
    frame(&mut app, FRAME);
    for wait in 0..8 {
        *app.world_mut().get_mut::<InheritedVisibility>(emitters[0]).unwrap() = InheritedVisibility::HIDDEN;
        assert_eq!(frame(&mut app, FRAME), 0, "{wait}");
        *app.world_mut().get_mut::<InheritedVisibility>(emitters[0]).unwrap() = InheritedVisibility::VISIBLE;
        assert_eq!(frame(&mut app, FRAME), 1, "{wait}");
    }
}

/// A slow frame after skipped ones: no step is longer than the limit.
#[test]
fn a_slow_frame_after_a_skipped_one_is_capped() {
    let (mut app, emitters) = scene(&[100.0; 8], true);
    set_every(&mut app, 8);
    for _ in 0..4 {
        frame(&mut app, FRAME);
    }
    let before: Vec<f32> = emitters.iter().map(|&e| age(&app, e)).collect();
    assert_eq!(frame(&mut app, Duration::from_millis(100)), 8);
    for (&e, before) in emitters.iter().zip(before) {
        assert!(age(&app, e) - before <= MAX_STEP_S + 1e-5);
    }
}

/// Switched off and on again: the time missed before is not added later.
#[test]
fn switching_off_forgets_the_time_missed() {
    let (mut app, emitters) = scene(&[100.0; 8], true);
    set_every(&mut app, 8);
    for _ in 0..4 {
        frame(&mut app, FRAME);
    }
    set_every(&mut app, 1);
    frame(&mut app, FRAME);
    let before: Vec<f32> = emitters.iter().map(|&e| age(&app, e)).collect();
    set_every(&mut app, 8);
    assert_eq!(frame(&mut app, FRAME), 8, "all are due at once");
    for (&e, before) in emitters.iter().zip(before) {
        assert!((age(&app, e) - before - 0.01).abs() < 1e-5, "one frame's time");
    }
}
