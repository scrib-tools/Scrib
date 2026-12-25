//! Headless stage tests: avoidance + mover + write-back in a real `App`.
#![allow(clippy::many_single_char_names)]

use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use sf_controller::{GroundHit, GroundProbe, ProbeQuery, SurfaceId};
use sf_coords::WorldPos;

use crate::{
    AvoidObstacle, Avoider, ControllerSettings, ControllerStats, Dormant, Held, MoveIntent, Mover,
    MoverParams, SfControllerPlugin,
};

/// Flat ground at y = 0 (rays and sweeps down only; nothing else to hit).
#[derive(Resource)]
struct Flat;

impl GroundProbe for Flat {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out.iter_mut()) {
            let origin = WorldPos::ORIGIN.delta_f32(q.origin);
            let bottom = origin.y - q.half_height - q.radius;
            *o = (q.dir.y < -1e-6)
                .then(|| bottom / -q.dir.y)
                .filter(|t| (0.0..=q.max).contains(t))
                .map(|t| GroundHit::new(
                    q.origin.offset(q.dir * t - Vec3::Y * (q.half_height + q.radius)),
                    Vec3::Y,
                    t,
                    SurfaceId::default(),
                ));
        }
    }
}

/// Frames of 1/60 s on a 1/60 s tick: one tick per update (the stage runs in `FixedUpdate`).
fn app() -> App {
    let frame = Duration::from_secs_f64(1.0 / 60.0);
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .add_plugins(SfControllerPlugin::<Flat>::default())
        .insert_resource(Flat);
    app
}

fn walker(app: &mut App, x: f32, velocity: Vec3) -> Entity {
    let pos = WorldPos::ORIGIN.offset(Vec3::new(x, 0.0, 0.0));
    let mut intent = sf_controller::LocomotionIntent::IDLE;
    intent.desired_velocity = velocity;
    app.world_mut()
        .spawn((
            Mover::new(pos, 0.0, MoverParams::default(), WorldPos::ORIGIN),
            MoveIntent(intent),
            Avoider {
                max_speed: 2.0,
                ..Avoider::default()
            },
            Transform::default(),
        ))
        .id()
}

fn gap(app: &mut App, a: Entity, b: Entity) -> f32 {
    let w = app.world_mut();
    let pa = w.get::<Mover>(a).unwrap().loco.position;
    let pb = w.get::<Mover>(b).unwrap().loco.position;
    let d = pa.delta_f32(pb);
    Vec3::new(d.x, 0.0, d.z).length()
}

#[test]
fn head_on_walkers_pass_and_transforms_follow() {
    let mut app = app();
    let a = walker(&mut app, -4.0, Vec3::X * 1.2);
    let b = walker(&mut app, 4.0, -Vec3::X * 1.2);
    let mut closest = f32::MAX;
    for _ in 0..600 {
        app.update();
        closest = closest.min(gap(&mut app, a, b));
    }
    let r = MoverParams::default().radius;
    assert!(
        closest >= 2.0 * r - 0.02,
        "walkers overlapped: closest {closest} m vs {} m",
        2.0 * r
    );
    let w = app.world_mut();
    let (m, t) = (
        w.get::<Mover>(a).unwrap().clone(),
        *w.get::<Transform>(a).unwrap(),
    );
    assert!(m.loco.grounded.is_some());
    assert!(
        m.loco.position.delta_f32(WorldPos::ORIGIN).x < -3.0,
        "a walked past b"
    );
    // Drawn: the interpolated root (one tick per frame: overstep 0, the tick's start).
    assert!(
        (t.translation - WorldPos::ORIGIN.delta_f32(m.drawn().position)).length() < 1e-5,
        "transform written"
    );
    assert_eq!(m.drawn(), m.poses().0.lerp(m.poses().1, 0.0));
    let stats = w.resource::<ControllerStats>();
    assert_eq!((stats.movers, stats.reactive), (2, 2));
    let _ = w.resource::<Time>();
    // The measured velocity is the displacement over time (steady walk).
    let p0 = m.loco.position;
    app.update();
    let w = app.world_mut();
    let dt = w.resource::<Time>().delta_secs();
    let m = w.get::<Mover>(a).unwrap();
    let d = p0.delta_f32(m.loco.position) / dt;
    let travelled = Vec3::new(d.x, 0.0, d.z).length();
    assert!(
        travelled > 1.0 && (m.measured.length() - travelled).abs() < 0.05,
        "measured {} vs travelled {travelled}",
        m.measured
    );
}

#[test]
fn walkers_avoid_a_standing_obstacle_that_never_moves() {
    let mut app = app();
    let a = walker(&mut app, -4.0, Vec3::X * 1.2);
    let cam = app
        .world_mut()
        .spawn(AvoidObstacle {
            position: WorldPos::ORIGIN,
            velocity: Vec3::ZERO,
            radius: 0.4,
        })
        .id();
    let mut closest = f32::MAX;
    for _ in 0..600 {
        app.update();
        let p = app.world_mut().get::<Mover>(a).unwrap().loco.position;
        let d = WorldPos::ORIGIN.delta_f32(p);
        closest = closest.min(Vec3::new(d.x, 0.0, d.z).length());
    }
    assert!(
        closest >= 0.4 + MoverParams::default().radius - 0.02,
        "walked through the camera: {closest} m"
    );
    assert_eq!(
        app.world_mut().get::<AvoidObstacle>(cam).unwrap().position,
        WorldPos::ORIGIN
    );
}

