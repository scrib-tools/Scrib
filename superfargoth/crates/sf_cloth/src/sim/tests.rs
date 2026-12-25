use super::*;
use crate::tests::{air, front, kind, uvs};
use crate::{Edge, Held};
use sf_tunables::{Tunables, Value};

const FRAME_S: f32 = 1.0 / 60.0;

fn sim_of(kind: &ClothKind) -> ClothSim {
    ClothSim::new(kind, kind.size_m.unwrap(), &BendSettings::default(), &SimSettings::default())
}

/// A cloth in this wind for a while, from the far shape at 0 s.
fn blown(kind: &ClothKind, speed: f32, degrees: f32, seconds: f32) -> ClothSim {
    let mut sim = sim_of(kind);
    sim.seed(&front(), &air(speed, degrees, 0.0));
    run(&mut sim, speed, degrees, 0.0, seconds, |_| {});
    sim
}

fn run(sim: &mut ClothSim, speed: f32, degrees: f32, from: f32, seconds: f32, mut each: impl FnMut(&ClothSim)) {
    let mut time = from;
    while time < from + seconds - 1e-4 {
        time += FRAME_S;
        sim.update(FRAME_S, &front(), &air(speed, degrees, time), &[]);
        each(sim);
    }
}

/// How much longer and shorter than made the longest and the shortest link are.
fn stretch(sim: &ClothSim) -> (f32, f32) {
    let shares = sim.sheet.links.iter().map(|l| sim.at[usize::from(l.a)].distance(sim.at[usize::from(l.b)]) / l.rest_m - 1.0);
    shares.fold((0.0, 0.0), |(high, low), s| (f32::max(high, s), f32::min(low, s)))
}

/// How far the mean of the simulation is from the mean of the far shape.
#[test]
#[ignore = "measurement: how alike near and far cloth hang"]
fn near_and_far_hang_alike() {
    for (name, degrees, end) in [
        ("pennon", 0.0, Vec2::X),
        ("pennon", 90.0, Vec2::X),
        ("hanging", 90.0, Vec2::Y),
        ("hanging", 0.0, Vec2::Y),
        ("hanging", 30.0, Vec2::Y),
        ("wall", 270.0, Vec2::splat(0.5)),
    ] {
        println!(
            "{name}, wind towards {degrees} deg\n m/s | apart mean  most (m) | angle near  far (deg) | end sways near  far (m) | longest  shortest link"
        );
        for speed in [0.0, 1.5, 3.0, 5.0, 8.0, 12.0, 18.0, 25.0] {
            let k = kind(name);
            let mut sim = blown(&k, speed, degrees, 8.0);
            let places: Vec<Vec2> = uvs(8).collect();
            let (mut near, mut far) = (vec![Vec3::ZERO; places.len()], vec![Vec3::ZERO; places.len()]);
            let mut ends = [Vec::new(), Vec::new()];
            let (mut longest, mut shortest) = (0.0f32, 0.0f32);
            let mut time = 8.0;
            run(&mut sim, speed, degrees, 8.0, 16.0, |sim| {
                time += FRAME_S;
                let air = air(speed, degrees, time);
                for (i, uv) in places.iter().enumerate() {
                    near[i] += sim.at(*uv);
                    far[i] += bend(&sim.params, *uv, &front(), &air);
                }
                ends[0].push(sim.at(end));
                ends[1].push(bend(&sim.params, end, &front(), &air));
                let s = stretch(sim);
                (longest, shortest) = (longest.max(s.0), shortest.min(s.1));
            });
            let count = float(ends[0].len());
            for v in near.iter_mut().chain(&mut far) {
                *v /= count;
            }
            let apart: Vec<f32> = near.iter().zip(&far).map(|(a, b)| a.distance(*b)).collect();
            let sway = ends.each_ref().map(|e| {
                let mean = e.iter().sum::<Vec3>() / count;
                (e.iter().map(|p| p.distance_squared(mean)).sum::<f32>() / count).sqrt()
            });
            // From the middle of the hold to the middle of the free side.
            let middle = |of: &[Vec3]| {
                let row = |u: f32, v: f32| {
                    places
                        .iter()
                        .zip(of)
                        .filter(|(p, _)| if end == Vec2::X { (p.x - u).abs() < 1e-6 } else { (p.y - v).abs() < 1e-6 })
                        .map(|(_, a)| *a)
                        .sum::<Vec3>()
                        / 9.0
                };
                (row(1.0, 1.0) - row(0.0, 0.0)).angle_between(Vec3::NEG_Y).to_degrees()
            };
            println!(
                "{speed:4.1} | {:.3}  {:.3} | {:5.1}  {:5.1} | {:.3}  {:.3} | {:+.1} % | {:.1} %",
                apart.iter().sum::<f32>() / float(apart.len()),
                apart.iter().copied().fold(0.0, f32::max),
                middle(&near),
                middle(&far),
                sway[0],
                sway[1],
                longest * 100.0,
                shortest * 100.0,
            );
        }
    }
}

