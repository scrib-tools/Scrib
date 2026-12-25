#![allow(clippy::cast_precision_loss, clippy::float_cmp)] // small counts; exact on purpose
use glam::{DVec3, Quat, Vec2, Vec3, Vec4};
use sf_records::{RecordDb, RecordId};

use super::*;

const FIRE: HeatDef = HeatDef::Plume { radius_m: 0.4, from_m: 1.0, height_m: 1.5, strength: 0.2 };
const LAVA: HeatDef = HeatDef::Layer { depth_m: 0.5, bend_mrad: 4.0, path_m: 10.0 };
const CHOICE: Choice = Choice { max_sources: 8, min_px: 4.0, strength: 1.0, grain: 1.0 };

/// An eye that looks along -Z, 90 degrees high, on a picture of 1000 by 1000.
fn view() -> View {
    let clip = glam::camera::rh::proj::directx::perspective_infinite_reverse(std::f32::consts::FRAC_PI_2, 1.0, 0.1);
    assert!(View::is_perspective(&clip) && !View::is_perspective(&glam::camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 0.1, 10.0)));
    View { right: Vec3::X, up: Vec3::Y, forward: Vec3::NEG_Z, clip_from_view: clip, height_px: 1000.0 }
}

fn one(def: HeatDef, at: Vec3) -> Candidate {
    Candidate { def, at, turn: Quat::IDENTITY, size: 1.0, half: Vec2::splat(5.0), amount: 1.0, seed: 0 }
}

/// How strongly each of `all` is drawn, by its place in `all`.
fn drawn(all: &[Candidate], choice: &Choice) -> Vec<f32> {
    let got = choose(all.iter().copied(), &view(), choice);
    all.iter().map(|c| got.iter().find(|d| d.place.truncate().distance(c.at + Vec3::Y * if matches!(c.def, HeatDef::Plume { .. }) { 1.0 } else { 0.0 }) < 1e-4).map_or(0.0, |d| d.shape.y)).collect()
}

