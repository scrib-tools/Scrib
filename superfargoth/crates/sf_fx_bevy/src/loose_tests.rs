//! `facing: Tumble`, `sway`, `lies_s`, and what is asked for with a `spread` and a `ground`: that their shaders compile and where their
//! particles are, counted (llvmpipe will do).
#![allow(clippy::cast_precision_loss)] // pixels

use sf_fx::{Erode, Sway};

use super::*;
use crate::{FxSource, StandingFx};

fn play(stage: &mut Stage, effect: &str, at: WorldPos, spread: Option<Vec3>, ground: Option<(WorldPos, Vec3)>) {
    stage.app.world_mut().write_message(FxRequest::from(PlayFx { spread, ground, key: Some(FxKey(7)), ..PlayFx::new(RecordId::new(effect), FxPlace::World(at)) }));
}

fn look_down(stage: &mut Stage) {
    let world = stage.app.world_mut();
    let eye = world.query_filtered::<Entity, With<Camera3d>>().single(world).unwrap();
    world.get_mut::<Transform>(eye).unwrap().rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
}

/// The lit pixels' first and last column and row, metres from the middle: right from, to; up from, to. `None`: nothing is lit.
fn extent(shot: &Shot) -> Option<[f32; 4]> {
    let lit = || (0..shot.0.len()).filter(|i| shot.0[*i][..3].iter().any(|v| *v > 8));
    let (x, y) = (|i: usize| ((i % 240) as f32 - 120.0) / 20.0, |i: usize| (80.0 - (i / 240) as f32) / 20.0);
    lit().next()?;
    let most = |f: &dyn Fn(usize) -> f32| lit().map(f).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let (right, up) = (most(&x), most(&y));
    Some([right.0, right.1, up.0, up.1])
}

/// A file without the words carries nothing for them; any of them picks the same motion.
#[test]
fn only_what_is_loose_carries_its_turn() {
    let text = |def: &EmitterDef| {
        let made = bevy_hanabi::EffectShaderSources::generate(&Variant::of(def).asset(), None, 0).unwrap();
        [made.init_shader_source, made.update_shader_source, made.render_shader_source].concat()
    };
    let plain = card(Spawn::Burst(1), GREEN, 5.0);
    let words = ["f32x2_2", "f32x2_3", "sway", "rest", "LOOSE", "THROUGH"];
    assert!(words.iter().all(|w| !text(&plain).contains(w)));
    let sway = Some(Sway { aside_m: 1.0, every_s: 2.0, tilt_deg: 0.0 });
    for def in [EmitterDef { facing: Facing::Tumble, ..plain.clone() }, EmitterDef { sway, ..plain.clone() }, EmitterDef { lies_s: (1.0, 2.0), ..plain }] {
        let text = text(&def);
        assert!(Variant::of(&def).loose && words[..4].iter().all(|w| text.contains(w)) && words[4..].iter().all(|w| !text.contains(w)));
    }
}

/// Lying flat it is seen from above, alone and shared, with every other word; from the side its edge alone is there, and turned up
/// it is seen from there.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_tumbling_card_lies_flat_whoever_looks() {
    let variants: Vec<Variant> = Variant::more().filter(|v| v.loose).collect();
    let def = |v: &Variant| {
        let plain = EmitterDef { facing: Facing::Tumble, texture: v.textured.then(|| "half.png".to_owned()), soft_m: if v.soft { 0.5 } else { 0.0 }, size_m: vec![(0.0, 1.0)], ..card(Spawn::Rate(20.0), GREEN, 2.0) };
        if v.rich { EmitterDef { erode: Some(Erode { cell_m: 0.3, rise_m_s: 0.5, bend: 0.0, feather: 0.1 }), core: Some([0.0, 1.0, 0.2]), ..plain } } else { plain }
    };
    assert_eq!(variants.len(), 8);
    let mut stage = Stage::new(variants.iter().enumerate().map(|(i, v)| (format!("v{i}"), def(v))).collect());
    look_down(&mut stage);
    let place = |i: usize, shared: bool| (i as f64 * 1.3 - 4.6, if shared { -2.0 } else { 2.0 });
    for (i, v) in variants.iter().enumerate() {
        assert_eq!(Variant::of(&def(v)), *v);
        let below = |shared: bool| WorldPos::from_f64(EYE + DVec3::new(place(i, shared).0, -10.0, -place(i, shared).1));
        stage.play(&format!("v{i}"), FxPlace::World(below(false)), Some(i as u64));
        let made = Arc::new(EffectDef { max_distance_m: 60.0, emitters: vec![def(v)] });
        let fx = StandingFx { effect: FxSource::Made(made), offset: Vec3::ZERO, turn: Quat::IDENTITY, size: 1.0 };
        stage.app.world_mut().spawn((fx, to_grid(below(true)), Visibility::Inherited, ChildOf(stage.root)));
    }
    stage.wait(u32::try_from(variants.len() * 30).unwrap());
    stage.run(60);
    stage.wait(1);
    let shot = stage.shoot();
    for (i, v) in variants.iter().enumerate() {
        for shared in [false, true] {
            let (right, up) = place(i, shared);
            #[allow(clippy::cast_possible_truncation)]
            let seen = shot.at(right as f32, up as f32, 3)[1];
            assert!(seen > 60, "{v:?} {shared}: {seen}");
        }
    }

    let from_the_side = |start_deg: (f32, f32)| {
        let mut stage = Stage::new(vec![("leaf".into(), EmitterDef { facing: Facing::Tumble, start_deg, ..card(Spawn::Burst(40), GREEN, 1000.0) })]);
        play(&mut stage, "leaf", there(0.0, 0.0), None, None);
        stage.wait(40);
        stage.run(5);
        stage.shoot().lit()
    };
    let (flat, up) = (from_the_side((0.0, 0.0)), from_the_side((90.0, 90.0)));
    eprintln!("pixels from the side: flat {flat}, turned up {up}");
    assert!(up > 50 && flat < up / 3, "{flat} {up}");
}

