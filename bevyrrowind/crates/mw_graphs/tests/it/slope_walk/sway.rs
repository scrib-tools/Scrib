//! The body leaning into its starts, stops and turns (superfargoth locomotion.md "Hips, lean and spring", slice 2): the shipped
//! humanoid graph with its gait clips on the player's mover, off and on over the same motion.

use super::*;

/// One render frame of both arms, off (0) and on (1).
struct SwayFrame {
    t: f32,
    /// The lean toward the left (+X) and forward (+Z), and what is left of it on the head, degrees.
    lean: Vec2,
    head: f32,
    /// Pelvis height, m, and per leg the contact curve (the same in both).
    hips: [f32; 2],
    contact: Vec<f32>,
    /// Per leg: the foot in character space and in the world, m; the knee's side and bend.
    foot: [Vec<Vec3>; 2],
    world: [Vec<Vec3>; 2],
    knee: [Vec<(f32, f32)>; 2],
    unplanted: [u32; 2],
}

/// [`gait_drive`]'s player on the flat through `script`, the two arms side by side. `edit` sets the on arm up.
fn sway_drive(base: &Sim, script: &dyn Fn(f32) -> LocomotionIntent, seconds: f32, fps: f32, edit: &dyn Fn(&mut Sim)) -> Vec<SwayFrame> {
    let mut sims = [(); 2].map(|()| Sim::new(base.graph.clone(), base.skeleton.clone(), base.clips.clone()).unwrap());
    sims[0].body.lean = false;
    sims[1].body.lean = true;
    edit(&mut sims[1]);
    let world = World::new();
    let mut loco = Locomotion::new(WorldPos::ORIGIN, std::f32::consts::FRAC_PI_2);
    let (params, mut stepper) = (mover_params(true), KinematicMover::new());
    let mut feeds = [PlayerFeed::default(), PlayerFeed::default()];
    let (mut prev, mut curr) = (loco.frame(), loco.frame());
    let (mut acc, mut ticks, mut now, mut seed) = (0u64, 0u64, 0u64, 7u64);
    let mut intent = LocomotionIntent::IDLE;
    let bone = |n: &str| base.skeleton.find(n).unwrap_or_else(|| panic!("{n}"));
    let (pelvis, head) = (bone("Bip01 Pelvis"), bone("Bip01 Head"));
    let mut out = Vec::new();
    while now < ((seconds + 1.0) * 1e9) as u64 {
        let ns = frame_ns(fps, false, &mut seed);
        (now, acc) = (now + ns, acc + ns);
        while acc >= TICK_NS {
            acc -= TICK_NS;
            let t = ticks as f32 * DT - 1.0;
            ticks += 1;
            intent = if t >= 0.0 { script(t) } else { LocomotionIntent::IDLE };
            prev = loco.frame();
            stepper.step(MoveInput { loco: &mut loco, intent, params: &params, root: RootMotion::default() }, &world, DT);
            curr = loco.frame();
        }
        let alpha = acc as f32 / TICK_NS as f32;
        let yaw = prev.yaw + sf_controller::wrap_angle(curr.yaw - prev.yaw) * alpha;
        let drawn = sf_controller::CharacterFrame::new(prev.position.offset(prev.position.delta_f32(curr.position) * alpha), yaw);
        let dt = ns as f32 * 1e-9;
        for (sim, feed) in sims.iter_mut().zip(&mut feeds) {
            feed.feed(sim, drawn, dt, &intent);
            let queries: Vec<_> = drawn.foot_queries(&sim.out.probe_origins, 0.5, 0.75).collect();
            let mut hits = vec![None; queries.len()];
            world.probe(&queries, &mut hits);
            for (slot, hit) in sim.ground.iter_mut().zip(&hits) {
                *slot = hit.as_ref().map(|h| {
                    let (point, normal) = drawn.ground_sample(h);
                    GroundSample { point, normal }
                });
            }
            sim.run(dt, dt);
        }
        let t = now as f32 * 1e-9 - 1.0;
        if t < 0.0 {
            continue;
        }
        let turned = |j: usize| (sims[1].out.model.rotation(j) * sims[0].out.model.rotation(j).inverse()).to_scaled_axis();
        let axis = turned(pelvis);
        let legs = &base.graph.legs;
        let feet = |s: &Sim| legs.iter().map(|l| s.out.model.translation(usize::from(l.effector()))).collect::<Vec<_>>();
        let both = [&sims[0], &sims[1]];
        out.push(SwayFrame {
            t,
            lean: Vec2::new(-axis.z, axis.x) * 180.0 / std::f32::consts::PI,
            head: turned(head).length().to_degrees(),
            hips: both.map(|s| s.out.model.translation(pelvis).y),
            contact: legs.iter().map(|l| l.contact.map_or(0.0, |c| sims[0].out.curves[usize::from(c)])).collect(),
            foot: both.map(feet),
            world: both.map(|s| feet(s).into_iter().map(|f| WorldPos::ORIGIN.delta_f32(drawn.to_world(f))).collect()),
            knee: both.map(|s| legs.iter().map(|l| knee(&s.out.model, l)).collect()),
            unplanted: both.map(|s| s.out.feet.unplanted),
        });
    }
    out
}

