//! BY-1: cap fraction, 1-DOF settling (half draft, light body at the minimum radius, heavy body
//! sinking), drag terms and their clamps, non-finite input, angular factor, tunables.

use std::f32::consts::PI;

use glam::Vec3;

use crate::buoyancy::{
    BuoyancyParams, HullDrag, PontoonInput, TUNABLES, angular_factor, heave_omega, pontoon_impulse,
    pontoon_radius, stability_radius, submerged_fraction, submerged_share,
};

const G: f32 = 9.81;
const DT: f32 = 1.0 / 60.0;

fn sphere_volume(r: f32) -> f32 {
    4.0 / 3.0 * PI * r * r * r
}

fn input(volume: f32, radius: f32, rho_b: f32, depth: f32, v_rel: Vec3) -> PontoonInput {
    PontoonInput { volume, radius, mass: rho_b * volume, body_density: rho_b, depth, v_rel, hull: None }
}

/// One pontoon on flat still water at y = 0, semi-implicit Euler like rapier (impulse, then
/// gravity, then position). Calls `each(t, y, vy)` after every step.
fn integrate(rho_b: f32, volume: f32, y0: f32, secs: u16, mut each: impl FnMut(f32, f32, f32)) {
    let p = BuoyancyParams::default();
    let radius = pontoon_radius(volume, p.min_radius_m);
    let mass = rho_b * volume;
    let (mut y, mut vy) = (y0, 0.0_f32);
    for i in 1..=secs * 60 {
        let out = pontoon_impulse(&p, &input(volume, radius, rho_b, -y, Vec3::Y * vy), G, DT);
        vy += out.impulse.y / mass;
        vy -= G * DT;
        y += vy * DT;
        each(f32::from(i) * DT, y, vy);
    }
}

#[test]
fn fraction_at_bottom_centre_top() {
    let r = 0.3;
    assert!(submerged_fraction(-r, r).abs() < 1e-5);
    assert!((submerged_fraction(0.0, r) - 0.5).abs() < 1e-5);
    assert!((submerged_fraction(r, r) - 1.0).abs() < 1e-5);
    assert!(submerged_fraction(-1.0, r).abs() < 1e-6);
    assert!((submerged_fraction(5.0, r) - 1.0).abs() < 1e-6);
}

#[test]
fn half_density_settles_at_half_draft() {
    let volume = 0.001;
    let r = pontoon_radius(volume, BuoyancyParams::default().min_radius_m);
    integrate(500.0, volume, 0.5, 15, |t, y, vy| {
        assert!(y.is_finite() && vy.is_finite());
        if t >= 10.0 {
            let draft = -y + r;
            assert!((draft - r).abs() <= 0.02 * r, "t {t}: draft {draft}, want {r}");
            assert!(vy.abs() < 1e-3, "t {t}: vy {vy}");
        }
    });
}

#[test]
fn light_body_at_min_radius_stays_bounded_and_settles() {
    let p = BuoyancyParams::default();
    let volume = sphere_volume(p.min_radius_m);
    let rho_b = 50.0;
    // The stability radius is what keeps it stable: it is above the minimum radius here.
    let r_stab = stability_radius(G, p.water_density, rho_b, DT);
    assert!(r_stab > p.min_radius_m);
    let want = rho_b / p.water_density;
    integrate(rho_b, volume, 0.2, 15, |t, y, vy| {
        assert!(y.is_finite() && vy.is_finite() && y.abs() < 1.0, "t {t}: y {y}");
        if t >= 10.0 {
            let frac = submerged_fraction(-y, r_stab);
            assert!((frac - want).abs() <= 0.02 * want, "t {t}: frac {frac}, want {want}");
            assert!(vy.abs() < 1e-3, "t {t}: vy {vy}");
        }
    });
}

#[test]
fn stability_radius_keeps_omega_dt_at_one() {
    let r = stability_radius(G, 1000.0, 50.0, DT);
    assert!((r - 0.040_875).abs() < 1e-4, "{r}");
    assert!((heave_omega(G, 1000.0, 50.0, r) * DT - 1.0).abs() < 1e-4);
}

#[test]
fn dense_body_keeps_sinking() {
    let (mut prev_height, mut end_speed) = (0.0, 0.0);
    integrate(2000.0, 0.001, 0.0, 10, |t, y, vy| {
        assert!(y.is_finite() && vy.is_finite());
        if t > 1.0 {
            assert!(y < prev_height, "t {t}: stopped sinking at {y}");
        }
        prev_height = y;
        end_speed = vy;
    });
    assert!(prev_height < -1.0, "{prev_height}");
    assert!(end_speed < -0.05, "{end_speed}");
}

#[test]
fn no_drag_when_moving_with_the_water() {
    let p = BuoyancyParams::default();
    let i = input(0.001, 0.062, 400.0, 0.01, Vec3::ZERO);
    let out = pontoon_impulse(&p, &i, G, DT);
    let want = i.mass * p.water_density / i.body_density * G * out.fraction * DT;
    assert!(out.fraction > 0.0);
    assert!(out.impulse.x.abs() < 1e-6);
    assert!(out.impulse.z.abs() < 1e-6);
    assert!((out.impulse.y - want).abs() < 1e-6, "{} vs {want}", out.impulse.y);
}