/// Microseconds for one update of 1/60 s (four steps) of one cloth.
#[test]
#[ignore = "measurement: what one cloth costs"]
fn what_it_costs() {
    for (name, degrees) in [("pennon", 0.0), ("hanging", 90.0)] {
        let mut sim = blown(&kind(name), 8.0, degrees, 1.0);
        for count in [0u8, 4] {
            let body = |i: u8| {
                Pusher::ball(Vec3::new(0.2, -1.0, 0.0), Vec3::new(0.2, -1.0, 0.05), if i.is_multiple_of(2) { 0.3 } else { 0.01 }, 1.0)
            };
            let bodies: Vec<Pusher> = (0..count).map(body).collect();
            let begun = std::time::Instant::now();
            for i in 0..600u16 {
                sim.update(FRAME_S, &front(), &air(8.0, degrees, 1.0 + f32::from(i) * FRAME_S), &bodies);
            }
            let each = begun.elapsed().as_secs_f64() * 1e6 / 600.0;
            println!(
                "{name}: {:?} points, {count} pushers at it: {each:.0} us an update (debug assertions: {})",
                sim.points(),
                cfg!(debug_assertions)
            );
        }
    }
}

fn held_right() -> ClothKind {
    ClothKind { held: Held { edges: vec![Edge::Right], points: vec![] }, ..kind("pennon") }
}

/// Every kind, held in every way a record can.
fn kinds() -> Vec<ClothKind> {
    let rings = ClothKind { held: Held { edges: vec![], points: vec![(0.0, 0.0), (0.0, 1.0)] }, ..kind("pennon") };
    vec![kind("pennon"), kind("hanging"), kind("wall"), kind("three_corners"), held_right(), rings]
}

/// How far the held points are from where they are held.
fn slip(sim: &ClothSim, frame: &ClothFrame) -> f32 {
    let held = (0..sim.at.len()).filter(|i| sim.sheet.lightness[*i] <= 0.0);
    held.map(|i| sim.at[i].distance(flat(&sim.params, sim.sheet.uv[i], frame))).fold(0.0, f32::max)
}

#[test]
fn held_points_stay() {
    for k in kinds() {
        let sim = blown(&k, 20.0, 60.0, 0.5);
        let held: Vec<Vec2> = sim.sheet.uv.iter().zip(&sim.sheet.lightness).filter(|(_, l)| **l <= 0.0).map(|(uv, _)| *uv).collect();
        assert!(slip(&sim, &front()) < 1e-6, "{:?}", k.held);
        for edge in &k.held.edges {
            let on = |uv: &Vec2| match edge {
                Edge::Left => uv.x <= 0.0,
                Edge::Right => uv.x >= 1.0,
                Edge::Top => uv.y <= 0.0,
                Edge::Bottom => uv.y >= 1.0,
            };
            assert_eq!(held.iter().filter(|uv| on(uv)).count(), sim.sheet.uv.iter().filter(|uv| on(uv)).count(), "all of the edge");
        }
        assert!(k.held.points.iter().all(|&(u, v)| held.contains(&Vec2::new(u, v))), "the corners");
        assert!(sim.at.len() <= MAX_PARTICLES && sim.at.len() == sim.points()[0] * sim.points()[1]);
    }
}

/// Along both families of threads.
#[test]
fn it_keeps_its_length() {
    for (k, degrees) in [(kind("pennon"), 0.0), (kind("hanging"), 90.0), (kind("hanging"), 30.0)] {
        for speed in [0.0, 8.0, 25.0] {
            let mut sim = blown(&k, speed, degrees, 1.0);
            let (w, h) = k.size_m.unwrap();
            let [across, down] = sim.points();
            let mut longest = 0.0f32;
            run(&mut sim, speed, degrees, 1.0, 3.0, |sim| {
                let way = |ids: Vec<usize>| ids.windows(2).map(|p| sim.at[p[0]].distance(sim.at[p[1]])).sum::<f32>();
                let rows = (0..down).map(|j| way((0..across).map(|i| j * across + i).collect()) / w);
                let columns = (0..across).map(|i| way((0..down).map(|j| j * across + i).collect()) / h);
                longest = rows.chain(columns).fold(longest, f32::max);
            });
            println!("{:?} at {speed} m/s, {degrees} deg: the longest thread {longest:.3}", k.held.edges);
            assert!(longest < 1.05, "{:?} at {speed} m/s: {longest}", k.held.edges);
        }
    }
}

