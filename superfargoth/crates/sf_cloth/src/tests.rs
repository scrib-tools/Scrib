use glam::{Vec2, Vec3};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables::{Tunables, Value};

use super::*;

/// Four made-up kinds, the first word for word the example of `cloth.md`. Every value a guess.
const KINDS: &str = r#"[
  define(kind: "sf.cloth.kind", id: "pennon", value: (
    size_m: (1.5, 1.0),        // width, drop. Left out: the cloth is a piece of a model, its size comes from there
    held: (edges: [Left]),     // Left | Right | Top | Bottom; points: [(u, v)] for corners and lashings
    weight_kg_m2: 0.12,        // Guess
    stiffness: 0.1,            // 0 silk, 1 a board. Guess
    air_grip: 0.2,             // drag coefficient. Guess
    flutter_deg: 35,           // Guess
    light_through: 0.3,        // Guess
    touch: true,
    wind_height_m: 5,
  )),
  define(kind: "sf.cloth.kind", id: "hanging", value: (
    size_m: (0.8, 2.0), held: (edges: [Top]), weight_kg_m2: 0.4, air_grip: 1.2, flutter_deg: 20, wind_height_m: 3,
  )),
  define(kind: "sf.cloth.kind", id: "wall", value: (
    size_m: (3.0, 2.0), held: (edges: [Left, Right, Top, Bottom]), weight_kg_m2: 0.6, air_grip: 1.2, flutter_deg: 25, billow: 0.1,
    wind_height_m: 1.5,
  )),
  define(kind: "sf.cloth.kind", id: "three_corners", value: (
    size_m: (4.0, 3.0), held: (points: [(0, 0), (1, 0), (0, 1)]), weight_kg_m2: 0.5, air_grip: 1.2, flutter_deg: 25, billow: 0.1,
    wind_height_m: 6,
  )),
]"#;
const NAMES: [&str; 4] = ["pennon", "hanging", "wall", "three_corners"];
const SPEEDS: [f32; 9] = [0.0, 0.5, 1.5, 3.0, 5.0, 8.0, 12.0, 20.0, 40.0];

fn read(texts: &[&str]) -> (RecordDb, Vec<String>) {
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let mut errors = Vec::new();
    for text in texts {
        errors.extend(apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap().errors.iter().map(ToString::to_string));
    }
    (db, errors)
}

pub(crate) fn kind(name: &str) -> ClothKind {
    read(&[KINDS]).0.get::<ClothKind>(&RecordId::new(name)).unwrap().clone()
}

fn pack(kind: &ClothKind) -> ClothParams {
    ClothParams::new(kind, kind.size_m.unwrap(), &BendSettings::default())
}

/// A wind of `speed` blowing towards `degrees` around +Y from +X, at `time_s`.
pub(crate) fn air(speed: f32, degrees: f32, time_s: f32) -> ClothAir {
    let a = degrees.to_radians();
    ClothAir { wind: Vec3::new(a.cos(), 0.0, -a.sin()) * speed, strength: 1.0, time_s, seed: 0.3 }
}

pub(crate) fn front() -> ClothFrame {
    ClothFrame::upright(0.0)
}

pub(crate) fn uvs(n: u16) -> impl Iterator<Item = Vec2> {
    let share = move |i: u16| f32::from(i) / f32::from(n);
    (0..=n).flat_map(move |i| (0..=n).map(move |j| Vec2::new(share(i), share(j))))
}

/// The airs a check walks through: every speed, eight directions, three times.
fn airs() -> impl Iterator<Item = ClothAir> {
    let times = [0.0, 1.37, 2900.6];
    SPEEDS.into_iter().flat_map(move |s| (0..8u8).flat_map(move |d| times.map(|t| air(s, f32::from(d) * 45.0 + 10.0, t))))
}

/// The farthest any point of the cloth is between two airs (m).
fn apart(p: &ClothParams, a: &ClothAir, b: &ClothAir) -> f32 {
    uvs(8).map(|uv| (bend(p, uv, &front(), a) - bend(p, uv, &front(), b)).length()).fold(0.0, f32::max)
}