#[test]
fn feed_values_are_in_the_character_frame() {
    // Facing +X (yaw 90°) and walking +X: forward in the graph's frame; then
    // strafing toward +Z, which is its right (forward × up).
    let mut m = Mover::new(
        WorldPos::ORIGIN,
        std::f32::consts::FRAC_PI_2,
        MoverParams::default(),
        WorldPos::ORIGIN,
    );
    let settings = ControllerSettings::default();
    let frame = m.loco.frame();
    let last = crate::FeedGait::default();
    m.measured = frame.dir_to_local(Vec3::X * 1.5);
    let v = crate::FeedValues::of(&m, &settings, last);
    assert!(v.moving && (v.speed - 1.5).abs() < 1e-5);
    assert!(
        (v.direction - bevy_math::Vec2::Y).length() < 1e-5,
        "{:?}",
        v.direction
    );
    m.measured = frame.dir_to_local(Vec3::Z);
    let v = crate::FeedValues::of(&m, &settings, last);
    assert!(
        (v.direction - bevy_math::Vec2::X).length() < 1e-5,
        "right: {:?}",
        v.direction
    );
    m.measured = Vec3::ZERO;
    assert!(!crate::FeedValues::of(&m, &settings, last).moving);
}

/// The graph gets the distance actually travelled: a walker pushing into a
/// wall (intent 1.5 m/s, no progress) is told it stands still, and the
/// moving / running flags switch with hysteresis on the measured speed.
#[test]
fn feed_uses_measured_speed_with_hysteresis() {
    let mut m = Mover::new(
        WorldPos::ORIGIN,
        0.0,
        MoverParams::default(),
        WorldPos::ORIGIN,
    );
    m.loco.motion.velocity = Vec3::Z * 1.5;
    let settings = ControllerSettings {
        moving_speed: 0.5,
        idle_speed: 0.25,
        run_speed: 2.9,
        run_exit: 2.6,
        ..ControllerSettings::default()
    };
    let feed = |m: &mut Mover, speed: f32| {
        m.measured = Vec3::Z * speed;
        let v = crate::FeedValues::of(m, &settings, m.gait);
        m.gait = v.gait();
        (v.moving, v.running)
    };
    assert_eq!(
        feed(&mut m, 0.0),
        (false, false),
        "intent alone moves nothing"
    );
    assert_eq!(feed(&mut m, 0.4), (false, false));
    assert_eq!(feed(&mut m, 0.6), (true, false));
    assert_eq!(feed(&mut m, 0.3), (true, false), "hysteresis keeps walking");
    assert_eq!(feed(&mut m, 2.8), (true, false));
    assert_eq!(feed(&mut m, 3.0), (true, true));
    assert_eq!(feed(&mut m, 2.7), (true, true), "hysteresis keeps running");
    assert_eq!(feed(&mut m, 2.5), (true, false));
    assert_eq!(feed(&mut m, 0.2), (false, false));
}