#[test]
fn it_comes_to_rest_in_still_air() {
    for (name, degrees) in [("pennon", 0.0), ("hanging", 90.0), ("wall", 270.0)] {
        let mut sim = blown(&kind(name), 6.0, degrees, 1.0);
        run(&mut sim, 0.0, 0.0, 1.0, 25.0, |_| {});
        let before = sim.at.clone();
        run(&mut sim, 0.0, 0.0, 26.0, 1.0, |_| {});
        let moved = before.iter().zip(&sim.at).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
        println!("{name}: {moved:.4} m in the 26th second");
        assert!(moved < 0.05, "{name}: {moved} m");
    }
}

#[test]
fn bad_frames_do_no_harm() {
    for k in kinds() {
        let mut sim = blown(&k, 10.0, 20.0, 0.1);
        let before = sim.at.clone();
        let near = Pusher::ball(Vec3::ZERO, Vec3::ONE, 0.01, 1.0);
        for dt in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            sim.update(dt, &front(), &air(10.0, 20.0, 0.1), &[near]);
            assert_eq!(sim.at, before, "nothing moves in {dt} s");
        }
        let odd = [Pusher::ball(Vec3::NAN, Vec3::ZERO, 0.2, 1.0), Pusher::ball(Vec3::ZERO, Vec3::splat(-0.5), 0.2, 1.0), near];
        for (dt, speed) in [(5.0, 10.0), (0.3, 80.0), (1e-7, 80.0), (0.016, 1e30), (0.016, f32::NAN), (0.016, 300.0), (0.1, 0.0)] {
            for i in 0..5u8 {
                sim.update(dt, &ClothFrame::upright(f32::from(i)), &air(speed, 77.0, 1.0), &odd);
                let far = sim.at.iter().map(|p| p.length()).fold(0.0, f32::max);
                assert!(sim.at.iter().chain(&sim.speed).all(|v| v.is_finite()) && far < 8.0, "{:?} {dt} s, {speed} m/s: {far} m", k.held);
            }
        }
    }
}

/// A person walks through a banner and stands in it, a ball is thrown at it.
#[test]
fn a_body_is_never_inside() {
    let k = kind("hanging");
    for (rate, speed) in [(15.0f32, 1.5f32), (60.0, 1.5), (500.0, 1.5), (60.0, 30.0)] {
        let mut sim = blown(&k, 1.0, 60.0, 0.5);
        let radius = 0.25;
        let at = |t: f32| (-1.0 + t * speed).min(0.1);
        let body = |t: f32| [Vec3::new(0.4, -1.8, at(t)), Vec3::new(0.4, -0.8, at(t))];
        let mut t = 0.0;
        let mut pushed = 0.0f32;
        while t < 1.2 {
            let (was, now) = (body(t), body(t + 1.0 / rate));
            t += 1.0 / rate;
            sim.update(1.0 / rate, &front(), &air(1.0, 60.0, 0.5 + t), &[Pusher { was, now, radius_m: radius, firmness: 1.0 }]);
            for p in &sim.at {
                let y = p.y.clamp(-1.8, -0.8);
                let far = p.distance(Vec3::new(0.4, y, now[0].z));
                assert!(far > radius - 1e-3 || p.y.abs() < 1e-6, "{rate} fps, {speed} m/s: {far} m from its middle at {t} s");
                pushed = pushed.max(p.z);
            }
        }
        assert!(pushed > 0.2, "{pushed}");
        let fastest = sim.speed.iter().map(|v| v.length()).fold(0.0, f32::max);
        println!("{rate} fps, {speed} m/s: pushed {pushed:.2} m, then {fastest:.2} m/s");
        assert!(fastest < speed.max(2.0), "not faster than what pushed it: {fastest}");
    }
    // One that stands in the cloth from the start moves it aside without a shot.
    let mut sim = sim_of(&k);
    let body = Pusher::ball(Vec3::new(0.4, -1.0, 0.02), Vec3::new(0.4, -1.0, 0.02), 0.3, 1.0);
    let mut fastest = 0.0f32;
    for i in 0..60u8 {
        sim.update(FRAME_S, &front(), &air(0.0, 0.0, f32::from(i) * FRAME_S), &[body]);
        assert!(sim.at.iter().all(|p| p.distance(body.now[0]) > 0.299 || p.y.abs() < 1e-6));
        fastest = sim.speed.iter().map(|v| v.length()).fold(fastest, f32::max);
    }
    println!("a body in it from the start: at most {fastest:.2} m/s");
    // Out of the way by 0.3 m in one step would be 72 m/s.
    assert!(fastest < 10.0, "{fastest}");
}