/// It falls to the ground it was told of, lies there on the slope for as long as its file says, then is gone. Told of none it falls on.
#[test]
#[ignore = "needs a GPU adapter"]
fn what_lies_down_does_so_on_the_ground_it_was_told_of() {
    // 2 m/s down, from 2 m over the middle; the ground 1 m below the middle, up to the right.
    let leaf = EmitterDef { shape: Shape::Sphere { radius: 0.1 }, gravity: 1.0, drag: 4.905, lies_s: (3.0, 3.0), size_m: vec![(0.0, 0.2)], ..card(Spawn::Burst(60), GREEN, 6.0) };
    let up = Vec3::new(-0.5, 1.0, 0.0);
    let seen = |ground: bool, runs: &[usize]| {
        let mut stage = Stage::new(vec![("leaf".into(), leaf.clone())]);
        play(&mut stage, "leaf", there(0.0, 2.0), Some(Vec3::new(2.0, 0.1, 0.1)), ground.then(|| (there(0.0, -1.0), up)));
        stage.wait(60);
        let mut shots = Vec::new();
        for frames in runs {
            stage.run(*frames);
            shots.push(extent(&stage.shoot()));
        }
        shots
    };
    let [air, lies, later, gone] = seen(true, &[1, 150, 40, 230])[..] else { unreachable!() };
    let through = seen(false, &[150])[0];
    eprintln!("in the air {air:?}, lying {lies:?} and {later:?}, then {gone:?}; no ground {through:?}");
    let ([left, right, low, high], air) = (lies.unwrap(), air.unwrap());
    assert!(air[2] > 1.5 && air[1] - air[0] > 3.0, "born over the whole spread");
    assert!((low + 2.0).abs() < 0.3 && high.abs() < 0.3 && right - left > 3.0, "along the slope");
    let later = later.unwrap();
    assert!([left, right, low, high].iter().zip(later).all(|(a, b)| (a - b).abs() < 0.06), "it lies still");
    assert_eq!(gone, None);
    assert!(through.is_none_or(|e| e[3] < -1.5), "it fell on");
}

/// It leaves its place to each side and comes back; `size` makes the swing larger, a `spread` does not make the card so.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_swing_goes_to_both_sides() {
    let wide = |aside_m: f32| {
        let sway = Some(Sway { aside_m, every_s: 2.0, tilt_deg: 0.0 });
        let mut stage = Stage::new(vec![("leaf".into(), EmitterDef { sway, size_m: vec![(0.0, 0.2)], ..card(Spawn::Burst(60), GREEN, 1000.0) })]);
        play(&mut stage, "leaf", there(0.0, 0.0), None, None);
        stage.wait(60);
        stage.run(30);
        extent(&stage.shoot()).unwrap()
    };
    let (still, swings) = (wide(0.0), wide(1.0));
    eprintln!("still {still:?}, swinging {swings:?}");
    assert!(still[1] - still[0] < 0.3 && swings[0] < -0.6 && swings[1] > 0.6 && swings[3] - swings[2] < 0.3);
    // From where it was born it can be twice as far, at the other end.
    assert!(swings[0] > -2.2 && swings[1] < 2.2);
}