/// The angle from straight down of the line from the hold to the free end, averaged over 40 s, degrees.
fn angle(p: &ClothParams, from: Vec2, to: Vec2, speed: f32, degrees: f32) -> f32 {
    let mut sum = Vec3::ZERO;
    for i in 0..400u16 {
        let air = air(speed, degrees, f32::from(i) * 0.1);
        sum += bend(p, to, &front(), &air) - bend(p, from, &front(), &air);
    }
    sum.angle_between(Vec3::NEG_Y).to_degrees()
}

#[test]
#[allow(clippy::float_cmp)] // read as written
fn kinds_read() {
    let (db, errors) = read(&[KINDS]);
    assert!(errors.is_empty(), "{errors:?}");
    let mut library = Library::default();
    assert_eq!(library.refill(&db), Vec::<String>::new());
    assert_eq!(library.len(), 4);
    let flag = library.get(&RecordId::new("Pennon")).unwrap();
    assert_eq!((flag.size_m, flag.weight_kg_m2, flag.touch, flag.billow), (Some((1.5, 1.0)), 0.12, true, 0.0));
    assert_eq!(NAMES.map(|n| kind(n).held.hold().unwrap()), [Hold::Left, Hold::Top, Hold::Tight, Hold::Tight]);
}

/// What holds a cloth decides its shape, also when it is only points; what can't hold it is told.
#[test]
fn what_holds_it_gives_the_shape() {
    use Edge::{Bottom, Left, Right, Top};
    let hold = |edges: &[Edge], points: &[(f32, f32)]| Held { edges: edges.to_vec(), points: points.to_vec() }.hold();
    assert_eq!(hold(&[], &[(0.0, 0.0), (0.0, 1.0)]), Ok(Hold::Left), "a flag on two rings");
    assert_eq!(hold(&[], &[(1.0, 0.2), (1.0, 0.8), (1.0, 0.5)]), Ok(Hold::Right));
    assert_eq!(hold(&[], &[(0.0, 0.0), (0.5, 0.0), (1.0, 0.0)]), Ok(Hold::Top), "a banner on three rings");
    assert_eq!(hold(&[Top], &[(1.0, 0.0)]), Ok(Hold::Top));
    assert_eq!(hold(&[Top], &[(1.0, 1.0)]), Ok(Hold::Tight));
    assert_eq!(hold(&[Left, Top], &[]), Ok(Hold::Tight));
    assert_eq!(hold(&[], &[(0.0, 0.0), (1.0, 1.0)]), Ok(Hold::Tight));
    assert!(hold(&[], &[]).unwrap_err().contains("held by nothing"));
    assert!(hold(&[], &[(0.0, 0.0)]).unwrap_err().contains("one point"));
    assert!(hold(&[], &[(0.0, 0.0), (0.0, 0.0)]).is_ok_and(|h| h == Hold::Tight), "one place twice holds no edge");
    assert!(hold(&[Bottom], &[]).unwrap_err().contains("Top"));
    assert_eq!(hold(&[Right, Right], &[]), Ok(Hold::Right));
}

#[test]
fn bad_values_are_told_and_the_last_good_stays() {
    let cases = [
        ("weight_kg_m2: 0.12", "weight_kg_m2: 0", "weight_kg_m2 is 0"),
        ("weight_kg_m2: 0.12", "weight_kg_m2: NaN", "weight_kg_m2 is NaN"),
        ("size_m: (1.5, 1.0)", "size_m: (0, 1.0)", "size_m, width"),
        ("stiffness: 0.1", "stiffness: 2", "stiffness is 2"),
        ("air_grip: 0.2", "air_grip: -1", "air_grip"),
        ("flutter_deg: 35", "flutter_deg: 80", "flutter_deg is 80"),
        ("light_through: 0.3", "light_through: 1.5", "light_through"),
        ("touch: true", "billow: 0.05", "tight cloth"),
        ("edges: [Left]", "points: [(0, 0), (0, 2)]", "held point's v"),
        ("edges: [Left]", "edges: []", "held by nothing"),
        ("wind_height_m: 5", "wind_height_m: -1", "wind_height_m"),
    ];
    let mut library = Library::default();
    library.refill(&read(&[KINDS]).0);
    for (good, bad, why) in cases {
        let text = KINDS.replacen(good, bad, 1);
        assert_ne!(text, KINDS, "{good}");
        let said = library.refill(&read(&[&text]).0);
        assert!(said.len() == 1 && said[0].contains(why) && said[0].contains("pennon") && said[0].contains("stays"), "{bad}: {said:?}");
        assert_eq!(**library.get(&RecordId::new("pennon")).unwrap(), kind("pennon"));
    }
    let nine = [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8].map(|v: f32| format!("(0, {v})")).join(", ");
    let said = Library::default().refill(&read(&[&KINDS.replacen("edges: [Left]", &format!("points: [{nine}]"), 1)]).0);
    assert!(said[0].contains("9 points: 8 at most"), "{said:?}");
    let errors = read(&[&KINDS.replacen("touch: true", "tuoch: true", 1)]).1;
    assert!(errors.len() == 1 && errors[0].contains("tuoch"), "{errors:?}");
}