/// One line per script: the lean's peak and when, what the head keeps of it, how far the hips go down, the planted feet from
/// where they are without it, and what feet and knees do in both arms.
fn sway_row(label: &str, frames: &[SwayFrame]) -> String {
    let top = frames.iter().max_by(|a, b| a.lean.length().total_cmp(&b.lean.length())).expect("frames");
    let max = |of: &dyn Fn(&SwayFrame) -> f32| frames.iter().map(of).fold(0.0f32, f32::max);
    let legs = 0..frames[0].contact.len();
    let off = max(&|f| legs.clone().filter(|&k| f.contact[k] > 0.5).map(|k| f.foot[1][k].distance(f.foot[0][k])).fold(0.0, f32::max));
    let arm = |a: usize| {
        let (mut slide, mut stance, mut flips, mut snap, mut jolt) = (0.0f32, 0.0f32, 0, 0.0f32, 0.0f32);
        for w in frames.windows(2) {
            for k in legs.clone() {
                if w[0].contact[k] > 0.5 && w[1].contact[k] > 0.5 {
                    let d = w[1].world[a][k] - w[0].world[a][k];
                    slide += Vec2::new(d.x, d.z).length();
                    stance += w[1].t - w[0].t;
                }
                let (x, y) = (w[0].knee[a][k], w[1].knee[a][k]);
                flips += u32::from(x.0 * y.0 < 0.0 && (x.0 - y.0).abs() > 0.02);
                snap = snap.max((x.1 - y.1).abs());
            }
        }
        for w in frames.windows(3) {
            jolt = jolt.max((w[2].hips[a] - 2.0 * w[1].hips[a] + w[0].hips[a]).abs());
        }
        let n = frames.len() as f32;
        let mean = frames.iter().map(|f| f.hips[a]).sum::<f32>() / n;
        let bob = (frames.iter().map(|f| (f.hips[a] - mean).powi(2)).sum::<f32>() / n).sqrt();
        format!(
            "slide {:4.1} cm/s bob {:4.2} jolt {:4.2} cm knee {:4.1} deg/frame flips {flips} unplants {}",
            100.0 * slide / stance.max(1e-3),
            bob * 100.0,
            jolt * 100.0,
            snap.to_degrees(),
            frames.iter().map(|f| f.unplanted[a]).sum::<u32>()
        )
    };
    format!(
        "{label:22} lean left {:+4.1} forward {:+4.1} deg at {:4.2} s, head {:3.1} | hips down {:4.1} cm | planted feet {:4.1} mm off | off: {} | on: {}",
        top.lean.x,
        top.lean.y,
        top.t,
        max(&|f| f.head),
        100.0 * max(&|f| f.hips[0] - f.hips[1]),
        1000.0 * off,
        arm(0),
        arm(1),
    )
}