/// How far a still banner has moved on average 0.2 s after something thin set out to fly through it (m).
fn shot(rate: f32, way: impl Fn(f32) -> Vec3) -> f32 {
    let mut sim = blown(&kind("hanging"), 0.0, 0.0, 1.0);
    let rest = sim.at.clone();
    let mut t = 0.0;
    while t < 0.2 - 1e-4 {
        let thing = Pusher::ball(way(t), way(t + 1.0 / rate), 0.01, 1.0);
        t += 1.0 / rate;
        sim.update(1.0 / rate, &front(), &air(0.0, 0.0, 1.0 + t), &[thing]);
    }
    rest.iter().zip(&sim.at).map(|(a, b)| b.z - a.z).sum::<f32>() / float(rest.len())
}

#[test]
fn a_thin_fast_thing_pushes_at_any_frame_rate() {
    let ways = [15.0, 60.0, 240.0, 1000.0].map(|rate| shot(rate, |t| Vec3::new(0.37, -1.23, -3.1 + 60.0 * t)));
    println!("60 m/s, 1 cm: the cloth is {ways:.4?} m away on average after 0.2 s at 15, 60, 240, 1000 frames a second");
    assert!(ways.iter().all(|w| *w > 0.005 && (w / ways[2] - 1.0).abs() < 0.25), "{ways:?}");
}

/// Its speed is given once: the same for one that flies on as for one that stops behind the cloth or creeps through it.
#[test]
fn one_crossing_pushes_once() {
    let through = |to: f32| {
        let mut sim = blown(&kind("hanging"), 0.0, 0.0, 1.0);
        sim.speed.fill(Vec3::ZERO);
        sim.start.copy_from_slice(&sim.at);
        let before = |s: &ClothSim| s.speed.iter().map(|v| v.z).sum::<f32>();
        let mut given = Vec::new();
        for i in 0..20u8 {
            let at = |i: u8| Vec3::new(0.37, -1.23, (-0.5 + f32::from(i) * 0.1).min(to));
            let was = before(&sim);
            sim.pass(&[Pusher::ball(at(i), at(i + 1), 0.01, 1.0)], (0.0, 1.0), 0.01);
            given.push(before(&sim) - was);
        }
        given.into_iter().filter(|g| g.abs() > 1e-6).collect::<Vec<_>>()
    };
    assert_eq!(through(9.0).len(), 1);
    assert_eq!(through(0.12), through(9.0));
    assert!(through(-0.1).is_empty(), "it did not get there");
    // A long one, stuck through it and drawn on along itself, pushes only as it comes in.
    let mut sim = blown(&kind("hanging"), 0.0, 0.0, 1.0);
    sim.speed.fill(Vec3::ZERO);
    let spear = |z: f32| [Vec3::new(0.37, -1.23, z), Vec3::new(0.37, -1.23, z - 1.0)];
    let mut pushes = 0;
    for i in 0..30u8 {
        let was = sim.speed.clone();
        let z = -0.5 + f32::from(i) * 0.03;
        sim.start.copy_from_slice(&sim.at);
        sim.pass(&[Pusher { was: spear(z), now: spear(z + 0.03), radius_m: 0.01, firmness: 1.0 }], (0.0, 1.0), 0.01);
        pushes += u8::from(was != sim.speed);
    }
    assert_eq!(pushes, 1);
}

#[test]
fn the_same_again_gives_the_same() {
    let go = || {
        let mut sim = blown(&kind("pennon"), 12.0, 30.0, 0.5);
        sim.update(0.02, &front(), &air(3.0, 0.0, 0.6), &[Pusher::ball(Vec3::NEG_Z, Vec3::Z, 0.2, 0.5)]);
        sim.at
    };
    assert_eq!(go(), go());
}