#[test]
fn held_places_never_move() {
    let place = |name: &str, uv: Vec2| {
        let (w, h) = kind(name).size_m.unwrap();
        Vec3::new(uv.x * w, -uv.y * h, 0.0)
    };
    let mut held: Vec<(&str, Vec2)> = Vec::new();
    for i in 0..=10u8 {
        let t = f32::from(i) / 10.0;
        held.extend([("pennon", Vec2::new(0.0, t)), ("hanging", Vec2::new(t, 0.0))]);
        held.extend([Vec2::new(t, 0.0), Vec2::new(t, 1.0), Vec2::new(0.0, t), Vec2::new(1.0, t)].map(|uv| ("wall", uv)));
    }
    held.extend([Vec2::ZERO, Vec2::X, Vec2::Y].map(|uv| ("three_corners", uv)));
    for name in NAMES {
        let p = pack(&kind(name));
        for air in airs() {
            for (_, uv) in held.iter().filter(|h| h.0 == name) {
                let off = (bend(&p, *uv, &front(), &air) - place(name, *uv)).length();
                assert!(off < 1e-5, "{name} {uv} moved {off} m in {air:?}");
            }
        }
    }
    // The other side: the same cloth from its right edge.
    let right = ClothKind { held: Held { edges: vec![Edge::Right], points: vec![] }, ..kind("pennon") };
    let p = pack(&right);
    for air in airs() {
        assert!((bend(&p, Vec2::new(1.0, 0.4), &front(), &air) - Vec3::new(1.5, -0.4, 0.0)).length() < 1e-5);
    }
}

/// Along both families of threads, at any wind, waves and folds included.
#[test]
fn threads_keep_their_length() {
    const N: u16 = 200;
    let at = |i: u16| f32::from(i) / f32::from(N);
    for name in NAMES {
        let k = kind(name);
        let p = pack(&k);
        let (w, h) = k.size_m.unwrap();
        let (mut shortest, mut longest) = (f32::MAX, 0.0f32);
        for air in airs() {
            for line in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let length = |uv: &dyn Fn(f32) -> Vec2, flat: f32| {
                    let points: Vec<Vec3> = (0..=N).map(|i| bend(&p, uv(at(i)), &front(), &air)).collect();
                    points.windows(2).map(|s| (s[1] - s[0]).length()).sum::<f32>() / flat
                };
                for share in [length(&|t| Vec2::new(t, line), w), length(&|t| Vec2::new(line, t), h)] {
                    shortest = shortest.min(share);
                    longest = longest.max(share);
                }
            }
        }
        println!("{name}: threads {shortest:.4} to {longest:.4} of their length");
        assert!(shortest > 0.97 && longest < 1.04, "{name}: {shortest} to {longest}");
    }
}

