use glam::{Quat, Vec2, Vec3};

use crate::{Ahead, Mount, MountFile, Reins, Ride, Side, come, dares, get_off, knelt, seat};

const DT: f32 = 1.0 / 60.0;
const SHIPPED: &str = include_str!("../../../base/framework/mounts/mounts.toml");

fn mount() -> Mount {
    MountFile::parse(SHIPPED).expect("the shipped mounts are sound").mounts.remove(0)
}

const AHEAD: Reins = Reins { stick: Vec2::Y, faster: false, urging: false, slower: false, jump: false };

fn ticks(ride: &mut Ride, m: &Mount, reins: Reins, seconds: f32) -> Option<usize> {
    let mut t = 0.0;
    while t < seconds {
        ride.step(m, &reins, 0.0, f32::INFINITY, (9.81, true), DT);
        t += DT;
    }
    ride.gait()
}

#[test]
fn a_tap_climbs_one_gait_and_it_falls_back_to_its_cruise() {
    let (m, mut ride) = (mount(), Ride::default());
    assert_eq!(ticks(&mut ride, &m, AHEAD, 1.0), Some(0));
    for gait in [1, 2, 3, 3] {
        ride.step(&m, &Reins { faster: true, urging: true, ..AHEAD }, 0.0, f32::INFINITY, (9.81, true), DT);
        assert_eq!(ride.gait(), Some(gait));
    }
    assert_eq!(ticks(&mut ride, &m, Reins { urging: true, ..AHEAD }, 10.0), Some(3), "urged on it keeps the gallop");
    assert_eq!(ticks(&mut ride, &m, AHEAD, 10.0), m.gait(&m.cruise), "left to itself it keeps its cruise");
    assert_eq!(ticks(&mut ride, &m, Reins::default(), m.settle + 0.1), Some(1));
    assert_eq!(ticks(&mut ride, &m, Reins::default(), 10.0), None, "let alone it stands");
}

#[test]
fn faster_means_a_wider_arc() {
    let m = mount();
    let arcs: Vec<f32> = m.gaits.iter().map(|g| g.speed / g.turn_deg.to_radians()).collect();
    assert!(arcs.windows(2).all(|w| w[0] < w[1]), "{arcs:?}");
}

#[test]
fn it_stops_before_a_cliff_and_can_turn_away() {
    let m = mount();
    let cliff = |edge: f32| (1..60u8).map(|i| f32::from(i) * 0.25).map(|at| Ahead { at, height: (at < edge).then_some(0.0) }).collect::<Vec<_>>();
    assert!(dares(&m, &cliff(100.0)).is_infinite());
    // Braking as hard as it can from what it dares at any distance, it never comes nearer than `shy`.
    let (mut edge, mut speed) = (14.0_f32, 12.0_f32);
    for _ in 0..1200 {
        speed = speed.min(dares(&m, &cliff(edge)));
        edge -= speed * DT;
    }
    assert!(edge > m.shy - 0.3 && speed < 0.01, "{edge} m from the edge at {speed} m/s");
    let wish = Ride::default().step(&m, &AHEAD, 0.0, 0.0, (9.81, true), DT);
    assert!(wish.velocity.length() < 0.01 && wish.velocity.z > 0.0 && wish.turn_rps > 0.0);
}

#[test]
fn a_slope_or_a_step_is_no_cliff_and_a_ditch_is_one() {
    let m = mount();
    let slope: Vec<Ahead> = (1..40u8).map(|i| f32::from(i) * 0.5).map(|at| Ahead { at, height: Some(-0.6 * at) }).collect();
    assert!(dares(&m, &slope).is_infinite());
    let step = [Ahead { at: 1.0, height: Some(0.0) }, Ahead { at: 1.25, height: Some(-0.9) }];
    assert!(dares(&m, &step).is_infinite());
    let ditch = [Ahead { at: 3.0, height: Some(0.0) }, Ahead { at: 3.25, height: Some(-2.5) }, Ahead { at: 6.0, height: Some(0.0) }];
    assert!(dares(&m, &ditch).is_finite());
}

#[test]
fn it_jumps_only_at_speed_and_from_the_ground() {
    let m = mount();
    let jump = Reins { jump: true, ..AHEAD };
    let mut ride = Ride::default();
    assert_eq!(ride.step(&m, &jump, 0.0, f32::INFINITY, (9.81, true), DT).jump, None, "not from a walk");
    ride.step(&m, &Reins { faster: true, ..AHEAD }, 0.0, f32::INFINITY, (9.81, true), DT);
    assert_eq!(ride.step(&m, &jump, 0.0, f32::INFINITY, (9.81, false), DT).jump, None, "not in the air");
    let up = ride.step(&m, &jump, 0.0, f32::INFINITY, (9.81, true), DT).jump.expect("it jumps");
    assert!((up * up / (2.0 * 9.81) - m.jump).abs() < 1e-3);
}