#[test]
fn heave_damping_is_vertical_only() {
    let p = BuoyancyParams {
        heave_damping_ratio: 1.5,
        linear_drag_per_s: 0.0,
        quadratic_cd: 0.0,
        ..BuoyancyParams::default()
    };
    let flat = input(0.001, 0.062, 400.0, 0.0, Vec3::new(2.0, 0.0, -3.0));
    let out = pontoon_impulse(&p, &flat, G, DT);
    assert!(out.impulse.x.abs() < 1e-6);
    assert!(out.impulse.z.abs() < 1e-6);
    // The same pontoon moving down gets less than its buoyancy: the heave term acts on y.
    let still = pontoon_impulse(&p, &input(0.001, 0.062, 400.0, 0.0, Vec3::ZERO), G, DT);
    let down = pontoon_impulse(&p, &input(0.001, 0.062, 400.0, 0.0, Vec3::NEG_Y), G, DT);
    assert!(down.impulse.y > still.impulse.y, "a sinking pontoon is pushed up harder");
    // Linear drag on: horizontal dv is -min(1, k frac dt) v_rel.
    let p = BuoyancyParams { linear_drag_per_s: 2.0, ..p };
    let out = pontoon_impulse(&p, &flat, G, DT);
    let k = 2.0 * out.fraction * DT;
    assert!((out.impulse.x / flat.mass - -k * 2.0).abs() < 1e-6);
    assert!((out.impulse.z / flat.mass - k * 3.0).abs() < 1e-6);
}

#[test]
fn drag_never_reverses_relative_velocity() {
    let base = BuoyancyParams::default();
    let strong = BuoyancyParams {
        heave_damping_ratio: 1.5,
        linear_drag_per_s: 10.0,
        quadratic_cd: 2.0,
        angular_drag_per_s: 10.0,
        ..base
    };
    let r = base.min_radius_m;
    let volume = sphere_volume(r);
    for p in [base, strong] {
        for rho_b in [50.0, 400.0, 1000.0, 3000.0] {
            for speed in [0.001, 0.1, 1.0, 10.0, 100.0] {
                for dir in [Vec3::X, Vec3::NEG_Y, Vec3::Y, Vec3::new(1.0, -2.0, 3.0).normalize()] {
                    let v_rel = dir * speed;
                    let i = input(volume, r, rho_b, 1.0, v_rel);
                    let out = pontoon_impulse(&p, &i, G, DT);
                    let buoyant = p.water_density / rho_b * G * out.fraction * DT;
                    let dv = out.impulse / i.mass - Vec3::Y * buoyant;
                    for (d, v) in dv.to_array().into_iter().zip(v_rel.to_array()) {
                        assert!(d * v <= 1e-6, "rho {rho_b} v {v_rel}: dv {dv} same sign");
                        assert!(d.abs() <= v.abs() * (1.0 + 1e-4) + 1e-6, "rho {rho_b} v {v_rel}: dv {dv}");
                    }
                }
            }
        }
    }
}

#[test]
fn non_finite_depth_gives_zero() {
    let p = BuoyancyParams::default();
    for depth in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let out = pontoon_impulse(&p, &input(0.001, 0.062, 400.0, depth, Vec3::ONE), G, DT);
        assert_eq!(out.impulse, Vec3::ZERO, "{depth}");
        assert!(out.fraction.abs() < 1e-6);
    }
    // Out of the water: no force either.
    let out = pontoon_impulse(&p, &input(0.001, 0.062, 400.0, -1.0, Vec3::ONE), G, DT);
    assert_eq!(out.impulse, Vec3::ZERO);
}

#[test]
fn angular_factor_and_share() {
    let p = BuoyancyParams::default();
    assert!((submerged_share([(1.0, 1.0), (3.0, 0.0)]) - 0.25).abs() < 1e-6);
    assert!(submerged_share([]).abs() < 1e-6);
    assert!((angular_factor(&p, 0.0, DT) - 1.0).abs() < 1e-6);
    assert!((angular_factor(&p, 1.0, DT) - (1.0 - DT)).abs() < 1e-6);
    let p = BuoyancyParams { angular_drag_per_s: 10.0, ..p };
    assert!(angular_factor(&p, 1.0, 1.0).abs() < 1e-6);
}

#[test]
fn radius_from_volume() {
    assert!((pontoon_radius(sphere_volume(0.25), 0.01) - 0.25).abs() < 1e-5);
    assert!((pontoon_radius(1e-9, 0.01) - 0.01).abs() < 1e-6);
}

#[test]
fn tunables_are_buoyancy() {
    assert_eq!(TUNABLES.len(), 6);
    for d in TUNABLES {
        assert!(d.name().starts_with("buoyancy."), "{}", d.name());
    }
}

#[test]
fn a_hull_glides_ahead_and_holds_across() {
    let hull = HullDrag { toward: Vec3::NEG_Z, ahead: 0.1, across: 1.0 };
    let slowed = |v: Vec3, hull| {
        let input = PontoonInput { hull, ..input(1.0, 0.6, 500.0, 5.0, v) };
        pontoon_impulse(&BuoyancyParams::default(), &input, 9.81, 1.0 / 60.0).impulse
    };
    let (box_ahead, ahead) = (slowed(Vec3::NEG_Z, None), slowed(Vec3::NEG_Z, Some(hull)));
    assert!((ahead.z - 0.1 * box_ahead.z).abs() < 1e-3 && box_ahead.z > 0.0, "{ahead} {box_ahead}");
    assert_eq!(slowed(Vec3::X, None), slowed(Vec3::X, Some(hull)));
    assert_eq!(slowed(Vec3::Y, None), slowed(Vec3::Y, Some(hull)));
}