#[test]
fn wind_lifts_and_weight_holds_down() {
    let flag = kind("pennon");
    let banner = kind("hanging");
    let ends = |k: &ClothKind| if k.held.edges == [Edge::Left] { (Vec2::ZERO, Vec2::X) } else { (Vec2::ZERO, Vec2::Y) };
    for (k, degrees) in [(&flag, 0.0), (&banner, 90.0)] {
        let (from, to) = ends(k);
        let mut before = -1.0;
        for speed in [0.0, 1.5, 3.0, 5.0, 8.0, 12.0, 20.0] {
            let light = angle(&pack(k), from, to, speed, degrees);
            let heavy = angle(&pack(&ClothKind { weight_kg_m2: 4.0 * k.weight_kg_m2, ..k.clone() }), from, to, speed, degrees);
            println!("{:?} {speed} m/s: {light:.1} deg, four times as heavy {heavy:.1} deg", k.held.edges);
            // A flag's calm folds lean it a little out, so it starts from there.
            assert!(light > before - 1.0, "{speed} m/s");
            assert!(speed < 3.0 || heavy < light - 2.0, "{speed} m/s: {light} against {heavy}");
            before = light;
        }
        assert!(before > 60.0);
    }
    // The balance itself, without wave and fold. A flag: tan = push / weight. A banner: sin / cos^2 = push / weight.
    let still = |k: &ClothKind| ClothKind { flutter_deg: 0.0, ..k.clone() };
    let plain = BendSettings { fold_deg: 0.0, ..BendSettings::default() };
    let load = |k: &ClothKind, speed: f32| 0.5 * 1.225 * k.air_grip * speed * speed / (k.weight_kg_m2 * 9.81);
    for speed in [1.0, 4.0, 9.0] {
        let lean = |k: &ClothKind, degrees| {
            let p = ClothParams::new(&still(k), k.size_m.unwrap(), &plain);
            let (from, to) = ends(k);
            angle(&p, from, to, speed, degrees).to_radians()
        };
        let a = lean(&flag, 0.0);
        assert!((a.tan() / load(&flag, speed) - 1.0).abs() < 0.01, "{speed}");
        let b = lean(&banner, 90.0);
        assert!((b.sin() / b.cos().powi(2) / load(&banner, speed) - 1.0).abs() < 0.01, "{speed}");
    }
    // A breeze from behind bulges a wall forward, one from the front back, more when it blows harder.
    let p = pack(&kind("wall"));
    let deep = |speed, degrees| bend(&p, Vec2::splat(0.5), &front(), &air(speed, degrees, 0.0)).z;
    assert!(deep(8.0, 270.0) > 0.1 && deep(8.0, 90.0) < -0.1 && deep(8.0, 270.0) > deep(2.0, 270.0) + 0.03);
}

/// Still air: it hangs, and nothing moves at all. So it does at strength 0 in any wind.
#[test]
fn calm_hangs_still() {
    let hangs = |air: &ClothAir| {
        for name in NAMES {
            let p = pack(&kind(name));
            let first = ClothAir { time_s: 0.0, ..*air };
            for uv in uvs(8) {
                assert_eq!(bend(&p, uv, &front(), air), bend(&p, uv, &front(), &first), "{name} moves");
            }
        }
        let banner = pack(&kind("hanging"));
        assert!((bend(&banner, Vec2::new(0.5, 1.0), &front(), air) - Vec3::new(0.4, -2.0, 0.0)).length() < 1e-4);
        assert!(bend(&pack(&kind("wall")), Vec2::splat(0.5), &front(), air).z.abs() < 1e-6);
        // The flag: near the pole, its free end well below, in folds that are not all in one line.
        let flag = pack(&kind("pennon"));
        let end = bend(&flag, Vec2::X, &front(), air);
        assert!(end.y < -1.2 && Vec2::new(end.x, end.z).length() < 0.6, "{end}");
        let points: Vec<Vec3> = (0..=40u8).map(|i| bend(&flag, Vec2::new(f32::from(i) / 40.0, 0.0), &front(), air)).collect();
        let wide = |axis: fn(&Vec3) -> f32| points.iter().map(axis).fold(f32::MIN, f32::max) - points.iter().map(axis).fold(f32::MAX, f32::min);
        assert!(wide(|p| p.x) > 0.05 && wide(|p| p.z) > 0.05, "{} x {}", wide(|p| p.x), wide(|p| p.z));
    };
    for time in [0.0, 0.4, 77.7, 3599.0] {
        hangs(&air(0.0, 0.0, time));
        hangs(&ClothAir { strength: 0.0, ..air(25.0, 140.0, time) });
    }
    // A level cloth sags in calm: down, whichever way its front looks.
    let mut awning = kind("wall");
    awning.held.edges = vec![Edge::Left, Edge::Right];
    let p = pack(&awning);
    let sags = |normal: Vec3| bend(&p, Vec2::splat(0.5), &ClothFrame { across: Vec3::X, down: normal.cross(Vec3::X) * -1.0, normal }, &air(0.0, 0.0, 0.0)).y;
    assert!(sags(Vec3::Y) < -0.05 && (sags(Vec3::Y) - sags(Vec3::NEG_Y)).abs() < 1e-5);
}