/// Starts, stops, reversals and bends at each gait. `SWAY_ARMS="hold,max_drop;..."` adds arms. Sanity only: finite.
#[test]
#[ignore = "measurement: the body's lean, off and on"]
fn lean_into_starts_stops_and_turns() {
    use sf_controller::Gait;
    type Script = Box<dyn Fn(f32) -> LocomotionIntent>;
    let Some(base) = humanoid_sim_gait() else { return };
    let bend = |speed: f32, gait, rate: f32| move |t: f32| going(Quat::from_rotation_y(rate.to_radians() * (t - 1.0).max(0.0)) * Vec3::X, speed, gait);
    let start = |speed: f32, gait| move |_: f32| going(Vec3::X, speed, gait);
    let stop = |speed: f32, gait| move |t: f32| if t < 2.0 { going(Vec3::X, speed, gait) } else { LocomotionIntent::IDLE };
    let back = |speed: f32, gait| move |t: f32| going(if t < 2.0 { Vec3::X } else { -Vec3::X }, speed, gait);
    let scripts: Vec<(&str, Script, (f32, f32))> = vec![
        ("walk start", Box::new(start(GAIT_WALK, Gait::Walk)), (0.0, 1.5)),
        ("walk stop", Box::new(stop(GAIT_WALK, Gait::Walk)), (2.0, 3.5)),
        ("walk steady", Box::new(start(GAIT_WALK, Gait::Walk)), (2.0, 5.0)),
        ("jog start", Box::new(start(GAIT_RUN, Gait::Run)), (0.0, 1.5)),
        ("jog stop", Box::new(stop(GAIT_RUN, Gait::Run)), (2.0, 3.5)),
        ("jog steady", Box::new(start(GAIT_RUN, Gait::Run)), (2.0, 5.0)),
        ("jog round 60 deg/s", Box::new(bend(GAIT_RUN, Gait::Run, 60.0)), (2.0, 5.0)),
        ("jog round 120 deg/s", Box::new(bend(GAIT_RUN, Gait::Run, 120.0)), (2.0, 5.0)),
        ("jog back round", Box::new(back(GAIT_RUN, Gait::Run)), (2.0, 3.5)),
        ("sprint start", Box::new(start(GAIT_SPRINT, Gait::Sprint)), (0.0, 1.5)),
        ("sprint stop", Box::new(stop(GAIT_SPRINT, Gait::Sprint)), (2.0, 3.5)),
        ("sprint steady", Box::new(start(GAIT_SPRINT, Gait::Sprint)), (2.0, 5.0)),
    ];
    let mut arms: Vec<Option<(f32, f32)>> = vec![None];
    for a in std::env::var("SWAY_ARMS").unwrap_or_default().split(';').filter(|a| !a.is_empty()) {
        let v: Vec<f32> = a.split(',').map(|x| x.parse().unwrap()).collect();
        arms.push(Some((v[0], v[1])));
    }
    for (label, script, window) in &scripts {
        for arm in &arms {
            let set = |s: &mut Sim| {
                for o in &mut s.graph.ops {
                    if let (sf_anim_graph::Op::BodySway { hold, max_drop, .. }, Some(v)) = (&mut o.op, arm) {
                        (*hold, *max_drop) = *v;
                    }
                }
            };
            let mut frames = sway_drive(&base, script, window.1, 60.0, &set);
            assert!(frames.iter().all(|f| f.lean.is_finite() && f.hips.iter().all(|h| h.is_finite())), "finite");
            frames.retain(|f| f.t >= window.0);
            eprintln!("{}", sway_row(&format!("{label} {}", arm.map_or(String::new(), |v| format!("{v:?}"))), &frames));
        }
    }
}