#[test]
fn one_gets_off_where_there_is_room() {
    assert_eq!(get_off(Side::Left, |_| true), Some(Side::Left));
    assert_eq!(get_off(Side::Left, |s| s != Side::Left), Some(Side::Right));
    assert_eq!(get_off(Side::Right, |s| s == Side::Back), Some(Side::Back));
    assert_eq!(get_off(Side::Right, |_| false), None);
    let m = mount();
    assert!(Side::Left.beside(&m, 0.3).x > m.radius && Side::Back.beside(&m, 0.3).z < -0.5 * m.length);
    let turned = seat(&m, Vec3::X, Quat::from_rotation_y(std::f32::consts::PI));
    assert!((turned - Vec3::new(1.0, m.saddle[1], -m.saddle[2])).length() < 1e-5);
}

#[test]
fn a_wrong_file_is_refused_by_name() {
    let error = |from: &str, to: &str| {
        assert!(SHIPPED.contains(from), "{from}");
        MountFile::parse(&SHIPPED.replacen(from, to, 1)).expect_err("refused")
    };
    assert!(error("cruise = \"canter\"", "cruise = \"amble\"").contains("amble"));
    assert!(error("speed = 4.0", "speed = 1.0").contains("slow to fast"));
    assert!(error("brake = 6.0", "brake = 0.0").contains("brake"));
}

/// A steep bank whose every sample is a small step is a drop all the same.
#[test]
fn it_does_not_go_down_a_steep_bank_step_by_step() {
    let m = MountFile::parse(SHIPPED).expect("the shipped mounts").mounts.remove(0);
    let bank = |per_step: f32, floor: f32| -> Vec<Ahead> {
        (1..16u8).map(|i| Ahead { at: 0.5 * f32::from(i), height: Some((-per_step * (f32::from(i) - 6.0).max(0.0)).max(floor)) }).collect()
    };
    assert!(dares(&m, &bank(0.9, -4.0)).is_finite(), "deeper than it goes down, in small steps");
    assert!(dares(&m, &bank(0.9, -1.0)).is_infinite(), "a ledge it goes down");
    assert!(dares(&m, &bank(0.3, -4.0)).is_infinite(), "a slope it walks");
}

/// Every shipped kind, called from behind its back, comes and stands near its caller without running into them.
#[test]
fn a_called_one_comes_and_stops_beside_its_caller() {
    for m in MountFile::parse(SHIPPED).expect("the shipped mounts").mounts {
        let (mut ride, caller) = (Ride::default(), Vec2::new(3.0, -60.0));
        let (mut at, mut yaw, mut speed, mut fastest) = (Vec2::ZERO, 0.0_f32, 0.0_f32, 0);
        for _ in 0..6000 {
            let to = caller - at;
            let wish = ride.step(&m, &come(&m, ride.gait(), yaw, to, to.length()), yaw, f32::INFINITY, (9.81, true), DT);
            fastest = fastest.max(ride.gait().unwrap_or(0));
            if wish.gait.is_some() {
                let off = (wish.velocity.x.atan2(wish.velocity.z) - yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                yaw += off.clamp(-wish.turn_rps * DT, wish.turn_rps * DT);
            }
            let wants = wish.velocity.length();
            speed += (wants - speed) * (1.0 - 0.5_f32.powf(DT / if wants < speed { m.slow_down } else { m.speed_up }));
            at += Vec2::new(yaw.sin(), yaw.cos()) * speed * DT;
        }
        let off = at.distance(caller);
        assert!(ride.gait().is_none() && speed < 0.05, "{} stands: {speed}", m.name);
        assert!(off <= m.waits && off > m.radius + 0.6, "{} waits {off} m off", m.name);
        assert_eq!(Some(fastest), m.gait(&m.comes), "{}", m.name);
    }
}

#[test]
fn a_kneeling_one_is_up_before_and_after() {
    let m = MountFile::parse(SHIPPED).expect("the shipped mounts").mounts.remove(1);
    assert!(m.kneel > 0.0 && knelt(&m, 0.0).abs() < 1e-6 && knelt(&m, 1.0).abs() < 1e-6);
    assert!((knelt(&m, 0.5) - m.kneel).abs() < 1e-6);
    assert!(MountFile::parse(&SHIPPED.replacen("kneel = 1.1", "kneel = 2.5", 1)).expect_err("refused").contains("kneel"));
}