/// Walks the air from `from` to `to` in `steps` and looks into its largest step: one that is a slope falls apart into small ones, a
/// jump stays one. Returns the largest step (m).
fn no_jump(p: &ClothParams, from: f32, to: f32, steps: u16, air_at: impl Fn(f32) -> ClothAir) -> f32 {
    let largest = |from: f32, to: f32, steps: u16| {
        let at = |i: u16| from + (to - from) * f32::from(i) / f32::from(steps);
        (0..steps).map(|i| (apart(p, &air_at(at(i)), &air_at(at(i + 1))), at(i), at(i + 1))).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
    };
    let (step, a, b) = largest(from, to, steps);
    let (finer, ..) = largest(a, b, 8);
    assert!(finer < 1e-3 || finer < 0.3 * step, "a jump of {finer} m between {a} and {b} (size {:?})", p.size);
    step
}

/// The wind turns all round, comes up from nothing, passes through nothing to the other side: a small step of it moves the cloth a
/// small step.
#[test]
fn no_jump_in_direction_or_speed() {
    for name in NAMES {
        let p = pack(&kind(name));
        for speed in [0.3, 1.0, 3.0, 8.0, 25.0] {
            for time in [0.0, 5.3] {
                let worst = no_jump(&p, 0.0, 360.0, 720, |degrees| air(speed, degrees, time));
                // A banner edge-on to a storm swings from one side to the other within ten degrees: steep, but no jump.
                assert!(worst < if speed > 10.0 { 0.2 } else { 0.1 }, "{name} at {speed} m/s: {worst} m for half a degree");
            }
        }
        for degrees in [0.0, 45.0, 90.0, 200.0] {
            for time in [0.0, 5.3, 1801.7] {
                // Through nothing to the other side.
                let worst = no_jump(&p, -30.0, 30.0, 3000, |speed| air(speed, degrees, time));
                assert!(worst < 0.05, "{name}: {worst} m for 0.02 m/s at {degrees} deg");
            }
        }
        // Around nothing, any direction: as good as calm.
        for degrees in 0..36u8 {
            let off = apart(&p, &air(0.0, 0.0, 9.0), &air(0.01, f32::from(degrees) * 10.0, 9.0));
            assert!(off < 1e-3, "{name}: {off} m in a breath");
        }
    }
}

/// Also straight up and straight down: a cloth over a vent.
#[test]
fn wind_from_below_and_above_is_no_trouble() {
    for name in NAMES {
        let p = pack(&kind(name));
        let blown = |y: f32, x: f32| ClothAir { wind: Vec3::new(x, y, 0.0), ..air(0.0, 0.0, 3.0) };
        for x in [0.0, 1e-4, 0.5] {
            for i in -100..100i16 {
                let blown = blown(f32::from(i) * 0.3, x);
                for uv in uvs(4) {
                    assert!(bend(&p, uv, &front(), &blown).is_finite() && surface(&p, uv.extend(0.0), &front(), &blown).1.is_finite());
                }
            }
            no_jump(&p, -30.0, 30.0, 2000, |y| blown(y, x));
        }
    }
}

#[test]
fn a_flag_swings_all_round_its_pole() {
    let p = pack(&kind("pennon"));
    for i in 0..24u8 {
        let degrees = f32::from(i) * 15.0;
        let mut mean = Vec3::ZERO;
        for t in 0..100u8 {
            mean += bend(&p, Vec2::X, &front(), &air(10.0, degrees, f32::from(t) * 0.31)) / 100.0;
        }
        let wind = air(1.0, degrees, 0.0).wind;
        let level = Vec3::new(mean.x, 0.0, mean.z);
        assert!(level.length() > 1.2 && level.normalize().dot(wind) > 0.99, "{degrees}: {mean} in {wind}");
    }
}

/// The wave's pace (turns back and forth a second) and size (m, root mean square) of the free end over 20 s.
fn pace_and_size(p: &ClothParams, uv: Vec2, speed: f32, degrees: f32) -> (f32, f32) {
    let ends: Vec<Vec3> = (0..4000u16).map(|i| bend(p, uv, &front(), &air(speed, degrees, f32::from(i) * 0.005))).collect();
    let mean = ends.iter().sum::<Vec3>() / 4000.0;
    let widest = ends.iter().map(|e| *e - mean).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap().normalize();
    let sway: Vec<f32> = ends.iter().map(|e| (*e - mean).dot(widest)).collect();
    let turns = sway.windows(2).filter(|s| s[0] < 0.0 && s[1] >= 0.0).count();
    #[expect(clippy::cast_precision_loss, reason = "a small count")]
    let pace = turns as f32 / 20.0;
    (pace, (sway.iter().map(|s| s * s).sum::<f32>() / 4000.0).sqrt())
}