#[test]
fn the_records_are_read_and_a_wrong_number_is_refused() {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    db.define(source, RecordId::new("fire"), FIRE).unwrap();
    let library = Library::of(&db);
    assert_eq!((library.len(), library.get(&RecordId::new("fire")), library.get(&RecordId::new("ice"))), (1, Some(&FIRE), None));
    assert_eq!(ron::from_str::<HeatDef>("Layer(depth_m: 0.5, bend_mrad: 4.0, path_m: 10.0)").unwrap(), LAVA);
    assert_eq!(ron::from_str::<HeatDef>("Plume(radius_m: 1.0, height_m: 2.0, strength: 0.0)").unwrap(), HeatDef::Plume { radius_m: 1.0, from_m: 0.0, height_m: 2.0, strength: 0.0 });
    for wrong in ["Layer(depth_m: 0.0, bend_mrad: 4.0, path_m: 10.0)", "Plume(radius_m: 1.0, height_m: 2.0, strength: -1.0)", "Plume(radius_m: 1.0, height_m: 2.0)"] {
        assert!(ron::from_str::<HeatDef>(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn the_most_visible_come_first() {
    let all = [one(FIRE, Vec3::new(0.0, -1.5, -20.0)), one(FIRE, Vec3::new(1.0, -1.5, -5.0)), one(FIRE, Vec3::new(-1.0, -1.5, -10.0))];
    let far: Vec<f32> = choose(all, &view(), &CHOICE).iter().map(|d| -d.place.z).collect();
    assert_eq!(far, [5.0, 10.0, 20.0]);
    // Strength counts as size does.
    let strong = HeatDef::Plume { radius_m: 0.4, from_m: 1.0, height_m: 1.5, strength: 1.0 };
    let first = choose([all[1], one(strong, Vec3::new(0.0, -1.5, -20.0))], &view(), &Choice { max_sources: 1, ..CHOICE });
    assert_eq!((first.len(), -first[0].place.z), (1, 20.0));
    assert!(choose(all, &view(), &Choice { max_sources: 0, ..CHOICE }).is_empty());
    assert!(choose(all, &view(), &Choice { strength: 0.0, ..CHOICE }).is_empty());
    assert_eq!(choose(std::iter::repeat_n(all[0], 40).enumerate().map(|(i, c)| Candidate { size: 1.0 + i as f32, ..c }), &view(), &Choice { max_sources: 99, ..CHOICE }).len(), MAX_SOURCES);
}

#[test]
fn what_the_picture_does_not_show_is_left_out() {
    for at in [Vec3::new(0.0, 0.0, 10.0), Vec3::new(40.0, 0.0, -10.0), Vec3::new(0.0, 40.0, -10.0), Vec3::new(0.0, 0.0, -2000.0), Vec3::NAN] {
        assert!(choose([one(FIRE, at), one(LAVA, at)], &view(), &CHOICE).is_empty(), "{at}");
    }
    assert!(choose([Candidate { half: Vec2::ZERO, ..one(LAVA, Vec3::new(0.0, -2.0, -10.0)) }], &view(), &CHOICE).is_empty());
    assert_eq!(choose([Candidate { half: Vec2::splat(1e6), ..one(LAVA, Vec3::new(0.0, -2.0, 0.0)) }], &view(), &CHOICE)[0].bounds, Vec4::new(-1.0, -1.0, 1.0, 1.0));
}

/// Two fires in a list of one: as they change places neither is there, and a small step never makes a large one.
#[test]
fn nothing_jumps_as_two_change_places() {
    let list = Choice { max_sources: 1, ..CHOICE };
    let at = |step: i32| drawn(&[one(FIRE, Vec3::new(-1.0, -1.5, -10.0)), one(FIRE, Vec3::new(1.0, -1.5, -7.0 - step as f32 * 0.01))], &list);
    let (mut most, mut before) = (0.0_f32, at(0));
    assert!(before[0] == 0.0 && before[1] > 0.19, "{before:?}");
    for step in 1..600 {
        let now = at(step);
        assert!(now[0] == 0.0 || now[1] == 0.0, "a list of one");
        most = most.max((now[0] - before[0]).abs()).max((now[1] - before[1]).abs());
        before = now;
    }
    assert!(before[0] > 0.19 && before[1] == 0.0, "{before:?}");
    assert!(most < 0.01, "a step of a centimetre changed {most}");
}

/// Nor as one comes into the picture from its edge, or grows past the smallest size.
#[test]
fn nothing_jumps_at_the_edge_or_the_smallest_size() {
    for (list, path) in [
        (Choice { max_sources: 1, ..CHOICE }, (|t: f32| Vec3::new(16.0 - t * 12.0, -1.5, -10.0)) as fn(f32) -> Vec3),
        (CHOICE, |t| Vec3::new(0.0, -1.5, -80.0 + t * 60.0)),
    ] {
        let at = |t: f32| drawn(&[one(FIRE, Vec3::new(-1.0, -1.5, -14.0)), one(FIRE, path(t))], &list);
        let (mut before, mut most) = (at(0.0), 0.0_f32);
        assert!(before[1] == 0.0, "{before:?}");
        for i in 1..=2000 {
            let now = at(i as f32 / 2000.0);
            most = most.max((now[0] - before[0]).abs()).max((now[1] - before[1]).abs());
            before = now;
        }
        assert!(before[1] > 0.19 && most < 0.02, "{before:?} {most}");
    }
}

#[test]
fn the_box_holds_the_hot_air() {
    let b = choose([one(FIRE, Vec3::new(0.0, -1.0, -10.0))], &view(), &CHOICE)[0].bounds;
    // From the flame's tip on the horizon to 1.5 m over it, 0.88 m to each side, seen at the nearest side.
    let (side, up) = (0.88 / 9.12, 1.5 / 9.12);
    assert!((b - Vec4::new(-side, 0.0, side, up)).abs().max_element() < 1e-5, "{b}");
}

/// The closed form against the sum of many slices, for every way a look can lie.
#[test]
fn the_closed_form_is_the_integral() {
    let sum = |eye: Vec3, look: Vec3, solid: f32, half: Vec2, depth: f64| {
        let n = 400_000;
        let step = f64::from(solid) / f64::from(n);
        (0..n).map(|i| {
            let p = eye.as_dvec3() + look.as_dvec3() * ((f64::from(i) + 0.5) * step);
            let inside = p.x.abs() < f64::from(half.x) && p.z.abs() < f64::from(half.y) && p.y > 0.0 && p.y < f64::from(layer::TOP) * depth;
            if inside { (-p.y / depth).exp() * step } else { 0.0 }
        }).sum::<f64>()
    };
    let endless = Vec2::splat(1e6);
    for (what, eye, look, solid, half) in [
        ("level: a == b", Vec3::new(0.0, 0.3, 0.0), Vec3::NEG_Z, 30.0, endless),
        ("almost level", Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.0, -0.0001, -1.0), 30.0, endless),
        ("down to the ground", Vec3::new(0.0, 1.7, 0.0), Vec3::new(0.0, -0.1, -1.0), 17.0, endless),
        ("the eye in it, up", Vec3::new(0.0, 0.2, 0.0), Vec3::new(0.0, 0.3, -1.0), 200.0, endless),
        ("the eye in it, straight up", Vec3::new(0.0, 0.2, 0.0), Vec3::Y, 50.0, endless),
        ("over an area", Vec3::new(1.0, 1.7, 20.0), Vec3::new(0.05, -0.06, -1.0), 100.0, Vec2::new(4.0, 6.0)),
        ("a wall in the middle of it", Vec3::new(1.0, 1.7, 20.0), Vec3::new(0.05, -0.06, -1.0), 19.0, Vec2::new(4.0, 6.0)),
        ("past it", Vec3::new(30.0, 1.7, 20.0), Vec3::NEG_Z, 100.0, Vec2::new(4.0, 6.0)),
        ("a wall before it", Vec3::new(0.0, 1.7, 20.0), Vec3::NEG_Z, 5.0, Vec2::new(4.0, 6.0)),
    ] {
        let look = look.normalize();
        let (closed, slices) = (f64::from(layer::heat_along(eye, look, solid, half, 0.5)), sum(eye, look, solid, half, 0.5));
        assert!((closed - slices).abs() < 2e-3 * slices.max(0.1), "{what}: {closed} {slices}");
    }
    // Either way along the same look is the same heat, and there is no step where the series takes over.
    assert_eq!(layer::heat(0.2, 0.9, 5.0, 0.5), layer::heat(0.9, 0.2, 5.0, 0.5));
    let (below, above) = (layer::heat(0.0, 0.004_999, 1.0, 0.5), layer::heat(0.0, 0.005_001, 1.0, 0.5));
    assert!((below - above).abs() < 2e-5, "{below} {above}");
    // 63 % after `path_m`.
    assert!((layer::share(10.0, 10.0) - 0.632).abs() < 1e-3);
}

/// Nothing depends on where in the world the eye is: the same two places, 40 km out, are the same to the bit.
#[test]
fn far_from_the_origin_is_the_same() {
    let from = |eye: DVec3| choose([one(FIRE, (eye + DVec3::new(0.5, -1.5, -8.0) - eye).as_vec3()), one(LAVA, (eye + DVec3::new(0.0, -1.5, -20.0) - eye).as_vec3())], &view(), &CHOICE);
    assert_eq!(from(DVec3::ZERO), from(DVec3::new(40_000.0, 50.0, -40_000.0)));
    assert_eq!(from(DVec3::ZERO).len(), 2);
}

#[test]
fn the_settings_reach_what_is_drawn() {
    let fire = [one(FIRE, Vec3::new(0.0, -1.5, -8.0))];
    let of = |choice: Choice| choose(fire, &view(), &choice)[0].shape;
    let plain = of(CHOICE);
    assert_eq!(of(Choice { strength: 2.0, ..CHOICE }).y, plain.y * 2.0);
    assert_eq!(of(Choice { grain: 2.0, ..CHOICE }).z, plain.z * 0.5);
    assert!(choose(fire, &view(), &Choice { min_px: 60.0, ..CHOICE }).is_empty());
    // Far away the noise is no finer than the picture.
    let far = choose([one(FIRE, Vec3::new(0.0, -1.5, -40.0))], &view(), &CHOICE)[0].shape;
    assert!(far.z < plain.z);
}

const STEADY: Steady = Steady { fade_s: 0.5, keep: 0.25 };
/// A sixtieth of a second, and how much a source comes or goes in it.
const FRAME: f32 = 1.0 / 60.0;
const STEP: f32 = 0.2 * FRAME / 0.5 + 1e-4;

/// One more frame of the list `held`: how strongly each of `all` is drawn, by its place in `all` (which is its seed).
fn frame(held: &mut Held, all: &[Candidate], choice: &Choice, steady: Steady) -> Vec<f32> {
    let all: Vec<Candidate> = all.iter().zip(0..).map(|(c, seed)| Candidate { seed, ..*c }).collect();
    let got = held.choose(all.iter().copied(), &view(), choice, steady, FRAME);
    assert!(got.len() <= choice.max_sources, "{} in a list of {}", got.len(), choice.max_sources);
    all.iter().map(|c| got.iter().find(|d| d.place.truncate().distance(c.at + Vec3::Y) < 1e-4).map_or(0.0, |d| d.shape.y)).collect()
}

/// `n` fires side by side, each as far as `far` says.
fn row(n: u16, far: impl Fn(u16) -> f32) -> Vec<Candidate> {
    (0..n).map(|i| one(FIRE, Quat::from_rotation_y((f32::from(i) - f32::from(n - 1) * 0.5) * 0.05) * Vec3::new(0.0, -1.0, -far(i)))).collect()
}

fn largest_change(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

/// More equal fires than the list holds: as many are there as it holds, and though each is now a little nearer, now a little farther
/// than the others, always the same ones.
#[test]
fn of_a_ring_of_equal_fires_the_same_ones_stay() {
    let (mut held, mut before, mut first) = (Held::default(), vec![0.0; 12], Vec::new());
    for i in 0..600_u16 {
        let now = frame(&mut held, &row(12, |k| 10.0 + 0.5 * (f32::from(i) * 0.1 + f32::from(k)).sin()), &CHOICE, STEADY);
        if i > 0 {
            assert!(largest_change(&now, &before) < STEP, "{i}: {before:?} {now:?}");
        }
        if i == 60 {
            first = now.clone();
            assert_eq!(first.iter().filter(|s| (**s - 0.2).abs() < 1e-4).count(), 8, "{first:?}");
        }
        assert!(i < 60 || now == first, "{i}: {first:?} {now:?}");
        before = now;
    }
}

/// One that becomes much more visible gets the place of another: that one goes first, then it comes.
#[test]
fn a_place_changes_hands_over_time_and_only_for_much() {
    let list = Choice { max_sources: 1, ..CHOICE };
    let at = |far: f32| [one(FIRE, Vec3::new(-1.0, -1.0, -10.0)), one(FIRE, Vec3::new(1.0, -1.0, -far))];
    let mut held = Held::default();
    let mut before = frame(&mut held, &at(14.0), &list, STEADY);
    assert!(before[0] > 0.199 && before[1] == 0.0, "{before:?}");
    for _ in 0..120 {
        assert_eq!(frame(&mut held, &at(9.0), &list, STEADY), before, "a tenth nearer is not enough");
    }
    let mut frames = 0;
    while before[1] < 0.199 {
        let now = frame(&mut held, &at(6.0), &list, STEADY);
        assert!((now[0] == 0.0 || now[1] == 0.0) && largest_change(&now, &before) < STEP, "{before:?} {now:?}");
        (before, frames) = (now, frames + 1);
        assert!(frames < 100, "{before:?}");
    }
    assert!(frames > 55, "half a second each, took {frames}");
    (0..5).for_each(|_| before = frame(&mut held, &at(6.0), &list, STEADY));
    // Nor does the first get it back for a little.
    for _ in 0..60 {
        assert_eq!(frame(&mut held, &at(10.5), &list, STEADY), before);
    }
}

/// One that waited comes over time when a place gets free. What is not seen is forgotten: it is there at once when it comes back.
#[test]
fn what_is_gone_is_forgotten() {
    let list = Choice { max_sources: 1, ..CHOICE };
    let (near, far) = (one(FIRE, Vec3::new(0.0, -1.0, -5.0)), one(FIRE, Vec3::new(1.0, -1.0, -14.0)));
    let behind = one(FIRE, Vec3::new(0.0, -1.0, 10.0));
    let mut held = Held::default();
    assert_eq!(frame(&mut held, &[near, far], &list, STEADY)[1], 0.0);
    let comes = frame(&mut held, &[behind, far], &list, STEADY)[1];
    assert!(comes > 0.0 && comes < STEP, "{comes}");
    assert_eq!(frame(&mut held, &[behind, behind], &list, STEADY), [0.0, 0.0]);
    assert!(frame(&mut held, &[behind, far], &list, STEADY)[1] > 0.199);
}

/// The setting lowered while all are there: the list is never longer than it says.
#[test]
fn a_shorter_list_counts_at_once() {
    let (mut held, all) = (Held::default(), row(8, |i| 8.0 + f32::from(i)));
    assert!(frame(&mut held, &all, &CHOICE, STEADY).iter().all(|s| *s > 0.199));
    let now = frame(&mut held, &all, &Choice { max_sources: 3, ..CHOICE }, STEADY);
    assert!(now[..3].iter().all(|s| *s > 0.199) && now[3..].iter().all(|s| *s == 0.0), "{now:?}");
}