/// The first frames follow the far shape, in place and in speed.
#[test]
fn it_starts_without_a_jump() {
    for (name, speed, degrees) in
        [("pennon", 0.0, 0.0), ("pennon", 6.0, 0.0), ("pennon", 20.0, 45.0), ("hanging", 4.0, 90.0), ("hanging", 20.0, 45.0)]
    {
        for time in [0.0, 7.7] {
            let mut sim = sim_of(&kind(name));
            sim.seed(&front(), &air(speed, degrees, time));
            let far = |sim: &ClothSim, t: f32| {
                sim.sheet.uv.iter().map(|uv| bend(&sim.params, *uv, &front(), &air(speed, degrees, t))).collect::<Vec<_>>()
            };
            let apart = |a: &[Vec3], b: &[Vec3]| a.iter().zip(b).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
            assert!(apart(&sim.at, &far(&sim, time)) < 1e-5);
            sim.update(FRAME_S, &front(), &air(speed, degrees, time + FRAME_S), &[]);
            let off = apart(&sim.at, &far(&sim, time + FRAME_S));
            println!("{name}, {speed} m/s: {off:.4} m from the far shape after a frame");
            assert!(off < 0.05, "{name} at {speed} m/s: {off} m");
        }
    }
}

/// The holder turns slowly: the cloth swings after it. It turns at once: the cloth goes along.
#[test]
fn a_holder_may_turn() {
    let mut sim = blown(&kind("hanging"), 0.0, 0.0, 0.5);
    let still = air(0.0, 0.0, 0.5);
    for i in 0..60u8 {
        let frame = ClothFrame::upright(f32::from(i) * 0.05);
        sim.update(FRAME_S, &frame, &still, &[]);
        assert!(slip(&sim, &frame) < 1e-5 && sim.speed.iter().all(|v| v.length() < 10.0));
    }
    let ends = |sim: &ClothSim| [0, sim.at.len() - 1].map(|i| sim.at[i]);
    let [corner, end] = ends(&sim);
    sim.update(1e-6, &ClothFrame::upright(59.0 * 0.05 + 2.0), &still, &[]);
    let [turned_corner, turned_end] = ends(&sim);
    assert!((turned_end.distance(turned_corner) - end.distance(corner)).abs() < 1e-3 && turned_end.distance(end) > 0.3);
}

/// Other settings leave the cloth where it is; another grid or size starts it from the far shape.
#[test]
fn it_goes_on_with_other_settings() {
    let kind = kind("pennon");
    let mut sim = blown(&kind, 5.0, 0.0, 1.0);
    let (was, air) = (sim.at.clone(), air(5.0, 0.0, 1.0));
    let settings = SimSettings { flutter: 2.0, ..SimSettings::default() };
    sim.remake(&kind, (1.5, 1.0), &BendSettings::default(), &settings, &air);
    assert_eq!((&sim.at, sim.settings.flutter), (&was, 2.0));
    sim.remake(&kind, (3.0, 1.0), &BendSettings::default(), &settings, &air);
    assert!(sim.at.iter().zip(&sim.sheet.uv).all(|(at, uv)| at.distance(bend(&sim.params, *uv, &front(), &air)) < 1e-5));
}

/// Every tunable of the simulation reaches it.
#[test]
fn an_override_changes_the_behaviour() {
    let settings = |set: Option<(&str, Value)>| {
        let mut store = Tunables::default();
        store.register_all(SIM_TUNABLES).unwrap();
        if let Some((name, value)) = set {
            store.set(store.id(name).unwrap(), value).unwrap();
        }
        SimSettings::read(&store)
    };
    let end = |settings: &SimSettings| {
        let k = kind("pennon");
        let mut sim = ClothSim::new(&k, k.size_m.unwrap(), &BendSettings::default(), settings);
        sim.seed(&front(), &air(5.0, 0.0, 0.0));
        let things =
            |z: f32| [(0.4, 0.2), (0.9, 0.01)].map(|(x, r)| Pusher::ball(Vec3::new(x, -0.9, z), Vec3::new(x, -0.9, z + 0.1), r, 1.0));
        for i in 0..20u8 {
            let turn = if i > 10 { 0.8 } else { 0.0 };
            sim.update(0.05, &ClothFrame::upright(turn), &air(5.0, 40.0, f32::from(i) * 0.05), &things(f32::from(i) * 0.1 - 1.0));
        }
        sim.at
    };
    assert_eq!(settings(None), SimSettings::default());
    let before = end(&SimSettings::default());
    for def in SIM_TUNABLES {
        let value = match def.name() {
            "cloth.sim.max_steps" => Value::Int(3),
            "cloth.sim.max_particles" => Value::Int(60),
            "cloth.sim.step_hz" => Value::Float(300.0),
            "cloth.sim.snap_deg" => Value::Float(20.0),
            "cloth.sim.spacing_m" => Value::Float(0.2),
            "cloth.sim.stretch" => Value::Float(0.05),
            "cloth.sim.shear_stiff" => Value::Float(50.0),
            _ => Value::Float(0.09),
        };
        assert_ne!(end(&settings(Some((def.name(), value)))), before, "{} does nothing", def.name());
    }
}