#[test]
fn more_wind_waves_quicker_and_stronger() {
    for (name, uv, degrees) in [("pennon", Vec2::X, 0.0), ("hanging", Vec2::Y, 90.0), ("wall", Vec2::splat(0.4), 270.0), ("three_corners", Vec2::ONE, 270.0)] {
        let p = pack(&kind(name));
        let rows: Vec<(f32, f32)> = [0.7, 3.0, 8.0, 18.0].map(|s| pace_and_size(&p, uv, s, degrees)).to_vec();
        println!("{name}: per second and m at 0.7, 3, 8, 18 m/s: {rows:.3?}");
        assert!(rows.windows(2).all(|r| r[1].0 >= r[0].0) && rows[3].0 > 2.0 * rows[1].0, "{name}: {rows:?}");
        // The way a second (pace x size) is what the eye takes for strength: the quick wave is short, so it moves the end less far.
        assert!(rows.windows(2).all(|r| r[1].0 * r[1].1 > r[0].0 * r[0].1) && rows[1].1 > rows[0].1, "{name}: {rows:?}");
    }
}

/// The shader clock starts again at 0 every hour: the same shape, at any wind.
#[test]
fn the_hour_is_seamless() {
    for name in NAMES {
        let p = pack(&kind(name));
        for speed in SPEEDS {
            let off = apart(&p, &air(speed, 30.0, 0.0), &air(speed, 30.0, TIME_WRAP_S));
            assert!(off < 2e-3, "{name} at {speed} m/s: {off} m");
            // And late in the hour time still runs smoothly.
            let step = apart(&p, &air(speed, 30.0, 3590.0), &air(speed, 30.0, 3590.0 + 1.0 / 256.0));
            assert!(step < 0.05, "{name} at {speed} m/s: {step} m in 4 ms");
        }
        for hz in p.hertz.truncate().to_array() {
            let cycles = hz * TIME_WRAP_S;
            assert!(hz > 0.0 && (cycles - cycles.round()).abs() <= cycles * f32::EPSILON);
        }
    }
}

#[test]
fn two_seeds_are_out_of_step() {
    for name in NAMES {
        let p = pack(&kind(name));
        for (a, b) in [(0.1, 0.2), (0.0, 0.5), (0.71, 0.93)] {
            let far = (0..50u8)
                .map(|t| {
                    let air = air(7.0, 60.0, f32::from(t) * 0.2);
                    apart(&p, &ClothAir { seed: a, ..air }, &ClothAir { seed: b, ..air })
                })
                .sum::<f32>()
                / 50.0;
            assert!(far > 0.01, "{name}: seeds {a} and {b} are {far} m apart");
        }
        // 0 and 1 are one seed.
        assert!(apart(&p, &ClothAir { seed: 0.0, ..air(7.0, 60.0, 1.0) }, &ClothAir { seed: 1.0, ..air(7.0, 60.0, 1.0) }) < 1e-4);
    }
}

/// Unit length, square to the sheet, and the offset goes along it.
#[test]
fn normals_stand_on_the_sheet() {
    for name in NAMES {
        let p = pack(&kind(name));
        for air in airs() {
            for uv in uvs(6) {
                let (at, normal) = surface(&p, uv.extend(0.0), &front(), &air);
                assert!((normal.length() - 1.0).abs() < 1e-4, "{name} {uv} {air:?}: {normal}");
                assert!((surface(&p, uv.extend(0.02), &front(), &air).0 - at - normal * 0.02).length() < 1e-5);
            }
        }
        if name != "pennon" {
            let (_, normal) = surface(&p, Vec3::new(0.4, 0.4, 0.0), &front(), &air(0.0, 0.0, 0.0));
            assert!((normal - Vec3::Z).length() < 1e-3, "{name} looks to its front: {normal}");
        }
    }
    // A flag streaming to its rest side looks to its front too.
    let (_, normal) = surface(&pack(&ClothKind { flutter_deg: 0.0, ..kind("pennon") }), Vec3::splat(0.5), &front(), &air(20.0, 0.0, 0.0));
    assert!(normal.z > 0.95, "{normal}");
}