/// AN-2: a walker braking into a path's end hands the graph to idle once,
/// soon, and doesn't hold the walk loop at its rate floor through a creep
/// (the old exponential approach kept `moving` on the hysteresis edge at
/// 0.25 m/s for 1.5 s, the loop at half rate with shrunken strides).
#[test]
fn stopping_walkers_hand_over_to_idle_promptly() {
    let settings = ControllerSettings {
        moving_speed: 0.5,
        idle_speed: 0.25,
        stop_speed: 0.45,
        ..ControllerSettings::default()
    };
    let cruise = 1.5;
    let dt = 1.0 / 60.0;
    let node = sf_controller::PathNode::at(WorldPos::ORIGIN.offset(Vec3::Z * 12.0));
    let mut path = sf_controller::PathFollower::new(vec![node], sf_controller::PathMode::Once, cruise);
    let mut m = Mover::new(WorldPos::ORIGIN, 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let springs = m.params.springs;
    let (mut braking, mut idle_at, mut switches, mut slow_walk) = (None, None, 0, 0.0);
    for frame in 0..600u16 {
        let t = f32::from(frame) * dt;
        let intent = path.update(m.loco.position, dt).intent;
        m.applied = intent;
        let (v_goal, yaw_goal) = m.loco.motion.goals(&intent);
        let d = m.loco.motion.advance(v_goal, yaw_goal, intent.gait, &springs, dt);
        m.loco.position = m.loco.position.offset(d);
        m.measured = m.loco.motion.velocity;
        let v = crate::FeedValues::of(&m, &settings, m.gait);
        switches += usize::from(v.moving != m.gait.moving);
        m.gait = v.gait();
        if t > 3.0 && braking.is_none() && v.speed < 0.98 * cruise {
            braking = Some(t);
        }
        if let Some(t0) = braking {
            if idle_at.is_none() && !v.moving {
                idle_at = Some(t - t0);
            }
            // The walk loop below half its cruise speed: SpeedMatch's rate floor.
            if v.moving && v.speed < 0.5 * cruise {
                slow_walk += dt;
            }
        }
    }
    let idle_at = idle_at.expect("never went idle");
    assert_eq!(switches, 2, "moving flickered");
    assert!(idle_at < 0.75, "idle {idle_at:.2} s after braking began");
    assert!(slow_walk < 0.3, "walk loop below half speed for {slow_walk:.2} s");
}

/// Processing range: a dormant mover never moves (whatever its intent) and
/// stands still; removing [`Dormant`] resumes it from where it stood.
#[test]
fn dormant_movers_never_move_and_resume_when_woken() {
    let mut app = app();
    let a = walker(&mut app, 0.0, Vec3::X * 1.2);
    for _ in 0..120 {
        app.update();
    }
    app.world_mut().entity_mut(a).insert(Dormant);
    app.update();
    let pos_of = |app: &App| app.world().get::<Mover>(a).unwrap().loco.position;
    let parked = pos_of(&app);
    assert!(
        parked.delta_f32(WorldPos::ORIGIN).length() > 0.3,
        "walked before sleeping"
    );
    for _ in 0..120 {
        app.update();
        assert_eq!(pos_of(&app), parked, "a dormant mover moved");
    }
    let m = app.world().get::<Mover>(a).unwrap();
    assert_eq!(m.loco.motion.velocity, Vec3::ZERO);
    assert_eq!(app.world().resource::<ControllerStats>().movers, 0);
    app.world_mut().entity_mut(a).remove::<Dormant>();
    for _ in 0..120 {
        app.update();
    }
    assert!(
        parked.delta_f32(pos_of(&app)).length() > 0.3,
        "woken mover resumed walking"
    );
}

/// [`Held`]: an outside owner parks the mover (it brings [`Dormant`]): no
/// step, zero motion and no ground samples in the feed; removing both
/// resumes it.
#[test]
fn held_movers_are_dormant_and_unfed_until_released() {
    use sf_anim_bevy::{AnimLod, AnimTier, Animator};

    let mut app = app();
    app.add_plugins(sf_anim_bevy::SfAnimPlugin);
    let e = walker(&mut app, 0.0, Vec3::Z * 1.4);
    let anim = app
        .world_mut()
        .spawn((Animator::new(walk_asset()), AnimLod::forced(AnimTier::A0)))
        .id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(anim);
    for _ in 0..30 {
        app.update();
    }
    app.world_mut().entity_mut(e).insert(Held);
    app.update();
    assert!(app.world().get::<Dormant>(e).is_some(), "Held brings Dormant");
    let pos_of = |app: &App| app.world().get::<Mover>(e).unwrap().loco.position;
    let parked = pos_of(&app);
    for _ in 0..30 {
        app.update();
        assert_eq!(pos_of(&app), parked, "a held mover moved");
        let a = app.world().get::<Animator>(anim).unwrap();
        assert_eq!(a.drive.velocity, Vec3::ZERO, "a held mover fed motion");
        assert!(a.drive.ground.iter().all(Option::is_none), "a held mover fed ground samples");
    }
    app.world_mut().entity_mut(e).remove::<(Held, Dormant)>();
    for _ in 0..60 {
        app.update();
    }
    assert!(parked.delta_f32(pos_of(&app)).length() > 0.3, "released mover resumed walking");
}

/// The synthetic biped walk of `sf_anim`'s fixtures as a one-clip graph.
fn walk_asset() -> std::sync::Arc<sf_anim_bevy::AnimAsset> {
    walk_asset_with("")
}

/// [`walk_asset`] with `params` (RON list items) declared.
fn walk_asset_with(params: &str) -> std::sync::Arc<sf_anim_bevy::AnimAsset> {
    use std::sync::Arc;

    use sf_anim::fixtures::{biped, gait};
    use sf_anim::{ClipRules, CookSettings, Looping, cook_clip};

    struct Walk(sf_anim::Clip);
    impl sf_anim_graph::CompileSource for Walk {
        fn clip(&mut self, reference: &str) -> Result<(sf_bake::ProductKey, sf_anim::Clip), String> {
            Ok((sf_bake::ProductKey::new("anim.cook", reference), self.0.clone()))
        }
        fn subgraph(&mut self, _: &str) -> Result<sf_anim_graph::asset::GraphAsset, String> {
            Err("none".into())
        }
    }
    let skeleton = biped();
    let src = gait(&skeleton, "walk", 1.0, 1.4, 0.5, 0.6, &[("thigh_l", "foot_l", 0.0), ("thigh_r", "foot_r", 0.5)]);
    let rules = ClipRules { looping: Looping::Whole, ..ClipRules::default() };
    let clip = cook_clip(&skeleton, &src, &rules, &CookSettings::default()).unwrap();
    let ron = format!(r#"(params: [{params}], nodes: {{"walk": Clip(clip: "walk")}}, layers: [(node: "walk")])"#);
    let graph = sf_anim_graph::compile_str("walk", &ron, &skeleton, &mut Walk(clip.clone())).unwrap();
    let clips = graph.clips.iter().map(|_| Arc::new(clip.clone())).collect();
    Arc::new(sf_anim_bevy::AnimAsset::new(Arc::new(skeleton), Arc::new(graph), clips).unwrap())
}

/// What the graph got at each of its updates: the walker's drawn position then and
/// `drive.moved`; `.1` holds this frame's until Evaluate shows whether it was consumed.
#[derive(Resource, Default)]
struct Fed(Vec<(WorldPos, Vec3)>, Option<(WorldPos, Vec3)>);

/// AN-1: an A2 animator updates every other frame, and each update must get
/// the motion of every frame since the last one (its foot locks undo exactly
/// that), not just the last frame's: else planted feet slide at half the
/// body's speed on every walker far enough away for A2.
#[test]
fn a2_updates_get_all_the_motion_since_their_last_update() {
    use bevy_app::PostUpdate;
    use sf_anim_bevy::{AnimLod, AnimSystems, AnimTier, Animator};

    let mut app = app();
    app.add_plugins(sf_anim_bevy::SfAnimPlugin).init_resource::<Fed>().add_systems(
        PostUpdate,
        (
            (|movers: Query<&Mover>, animators: Query<&Animator>, mut fed: ResMut<Fed>| {
                let m = movers.single().unwrap();
                let a = animators.get(m.animator.unwrap()).unwrap();
                fed.1 = Some((m.drawn().position, a.drive.moved.translation));
            })
            .after(AnimSystems::Probe)
            .before(AnimSystems::Evaluate),
            // Evaluate resets what an update consumed.
            (|animators: Query<&Animator>, mut fed: ResMut<Fed>| {
                let consumed = animators.single().unwrap().drive.moved.translation == Vec3::ZERO;
                if let Some(f) = fed.1.take().filter(|f| consumed && f.1 != Vec3::ZERO) {
                    fed.0.push(f);
                }
            })
            .after(AnimSystems::Evaluate),
        ),
    );
    let e = walker(&mut app, 0.0, Vec3::Z * 1.4);
    let anim = app.world_mut().spawn((Animator::new(walk_asset()), AnimLod::forced(AnimTier::A2))).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(anim);
    for _ in 0..30 {
        app.update();
    }
    app.world_mut().resource_mut::<Fed>().0.clear();
    for _ in 0..60 {
        app.update();
    }
    let fed = &app.world().resource::<Fed>().0;
    assert!(fed.len() >= 29, "A2: every other frame ({})", fed.len());
    let travelled = fed[0].0.delta_f32(fed[fed.len() - 1].0).length();
    let told: f32 = fed[1..].iter().map(|f| f.1.length()).sum();
    assert!(travelled > 1.0, "walking: {travelled} m");
    assert!((told - travelled).abs() < 0.01 * travelled, "the graph was told {told:.3} m of {travelled:.3} m");
}

// --- NV7a: the fixed tick ---------------------------------------------------------------

/// A walker's path follower, driven in `ControllerSystems::Drive` like the hosts'.
#[derive(Component)]
struct Follow(sf_controller::PathFollower);

/// Every tick's end state of the walker, and every frame's drawn-root checks.
#[derive(Resource, Default)]
struct TickLog {
    ticks: Vec<(WorldPos, f32)>,
    frames: usize,
    /// Largest distance of the drawn root off the segment between the two tick poses, m.
    off_segment: f32,
    /// Lowest drawn root height over the floor, m.
    lowest: f32,
    non_finite: usize,
}

fn follow(time: Res<Time>, mut walkers: Query<(&Mover, &mut Follow, &mut MoveIntent)>) {
    for (m, mut f, mut intent) in &mut walkers {
        intent.0 = f.0.update(m.loco.position, time.delta_secs()).intent;
    }
}

fn log_tick(walkers: Query<&Mover, With<Follow>>, mut log: ResMut<TickLog>) {
    for m in &walkers {
        log.ticks.push((m.loco.position, m.loco.motion.yaw));
    }
}

/// `Update` runs after the fixed loop and the interpolation: the drawn root.
fn check_drawn(walkers: Query<(&Mover, &Transform), With<Follow>>, mut log: ResMut<TickLog>) {
    for (m, t) in &walkers {
        let (prev, curr) = m.poses();
        let drawn = WorldPos::ORIGIN.offset(t.translation);
        let (a, b) = (prev.position.delta_f32(drawn), prev.position.delta_f32(curr.position));
        let s = if b.length_squared() > 0.0 { (a.dot(b) / b.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
        log.off_segment = log.off_segment.max((a - b * s).length());
        log.lowest = log.lowest.min(t.translation.y);
        log.non_finite += usize::from(!t.translation.is_finite() || !t.rotation.is_finite());
        log.frames += 1;
    }
}

/// Runs the walker along a fixed path at `fps` frames per second on the 60 Hz
/// tick until `ticks` ticks ran.
fn walk_ticks(fps: u32, ticks: usize) -> TickLog {
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / f64::from(fps))))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .add_plugins(SfControllerPlugin::<Flat>::default())
        .insert_resource(Flat)
        .insert_resource(TickLog { lowest: f32::MAX, ..TickLog::default() })
        .add_systems(bevy_app::FixedUpdate, follow.in_set(crate::ControllerSystems::Drive))
        .add_systems(bevy_app::FixedUpdate, log_tick.after(crate::ControllerSystems::Step))
        .add_systems(bevy_app::Update, check_drawn);
    let params = MoverParams::default();
    // An L with a stop at the corner: starts, turns, brakes and arrives.
    let nodes = [Vec3::new(0.0, 0.0, 6.0), Vec3::new(5.0, 0.0, 6.0), Vec3::new(5.0, 0.0, 1.0)]
        .iter()
        .enumerate()
        .map(|(i, &p)| sf_controller::PathNode { wait: if i == 1 { 0.5 } else { 0.0 }, ..sf_controller::PathNode::at(WorldPos::ORIGIN.offset(p)) })
        .collect();
    let path = sf_controller::PathFollower::new(nodes, sf_controller::PathMode::Once, 1.4).for_mover(&params);
    app.world_mut().spawn((
        Mover::new(WorldPos::ORIGIN, 0.0, params, WorldPos::ORIGIN),
        MoveIntent::default(),
        Avoider { max_speed: 2.0, ..Avoider::default() },
        Follow(path),
        Transform::default(),
    ));
    let mut frames = 0;
    while app.world().resource::<TickLog>().ticks.len() < ticks {
        app.update();
        frames += 1;
        assert!(frames < 100 * ticks, "the fixed loop never ran");
    }
    app.world_mut().remove_resource::<TickLog>().unwrap()
}

/// `NV7a`: NPC gameplay advances per tick, never per frame. The same ticks at
/// 30 fps (two per frame) and 144 fps (none or one per frame) give the walker
/// bit-identical tick states, and its drawn root always lies between its last
/// two tick poses.
#[test]
fn walker_ticks_are_identical_at_30_and_144_fps() {
    const TICKS: usize = 600;
    let slow = walk_ticks(30, TICKS);
    let fast = walk_ticks(144, TICKS);
    let bits = |(p, yaw): &(WorldPos, f32)| (format!("{p:?}"), yaw.to_bits());
    for (i, (a, b)) in slow.ticks[..TICKS].iter().zip(&fast.ticks[..TICKS]).enumerate() {
        assert_eq!(a, b, "tick {i}: {a:?} at 30 fps vs {b:?} at 144 fps");
        assert_eq!(bits(a), bits(b), "tick {i}: not bit-identical");
    }
    let end = slow.ticks[TICKS - 1].0;
    assert!(WorldPos::ORIGIN.delta_f32(end).length() > 6.0, "walked the path: ended at {end:?}");
    for (fps, log) in [(30, &slow), (144, &fast)] {
        assert_eq!(log.non_finite, 0, "{fps} fps: non-finite drawn root");
        assert!(log.lowest > -1e-3, "{fps} fps: drawn under the floor ({} m)", log.lowest);
        assert!(log.off_segment < 1e-4, "{fps} fps: drawn {} m off its two tick poses", log.off_segment);
        assert!(log.frames > TICKS / 3, "{fps} fps: {} frames", log.frames);
    }
}

/// The humanoid graph's shape for the feed: 50 parameters, the fed ones at their indices there
/// (`move` 0, `moving` 1, `running` 2, `turn` 7, `speed` 42).
fn humanoid_params() -> String {
    (0..50)
        .map(|i| match i {
            0 => r#"(name: "move", kind: Vec2(0.0, 1.0))"#.to_string(),
            1 => r#"(name: "moving", kind: Bool(false))"#.to_string(),
            2 => r#"(name: "running", kind: Bool(false))"#.to_string(),
            7 => r#"(name: "turn", kind: Float(0.0))"#.to_string(),
            42 => r#"(name: "speed", kind: Float(0.0))"#.to_string(),
            i => format!(r#"(name: "accent.weapon.param{i:02}", kind: Float(0.0))"#),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn game_names() -> crate::AnimParamNames {
    crate::AnimParamNames {
        moving: Some("moving".into()),
        direction: Some("move".into()),
        running: Some("running".into()),
        turn: Some("turn".into()),
        speed: Some("speed".into()),
        strafing: None,
        way_gone: Some("way_gone".into()),
        way_left: Some("way_left".into()),
        turn_clips: None,
    }
}

/// Perf pass 2026-12-06: `feed_animators` on a crowd like the Balmora walk's (560 movers, 40 of
/// them awake and probing the ground), its own timer (`ControllerStats::feed_us`).
#[test]
#[ignore = "measurement: feed_animators on 560 movers (40 awake), humanoid-sized graph"]
fn measure_feed_animators_crowd() {
    use sf_anim_bevy::{AnimLod, AnimTier, Animator};

    let mut app = app();
    app.add_plugins(sf_anim_bevy::SfAnimPlugin);
    app.world_mut().resource_mut::<ControllerSettings>().params = game_names();
    let asset = walk_asset_with(&humanoid_params());
    for i in 0..560u16 {
        let e = walker(&mut app, f32::from(i) * 2.0, Vec3::Z * 1.4);
        let anim = app.world_mut().spawn((Animator::new(asset.clone()), AnimLod::forced(AnimTier::A3))).id();
        app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(anim);
        if i >= 40 {
            app.world_mut().entity_mut(e).insert(Dormant);
        }
    }
    for _ in 0..20 {
        app.update();
    }
    let mut runs: Vec<f32> = (0..200)
        .map(|_| {
            app.update();
            app.world().resource::<ControllerStats>().feed_us
        })
        .collect();
    runs.sort_by(f32::total_cmp);
    println!("feed_animators: median {:.1} us, p90 {:.1} us per frame", runs[100], runs[180]);
}

/// BG-263: a walker that stops a few degrees off the facing it is to have is fed no turn (a turn loop of 0.1 s, cut by what
/// it does next), nor is one that sets off; one that stands and turns is. `step_angle` decides.
#[test]
fn a_walker_that_stops_or_sets_off_is_fed_no_turn_in_place() {
    use sf_anim_bevy::{AnimLod, AnimTier, Animator};
    use sf_controller::LocomotionIntent;
    // The largest turn fed while it did not move: as it stopped 15 degrees off, in a turn of 60, as it set off at 90 degrees.
    let fed = |step_deg: f32| {
        let mut app = app();
        app.add_plugins(sf_anim_bevy::SfAnimPlugin);
        {
            let mut s = app.world_mut().resource_mut::<ControllerSettings>();
            s.params = game_names();
            s.turns.step_angle = step_deg.to_radians();
        }
        let e = walker(&mut app, 0.0, Vec3::Z * 1.4);
        let anim = app.world_mut().spawn((Animator::new(walk_asset_with(&humanoid_params())), AnimLod::forced(AnimTier::A0))).id();
        app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(anim);
        let mut run = |velocity: Vec3, facing: Option<f32>| {
            app.world_mut().get_mut::<MoveIntent>(e).unwrap().0 =
                LocomotionIntent { desired_velocity: velocity, desired_facing: facing.map(f32::to_radians), ..LocomotionIntent::IDLE };
            (0..120).fold(0.0f32, |top, _| {
                app.update();
                let a = app.world().get::<Animator>(anim).unwrap();
                let get = |name: &str| a.instance.params.get(a.param(name).unwrap())[0];
                if get("moving") > 0.5 { top } else { top.max(get("turn").abs()) }
            })
        };
        run(Vec3::Z * 1.4, None);
        let stop = run(Vec3::ZERO, Some(15.0));
        let turn = run(Vec3::ZERO, Some(75.0));
        let start = run(Vec3::NEG_X * 1.4, None);
        [stop, turn, start]
    };
    let [stop, turn, start] = fed(20.0);
    assert!(stop < 1e-6 && start < 1e-6, "{stop} {start}");
    assert!(turn > 0.5, "{turn}");
    let [stop, ..] = fed(0.0);
    assert!(stop > 0.1, "every turn steps: {stop}");
}

/// The fed values land on the graph's parameters by name, and a graph without one of the names
/// (a creature graph has no `speed`) takes the others.
#[test]
#[allow(clippy::float_cmp)] // the feed writes exact constants (0, 1)
fn feed_sets_the_named_parameters_of_each_graph() {
    use sf_anim_bevy::{AnimLod, AnimTier, Animator};

    let mut app = app();
    app.add_plugins(sf_anim_bevy::SfAnimPlugin);
    app.world_mut().resource_mut::<ControllerSettings>().params = game_names();
    let humanoid = walk_asset_with(&humanoid_params());
    let creature = walk_asset_with(r#"(name: "turn", kind: Float(0.0)), (name: "moving", kind: Bool(false)), (name: "move", kind: Vec2(0.0, 1.0))"#);
    let mut pairs = Vec::new();
    for (x, asset) in [(0.0, &humanoid), (10.0, &creature), (20.0, &humanoid)] {
        let e = walker(&mut app, x, Vec3::Z * 1.4);
        let anim = app.world_mut().spawn((Animator::new(asset.clone()), AnimLod::forced(AnimTier::A0))).id();
        app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(anim);
        pairs.push((e, anim));
    }
    for _ in 0..60 {
        app.update();
    }
    let check = |app: &App, pairs: &[(Entity, Entity)]| {
        for &(e, anim) in pairs {
            let m = app.world().get::<Mover>(e).unwrap();
            assert!(m.gait.moving);
            let a = app.world().get::<Animator>(anim).unwrap();
            let get = |name: &str| a.param(name).map(|id| a.instance.params.get(id));
            assert_eq!(get("moving"), Some([1.0, 0.0]), "walking");
            let dir = get("move").unwrap();
            assert!((dir[1] - 1.0).abs() < 1e-3 && dir[0].abs() < 1e-3, "forward: {dir:?}");
            assert_eq!(get("running"), a.param("running").map(|_| [0.0, 0.0]));
            if let Some(speed) = get("speed") {
                assert!(speed[0] > 1.0 && speed[0] < 1.5, "walking speed: {speed:?}");
            }
        }
    };
    check(&app, &pairs);
    // Graphs swapped live (a re-baked asset): the feed follows each new graph's indices.
    let (first, second) = (pairs[0].1, pairs[1].1);
    app.world_mut().get_mut::<Animator>(first).unwrap().rebind(creature.clone());
    app.world_mut().get_mut::<Animator>(second).unwrap().rebind(humanoid.clone());
    for (anim, moving) in [(first, "moving"), (second, "moving")] {
        let mut a = app.world_mut().get_mut::<Animator>(anim).unwrap();
        let id = a.param(moving).unwrap();
        a.instance.params.set_bool(id, false);
    }
    for _ in 0..3 {
        app.update();
    }
    check(&app, &pairs);
}

/// A mover leans over its feet only (`AnimDrive::sway`): not in the water, the air, or a fall.
#[test]
#[allow(clippy::float_cmp)] // the feed writes exact constants (0, 1)
fn a_body_off_its_feet_does_not_lean() {
    use sf_anim_bevy::{AnimLod, AnimTier, Animator};
    use sf_controller::MoverMode;

    let mut app = app();
    app.add_plugins(sf_anim_bevy::SfAnimPlugin);
    let e = walker(&mut app, 0.0, Vec3::Z * 1.4);
    let anim = app.world_mut().spawn((Animator::new(walk_asset_with(&humanoid_params())), AnimLod::forced(AnimTier::A0))).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(anim);
    let sway = |app: &mut App, mode: MoverMode, up: f32| {
        let mut m = app.world_mut().get_mut::<Mover>(e).unwrap();
        m.loco.mode = mode;
        m.loco.position = m.loco.position.offset(Vec3::Y * up);
        for _ in 0..5 {
            app.update();
        }
        app.world().get::<Animator>(anim).unwrap().drive.sway
    };
    assert_eq!(sway(&mut app, MoverMode::Ground, 0.0), 1.0, "walking");
    assert_eq!(sway(&mut app, MoverMode::Swim { surface: 1.0 }, 0.0), 0.0, "swimming");
    assert_eq!(sway(&mut app, MoverMode::Fly { hover: None }, 0.0), 0.0, "flying");
    assert_eq!(sway(&mut app, MoverMode::Ground, 50.0), 0.0, "falling");
}

/// Perf pass 2026-12-06: a dormant mover's feed (no motion, idle parameters, no ground samples) is
/// written once per animator, then left alone; a new animator or a settings change writes it
/// again, and waking resumes the feed every frame.
#[test]
#[allow(clippy::float_cmp)] // the feed writes exact constants (0, 1)
fn dormant_feed_is_written_once_per_animator() {
    use sf_anim_bevy::{AnimLod, AnimTier, Animator};

    let mut app = app();
    app.add_plugins(sf_anim_bevy::SfAnimPlugin);
    app.world_mut().resource_mut::<ControllerSettings>().params = game_names();
    let asset = walk_asset_with(&humanoid_params());
    let e = walker(&mut app, 0.0, Vec3::Z * 1.4);
    let anim = app.world_mut().spawn((Animator::new(asset.clone()), AnimLod::forced(AnimTier::A0))).id();
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(anim);
    for _ in 0..30 {
        app.update();
    }
    let param = |app: &App, anim: Entity, name: &str| {
        let a = app.world().get::<Animator>(anim).unwrap();
        a.instance.params.get(a.param(name).unwrap())
    };
    let set_moving = |app: &mut App, anim: Entity| {
        let mut a = app.world_mut().get_mut::<Animator>(anim).unwrap();
        let id = a.param("moving").unwrap();
        a.instance.params.set_bool(id, true);
    };
    assert_eq!(param(&app, anim, "moving")[0], 1.0, "walking");

    app.world_mut().entity_mut(e).insert(Dormant);
    for _ in 0..3 {
        app.update();
        let a = app.world().get::<Animator>(anim).unwrap();
        assert_eq!(a.drive.velocity, Vec3::ZERO);
        assert!(a.drive.ground.iter().all(Option::is_none));
        assert_eq!(param(&app, anim, "moving")[0], 0.0, "dormant: idle");
        assert_eq!(param(&app, anim, "speed")[0], 0.0);
        assert_eq!(param(&app, anim, "move"), [0.0, 1.0]);
    }
    // Settled: the feed leaves the animator alone (nothing it would write has changed).
    set_moving(&mut app, anim);
    app.update();
    assert_eq!(param(&app, anim, "moving")[0], 1.0, "not rewritten while settled");

    // A settings change writes the dormant feed again.
    app.world_mut().resource_mut::<ControllerSettings>().set_changed();
    app.update();
    assert_eq!(param(&app, anim, "moving")[0], 0.0, "rewritten after a settings change");

    // A new animator gets the dormant feed.
    let other = app.world_mut().spawn((Animator::new(asset), AnimLod::forced(AnimTier::A0))).id();
    set_moving(&mut app, other);
    app.world_mut().get_mut::<Mover>(e).unwrap().animator = Some(other);
    app.update();
    assert_eq!(param(&app, other, "moving")[0], 0.0, "a new animator is fed");

    // Woken: fed every frame again.
    app.world_mut().entity_mut(e).remove::<Dormant>();
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(param(&app, other, "moving")[0], 1.0, "walking again");
    set_moving(&mut app, other);
    let id = app.world().get::<Animator>(other).unwrap().param("speed").unwrap();
    app.world_mut().get_mut::<Animator>(other).unwrap().instance.params.set_float(id, 99.0);
    app.update();
    assert!(param(&app, other, "speed")[0] < 2.0, "awake: rewritten every frame");
}

/// A standing body steps aside for a walker, unless it holds its place: then the walker goes round it.
#[test]
fn a_body_that_holds_is_not_pushed_aside() {
    let pushed = |holds: bool| {
        let mut app = app();
        let post = walker(&mut app, 0.0, Vec3::ZERO);
        app.world_mut().get_mut::<Avoider>(post).unwrap().holds = holds;
        let passer = walker(&mut app, -4.0, Vec3::new(1.2, 0.0, 0.02));
        let mut closest = f32::MAX;
        for _ in 0..600 {
            app.update();
            closest = closest.min(gap(&mut app, post, passer));
        }
        let at = |e| WorldPos::ORIGIN.delta_f32(app.world().get::<Mover>(e).unwrap().loco.position);
        assert!(at(passer).x > 1.0, "holds {holds}: the walker got past ({})", at(passer));
        assert!(closest >= 2.0 * MoverParams::default().radius - 0.02, "holds {holds}: they overlapped ({closest} m)");
        at(post).with_y(0.0).length()
    };
    let (held, free) = (pushed(true), pushed(false));
    assert!(held < 1e-3, "pushed {held} m off its place");
    assert!(free > 0.1, "control: a standing body steps aside ({free} m)");
}

/// A walker without avoidance walks 4 m/s-seconds along +X with one blocking body at `other`; where its feet end, and it.
fn walk_into(other: Vec3, velocity: Vec3) -> (Vec3, Mover) {
    let mut app = app();
    app.insert_resource(crate::BlockingBodies(vec![crate::BlockingBody { position: WorldPos::ORIGIN.offset(other), radius: 0.3 }]));
    let a = walker(&mut app, 0.0, velocity);
    app.world_mut().entity_mut(a).remove::<Avoider>();
    for _ in 0..240 {
        app.update();
    }
    let m = app.world_mut().entity_mut(a).take::<Mover>().unwrap();
    (WorldPos::ORIGIN.delta_f32(m.loco.position), m)
}

#[test]
fn a_walker_stops_at_a_blocking_body_and_passes_beside_it() {
    let (reach, walk) = (MoverParams::default().radius + 0.3, Vec3::X * 1.2);
    let (free, _) = walk_into(Vec3::Z * 50.0, walk);
    assert!(free.x > 3.0, "the walk is long enough: {free}");
    // Straight ahead: stopped at the two radii, and the feed says it stands.
    let (stopped, m) = walk_into(Vec3::X * 2.0, walk);
    assert!((2.0 - stopped.x - reach).abs() < 0.02, "stopped at {stopped}");
    assert!(m.measured.length() < 0.05 && m.loco.moved.translation.with_y(0.0).length() < 1e-3, "it walks on the spot: {}", m.measured);
    // Off its line: round it.
    let (past, _) = walk_into(Vec3::new(2.0, 0.0, 0.2), walk);
    assert!(past.x > 2.5, "stuck at {past}");
    // Another floor is free, and one that stands still is not pushed out.
    assert!((walk_into(Vec3::new(2.0, 3.0, 0.0), walk).0 - free).length() < 1e-3);
    assert!(walk_into(Vec3::X * 0.1, Vec3::ZERO).0.with_y(0.0).length() < 1e-4);
}

/// The first and the last step of a gait are played by the way a body has gone since it stood and has left to its stop: both
/// true to the metres it is drawn to go, in the skeleton's own size, and far off while nobody brakes.
#[test]
fn a_walker_is_fed_the_way_gone_and_the_way_left() {
    use sf_anim_bevy::{AnimLod, AnimTier, Animator};
    use sf_controller::LocomotionIntent;
    const SCALE: f32 = 1.25;
    let mut app = app();
    app.add_plugins(sf_anim_bevy::SfAnimPlugin);
    app.world_mut().resource_mut::<ControllerSettings>().params = game_names();
    let params = humanoid_params() + r#", (name: "way_gone", kind: Float(0.0)), (name: "way_left", kind: Float(-1000.0))"#;
    let e = walker(&mut app, 0.0, Vec3::ZERO);
    let anim = app.world_mut().spawn((Animator::new(walk_asset_with(&params)), AnimLod::forced(AnimTier::A0))).id();
    {
        let mut m = app.world_mut().get_mut::<Mover>(e).unwrap();
        (m.animator, m.body_scale) = (Some(anim), Vec3::splat(SCALE));
    }
    // Per frame: where the body is drawn, the way gone, the way left.
    let mut run = |velocity: Vec3, frames: usize| -> Vec<(f32, f32, f32)> {
        app.world_mut().get_mut::<MoveIntent>(e).unwrap().0 = LocomotionIntent { desired_velocity: velocity, ..LocomotionIntent::IDLE };
        (0..frames)
            .map(|_| {
                app.update();
                let a = app.world().get::<Animator>(anim).unwrap();
                let get = |name: &str| a.instance.params.get(a.param(name).unwrap())[0];
                let at = WorldPos::ORIGIN.delta_f32(app.world().get::<Mover>(e).unwrap().drawn().position);
                (at.z, get("way_gone"), get("way_left"))
            })
            .collect()
    };
    let stood = *run(Vec3::ZERO, 30).last().unwrap();
    assert_eq!(stood.1.to_bits(), 0.0f32.to_bits());
    let go = run(Vec3::Z * 1.4, 90);
    for f in &go {
        assert!((f.1 - (f.0 - stood.0) / SCALE).abs() < 2e-3, "{f:?}");
        assert_eq!(f.2.to_bits(), crate::WAY_FAR.to_bits());
    }
    let stop = run(Vec3::ZERO, 120);
    let end = stop.last().unwrap().0;
    // The first frame may be drawn before the next tick has heard of the stop.
    for f in &stop[2..] {
        assert!((f.2 + (end - f.0) / SCALE).abs() < 5e-3, "{f:?}, it stops at {end}");
    }
    assert!(stop[2].2 < -0.05, "it brakes over a way: {:?}", stop[2]);
    assert_eq!(stop.last().unwrap().1.to_bits(), 0.0f32.to_bits(), "it stands again");
}