#[test]
fn the_mesh_fits_its_kind() {
    let settings = BendSettings::default();
    for name in NAMES {
        let cloth_kind = kind(name);
        let (width, drop) = cloth_kind.size_m.unwrap();
        let mesh = ClothMesh::new(&cloth_kind, &settings).unwrap();
        println!("{name}: {:?} cells", mesh.cells);
        let count = mesh.positions.len();
        assert_eq!(count, ((mesh.cells[0] + 1) * (mesh.cells[1] + 1)) as usize);
        assert!(mesh.normals.len() == count && mesh.uvs.len() == count && mesh.cloth.len() == count);
        assert_eq!(mesh.indices.len(), (mesh.cells[0] * mesh.cells[1] * 6) as usize);
        for (at, cloth) in mesh.positions.iter().zip(&mesh.cloth) {
            assert!((at[0] - cloth[0] * width).abs() < 1e-5 && (at[1] + cloth[1] * drop).abs() < 1e-5 && at[2].abs() + cloth[2].abs() < 1e-6);
        }
        let mut area = 0.0;
        for corners in mesh.indices.chunks(3) {
            let [a, b, c] = [corners[0], corners[1], corners[2]].map(|i| Vec3::from(mesh.positions[i as usize]));
            let face = (b - a).cross(c - a);
            assert!(face.z > 0.0, "every face looks to the front");
            area += 0.5 * face.z;
        }
        assert!((area - width * drop).abs() < 1e-3 * area);
        // Fine enough: some cells for each of the shortest waves.
        let params = pack(&cloth_kind);
        #[expect(clippy::cast_precision_loss, reason = "a few hundred")]
        let cell = (width / mesh.cells[0] as f32).max(drop / mesh.cells[1] as f32);
        assert!(params.shortest_wave_m() / cell > 11.9);
    }
    assert_eq!(ClothMesh::new(&ClothKind { size_m: None, ..kind("wall") }, &settings), None, "a piece of a model has its own mesh");
    let huge = ClothMesh::new(&ClothKind { size_m: Some((100.0, 0.05)), ..kind("pennon") }, &settings).unwrap();
    assert!(huge.cells[0] <= 64 && huge.cells[1] >= 4, "{:?}", huge.cells);
}

#[test]
fn nothing_leaves_the_reach() {
    let right = ClothKind { held: Held { edges: vec![Edge::Right], points: vec![] }, ..kind("pennon") };
    for k in NAMES.map(kind).iter().chain([&right]) {
        let p = pack(k);
        let reach = reach(k, k.size_m.unwrap(), &BendSettings::default());
        let center = Vec3::new(reach.center_m.0, -reach.center_m.1, 0.0);
        let mut farthest = 0.0f32;
        for air in airs() {
            for uv in uvs(8) {
                farthest = farthest.max((bend(&p, uv, &front(), &air) - center).length());
            }
        }
        assert!(farthest <= reach.radius_m + 1e-4 && farthest > 0.8 * reach.radius_m, "{:?}: {farthest} of {}", k.held, reach.radius_m);
    }
}

/// An override of any shape tunable reaches the shape or the mesh.
#[test]
fn tunables_change_the_shape() {
    let mut store = Tunables::default();
    store.register_all(TUNABLES).unwrap();
    assert_eq!(BendSettings::read(&store), BendSettings::default());
    let made = |s: &BendSettings| {
        let k = NAMES.map(kind);
        (k.clone().map(|k| ClothParams::new(&k, k.size_m.unwrap(), s)), k.map(|k| ClothMesh::new(&k, s).unwrap().cells))
    };
    let before = made(&BendSettings::default());
    for def in TUNABLES {
        let mut store = Tunables::default();
        store.register_all(TUNABLES).unwrap();
        let id = store.id(def.name()).unwrap();
        let value = match store.get(id) {
            Value::Int(_) => Value::Int(9),
            _ => Value::Float(match def.name() {
                                "cloth.bend.strong_wind_mps" => 30.0,
                "cloth.bend.fold_deg" => 12.0,
                "cloth.bend.fold_turn_deg" => 60.0,
                "cloth.mesh.cells_per_wave" => 4.0,
                "cloth.bend.shiver" => 0.1,
                "cloth.bend.wave_speed" => 0.3,
                "cloth.bend.folds" => 2.0,
                _ => 0.5,
            }),
        };
        let value = if def.name() == "cloth.bend.light_wind_mps" { Value::Float(5.0) } else { value };
        store.set(id, value).unwrap();
        assert_ne!(made(&BendSettings::read(&store)), before, "{} does nothing", def.name());
    }
}

/// The shader parses and validates without a graphics card, and its struct is as large as the packed one.
#[test]
fn the_shader_is_valid() {
    let module = naga::front::wgsl::parse_str(WESL).unwrap_or_else(|e| panic!("{}", e.emit_to_string(WESL)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(WESL)));
    assert!(module.global_variables.is_empty(), "no bindings of its own");
    let params = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("ClothParams")).unwrap().1;
    assert_eq!(params.inner.size(module.to_ctx()) as usize, size_of::<ClothParams>());
    let packed = pack(&kind("three_corners")).to_array();
    assert_eq!(size_of_val(&packed), size_of::<ClothParams>());
    assert_eq!(packed[8..], [[0.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0; 4], [0.0; 4]]);
}

/// A piece of a model, turned, moved and a little thick, finds its own corner and axes; what is no sheet is refused.
#[test]
fn a_piece_of_a_model_finds_its_sheet() {
    let made = ClothMesh::grid((3.0, 0.4), [6, 3]);
    let turn = glam::Quat::from_euler(glam::EulerRot::YXZ, 0.7, -0.3, 0.2);
    let moved = Vec3::new(4.0, -2.0, 9.0);
    let off = |i: usize| if i.is_multiple_of(2) { 0.01 } else { -0.01 };
    let points: Vec<[f32; 3]> =
        made.positions.iter().enumerate().map(|(i, p)| (turn * (Vec3::from(*p) + Vec3::Z * off(i)) + moved).to_array()).collect();
    let (sheet, cloth) = fit(&points, Vec3::Y, turn * Vec3::new(0.3, 0.2, 1.0)).unwrap();
    assert!((sheet.size.0 - 3.0).abs() < 0.02 && (sheet.size.1 - 0.4).abs() < 0.02 && sheet.off < 0.02, "{sheet:?}");
    assert!((sheet.corner - moved).length() < 0.03, "{sheet:?}");
    for (axis, expected) in [(sheet.across, Vec3::X), (sheet.normal, Vec3::Z)] {
        assert!(axis.dot(turn * expected) > 0.999, "{sheet:?}");
    }
    assert!((sheet.down.cross(sheet.across) - sheet.normal).length() < 1e-5);
    for (at, p) in cloth.iter().zip(&points) {
        let back = sheet.corner + sheet.across * (at[0] * sheet.size.0) + sheet.down * (at[1] * sheet.size.1) + sheet.normal * at[2];
        assert!((back - Vec3::from(*p)).length() < 1e-4 && (-1e-5..=1.00001).contains(&at[0]) && (-1e-5..=1.00001).contains(&at[1]));
    }
    // Upright and seen from the front, a made mesh is its own fit.
    let (same, _) = fit(&made.positions, Vec3::Y, Vec3::Z).unwrap();
    let expected = ClothFit::made((3.0, 0.4));
    assert!((same.corner - expected.corner).length() + (same.across - expected.across).length() + (same.down - expected.down).length() < 1e-4);
    // Seen from behind, left and right change places.
    assert!(fit(&made.positions, Vec3::Y, Vec3::NEG_Z).unwrap().0.across.dot(Vec3::NEG_X) > 0.999);
    assert!(fit(&made.positions, Vec3::Z, Vec3::Z).is_err(), "a top that points out of it");
    assert!(fit(&made.positions, Vec3::Y, Vec3::X).is_err(), "a front along it");
    let ball: Vec<[f32; 3]> = [Vec3::X, Vec3::Y, Vec3::Z].iter().flat_map(|a| [a.to_array(), (-*a).to_array()]).collect();
    assert!(fit(&ball, Vec3::Y, Vec3::Z).is_err() && fit(&[], Vec3::Y, Vec3::Z).is_err());
}
