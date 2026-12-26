//! `erode`, `core`, `cover` and `facing: Upright`: that their shaders compile and what they do to the pixels, counted (llvmpipe will do).
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // places and pixels

use bevy_hanabi::EffectAsset;
use sf_fx::Erode;
use sf_wind::{Wind, WindSettings};
use sf_wind_bevy::{WindField, WindOrigin};

use super::*;
use crate::{FxSource, StandingFx};

const BLUE: [f32; 3] = [0.0, 0.0, 1.0];
const ERODE: Erode = Erode { cell_m: 0.3, rise_m_s: 0.5, bend: 0.3, feather: 0.1 };

/// One still card, `wide` metres, for ever.
fn still(wide: f32, color: [f32; 4]) -> EmitterDef {
    EmitterDef { size_m: vec![(0.0, wide)], capacity: 1, ..card(Spawn::Burst(1), color, 1000.0) }
}

/// Each on its place `right` metres from the middle, once all can be seen.
fn show(cards: &[(EmitterDef, f32)]) -> Stage {
    let mut stage = Stage::new(cards.iter().enumerate().map(|(i, (def, _))| (format!("c{i}"), def.clone())).collect());
    for (i, (_, right)) in cards.iter().enumerate() {
        stage.play(&format!("c{i}"), FxPlace::World(there(f64::from(*right), 0.0)), Some(i as u64));
    }
    stage.wait(u32::try_from(cards.len()).unwrap());
    stage.run(5);
    stage
}

impl Shot {
    /// How many pixels within `half` metres of the place `right` have any light.
    fn covered(&self, right: f32, half: f32) -> usize {
        let (from, to) = ((120.0 + (right - half) * 20.0) as usize, (120.0 + (right + half) * 20.0) as usize);
        self.0.as_chunks::<240>().0.iter().map(|row| row[from..to].iter().filter(|p| p[..3].iter().any(|v| *v > 8)).count()).sum()
    }
}

/// A file without the words picks the shader it always did, and carries nothing for them; any of the words picks the same other one.
#[test]
fn only_who_says_a_word_pays_for_it() {
    let made = |def: &EmitterDef, shared: bool| {
        let v = if shared { Variant::shared(def, 64) } else { Variant::of(def) };
        let made = bevy_hanabi::EffectShaderSources::generate(&v.asset(), None, 0).unwrap();
        [made.init_shader_source, made.update_shader_source, made.render_shader_source].concat()
    };
    let words = ["f32x4_3", "f32x3_0", "erode", "core", "fx_blobs", "WORDS"];
    for shared in [false, true] {
        for blend in [Blend::Blend, Blend::Add] {
            for facing in [Facing::Camera, Facing::Velocity, Facing::Upright] {
                let old = EmitterDef { blend, facing, ..still(1.0, RED) };
                let text = made(&old, shared);
                assert_eq!(text.contains("f32x3_2") && text.contains("lean"), facing == Facing::Upright);
                assert!(!Variant::of(&old).rich && words.iter().all(|w| !text.contains(w)), "{blend:?} {facing:?}");
                let all = [EmitterDef { erode: Some(ERODE), ..old.clone() }, EmitterDef { core: Some(BLUE), ..old.clone() }, EmitterDef { cover: Some(0.5), ..old.clone() }];
                let rich = made(&all[0], shared);
                assert!(words[..5].iter().all(|w| rich.contains(w)) && !rich.contains("WORDS"));
                assert!(all.iter().all(|def| Variant::of(def) == Variant::of(&all[0]) && made(def, shared) == rich), "{blend:?} {facing:?}");
            }
        }
    }
}

/// Alone (above) and shared, each on its own place. A card with a picture shows its left half alone.
#[test]
#[ignore = "needs a GPU adapter"]
fn every_shader_of_the_new_words_draws() {
    // Those that turn any way are not seen from here: `loose_tests`.
    let variants: Vec<Variant> = Variant::more().filter(|v| !v.loose).collect();
    let def = |v: &Variant| {
        let plain = EmitterDef { facing: v.facing, texture: v.textured.then(|| "half.png".to_owned()), soft_m: if v.soft { 0.5 } else { 0.0 }, ..card(Spawn::Rate(20.0), GREEN, 2.0) };
        let rich = EmitterDef { erode: Some(Erode { bend: 0.0, ..ERODE }), core: Some([0.0, 1.0, 0.2]), cover: Some(0.5), ..plain.clone() };
        if v.rich { rich } else { plain }
    };
    let mut stage = Stage::new(variants.iter().enumerate().map(|(i, v)| (format!("v{i}"), def(v))).collect());
    let place = |i: usize, shared: bool| ((i % 8) as f64 * 1.3 - 4.6, (if shared { -2.8 } else { 1.0 }) + (i / 8) as f64 * 1.4);
    for (i, v) in variants.iter().enumerate() {
        assert_eq!(Variant::of(&def(v)), *v);
        let (right, up) = place(i, false);
        stage.play(&format!("v{i}"), FxPlace::World(there(right, up)), Some(i as u64));
        let fire = Arc::new(EffectDef { max_distance_m: 60.0, emitters: vec![def(v)] });
        let fx = StandingFx { effect: FxSource::Made(fire), offset: Vec3::ZERO, turn: Quat::IDENTITY, size: 1.0 };
        let (right, up) = place(i, true);
        stage.app.world_mut().spawn((fx, to_grid(there(right, up)), Visibility::Inherited, ChildOf(stage.root)));
    }
    stage.wait(u32::try_from(variants.len() * 30).unwrap());
    stage.run(60);
    stage.wait(1);
    let shot = stage.shoot();
    for (i, v) in variants.iter().enumerate() {
        for shared in [false, true] {
            let (right, foot) = (place(i, shared).0 as f32, place(i, shared).1 as f32);
            // An upright one stands on its place, the others have it in their middle.
            let up = foot + if v.facing == Facing::Upright { 0.25 } else { 0.0 };
            assert!(shot.at(right - 0.1, up, 1)[1] > 60, "{v:?} {shared}: nothing drawn");
            assert_eq!(shot.at(right + 0.65, up, 1)[1], 0, "{v:?} {shared}: drawn beside its place");
            if v.textured && v.facing != Facing::Velocity {
                assert!(shot.at(right + 0.12, up, 1)[1] < 20, "{v:?} {shared}: not its picture");
            }
        }
    }
}

/// BG-643: like effects share one dispatch, but each is drawn by its own distance: a covering card 6 m away hides the middle of a wide one
/// 14 m away, whichever came first.
#[test]
#[ignore = "needs a GPU adapter"]
fn the_nearer_of_two_like_ones_covers_the_farther() {
    for far_first in [true, false] {
        let mut stage = Stage::new(vec![("far".to_owned(), still(3.0, RED)), ("near".to_owned(), still(0.5, GREEN))]);
        let cards = [("far", -14.0), ("near", -6.0)];
        for (id, ahead) in if far_first { cards } else { [cards[1], cards[0]] } {
            stage.play(id, FxPlace::World(WorldPos::from_f64(EYE + DVec3::new(0.0, 0.0, ahead))), Some(ahead.abs() as u64));
        }
        stage.wait(2);
        stage.run(5);
        let shot = stage.shoot();
        let (middle, beside) = (shot.at(0.0, 0.0, 2), shot.at(0.7, 0.0, 2));
        eprintln!("far first {far_first}: middle {middle:?}, beside {beside:?}");
        assert!(beside[0] > 60 && beside[1] < 20, "the far one is not there: {beside:?}");
        // (A plain card lets a third through.)
        assert!(middle[1] > 60 && middle[0] < beside[0] / 2, "the far one is drawn over the near one: {middle:?}, far first {far_first}");
    }
}

/// The middle of what is lit in the row `up` metres over the middle, metres to the right; `None`: nothing is.
fn row(shot: &Shot, up: f32) -> Option<f32> {
    let y = (80.0 - up * 20.0) as usize;
    let lit: Vec<f32> = (0..240).filter(|x| shot.0[y * 240 + x][..3].iter().any(|v| *v > 8)).map(|x| (x as f32 + 0.5 - 120.0) / 20.0).collect();
    (!lit.is_empty()).then(|| lit.iter().sum::<f32>() / lit.len() as f32)
}

/// It stands on its place and is as tall as it says; the wind moves its tip by its speed times `lean` and leaves the foot, also when its
/// particles do not fly with the wind; who is not upright does not lean.
#[test]
#[ignore = "needs a GPU adapter"]
fn wind_moves_the_tip_of_an_upright_card_and_not_its_foot() {
    let flame = EmitterDef { facing: Facing::Upright, tall: 4.0, lean: 0.1, ..still(1.0, GREEN) };
    let look = |speed: f32, def: &EmitterDef| {
        let field = WindField::new(Wind { velocity: Vec2::new(speed, 0.0), gustiness: 0.0, ..default() }, WindSettings { swirl: 0.0, ..default() });
        let blows = field.sample(Vec3::new(0.0, 0.0, -10.0), 2.0);
        let mut stage = Stage::new(vec![("flame".into(), def.clone())]);
        stage.app.insert_resource(field).insert_resource(WindOrigin(WorldPos::from_f64(EYE)));
        stage.play("flame", FxPlace::World(there(0.0, -2.0)), Some(1));
        stage.wait(1);
        stage.run(5);
        let shot = stage.shoot();
        let rows = shot.0.as_chunks::<240>().0;
        let lit = |y: &usize| rows[*y].iter().any(|p| p[1] > 8);
        let (top, bottom) = ((0..160).find(lit).unwrap(), (0..160).rev().find(lit).unwrap());
        (blows, [4.0 - top as f32 / 20.0, 3.95 - bottom as f32 / 20.0], row(&shot, 0.0).unwrap(), row(&shot, -1.8).unwrap())
    };
    let (_, still_ends, middle, foot) = look(0.0, &flame);
    eprintln!("no wind: from {:.2} to {:.2} m, middle {middle:.2}, foot {foot:.2}", still_ends[1], still_ends[0]);
    assert!((still_ends[0] - 2.0).abs() < 0.1 && (still_ends[1] + 2.0).abs() < 0.1, "{still_ends:?}");
    assert!(middle.abs() < 0.06 && foot.abs() < 0.06);
    let (blows, ends, middle, foot) = look(12.0, &flame);
    // Along the card, half way up it has gone half as far aside as the tip, whose way is bent into the card's own length.
    let aside = blows.x * 0.1;
    let expected = 2.0 * aside / 4.0;
    eprintln!("wind {blows:.2}: from {:.2} to {:.2} m, middle {middle:.2} (expected {expected:.2}), foot {foot:.2}", ends[1], ends[0]);
    assert!(aside > 0.5 && (middle - expected).abs() < 0.08, "{middle} {expected}");
    assert!((ends[1] - still_ends[1]).abs() < 0.11 && foot < 0.1, "the foot moved: {ends:?} {foot}");
    assert!(ends[0] < still_ends[0], "bent over it is not as high");
    let (_, _, middle, _) = look(12.0, &EmitterDef { lean: 0.0, ..flame });
    assert!(middle.abs() < 0.06, "{middle}");
}

/// From right above and from beside that, its edge alone is seen: it does not lie down as a card that faces the eye does.
#[test]
#[ignore = "needs a GPU adapter"]
fn an_upright_card_does_not_lie_down_seen_from_above() {
    let shot = |facing: Facing, aside: f64| {
        let mut stage = Stage::new(vec![("flame".into(), EmitterDef { facing, tall: 1.0, ..still(2.0, GREEN) })]);
        let world = stage.app.world_mut();
        let eye = world.query_filtered::<Entity, With<Camera3d>>().single(world).unwrap();
        world.get_mut::<Transform>(eye).unwrap().rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        stage.play("flame", FxPlace::World(WorldPos::from_f64(EYE + DVec3::new(aside, -10.0, 0.0))), Some(1));
        stage.wait(1);
        stage.run(5);
        stage.shoot().lit()
    };
    let (lying, above, beside) = (shot(Facing::Camera, 0.0), shot(Facing::Upright, 0.0), shot(Facing::Upright, 0.5));
    eprintln!("pixels from above: facing the eye {lying}, upright {above}, half a metre beside {beside}");
    assert!(lying > 1000 && above < lying / 10 && beside < lying / 5, "{lying} {above} {beside}");
}

/// The less opacity, the less of the card is left, and what is left of its thickest part still covers; without the word it only pales.
/// More of the top goes than of the foot, and no two cards are eaten alike.
#[test]
#[ignore = "needs a GPU adapter"]
fn an_eroded_card_covers_less_as_its_opacity_falls() {
    let at = [-4.8, -2.4, 0.0, 2.4, 4.8];
    let shot = |erode: Option<Erode>| {
        let cards: Vec<_> = [1.0, 0.8, 0.5, 0.25, 0.0].into_iter().zip(at).map(|(a, right)| (EmitterDef { erode, ..still(2.0, [0.0, 1.0, 0.0, a]) }, right)).collect();
        show(&cards).shoot()
    };
    let (whole, eaten) = (shot(None), shot(Some(ERODE)));
    let count = |shot: &Shot| at.map(|right| shot.covered(right, 1.1));
    eprintln!("pixels by opacity: whole {:?}, eroded {:?}", count(&whole), count(&eaten));
    let left = count(&eaten);
    assert!(left.is_sorted_by(|a, b| a > b) && left[4] == 0 && left[3] > 0, "{left:?}");
    assert!(count(&whole)[2] > 2 * left[2], "without the word nearly all of it stays");
    assert!(eaten.at(0.0, -0.3, 6)[1] > 230 && whole.at(0.0, -0.3, 6)[1] < 200, "what is left is not see-through");

    let twins = show(&[(EmitterDef { erode: Some(ERODE), ..still(2.0, [0.0, 1.0, 0.0, 0.6]) }, -2.0), (EmitterDef { erode: Some(ERODE), ..still(2.0, [0.0, 1.0, 0.0, 0.6]) }, 2.0)]).shoot();
    let lit = |x: usize, y: usize| twins.0[y * 240 + x][1] > 8;
    let differ = (60..100).flat_map(|y| (60..100).map(move |x| (x, y))).filter(|(x, y)| lit(*x, *y) != lit(x + 80, *y)).count();
    let half = |rows: std::ops::Range<usize>| rows.flat_map(|y| (0..240).map(move |x| (x, y))).filter(|(x, y)| lit(*x, *y)).count();
    eprintln!("twins differ in {differ} pixels; {} lit above the middle, {} below", half(60..80), half(80..100));
    assert!(differ > 20, "{differ}");
    assert!(half(60..80) < half(80..100), "eaten from the top");
}

/// The core's colour is in the middle; the rim keeps the edge's.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_core_colours_the_middle_and_not_the_rim() {
    let shot = show(&[(still(2.0, RED), -3.0), (EmitterDef { core: Some(BLUE), ..still(2.0, RED) }, 0.0), (EmitterDef { core: Some(BLUE), erode: Some(Erode { bend: 0.0, ..ERODE }), ..still(2.0, RED) }, 3.0)]).shoot();
    // How much of the light there is the core's, as light and not as the picture's bytes.
    let core = |right: f32| {
        let [red, _, blue] = shot.at(right, 0.0, 1).map(|v| (f32::from(v) / 255.0).powf(2.2));
        blue / (red + blue)
    };
    let (middle, rim) = ([-3.0, 0.0, 3.0].map(core), [-3.0, 0.0, 3.0].map(|right| core(right + 0.95)));
    eprintln!("the core's share: middle {middle:.3?}, rim {rim:.3?}");
    assert!(middle[0] < 1e-3 && middle[1] > 0.95 && middle[2] > 0.5, "{middle:?}");
    assert!(rim[0] < 1e-3 && rim[1] < 0.25 && rim[2] < 0.25, "{rim:?}");
}

/// Before something blue: 1 hides it, 0 leaves it and adds, between them some of it is left; `Blend` and `Add` say the ends.
#[test]
#[ignore = "needs a GPU adapter"]
fn cover_goes_from_adding_to_hiding() {
    let word = |cover: f32, right: f32| (EmitterDef { cover: Some(cover), blend: Blend::Add, ..still(1.0, RED) }, right);
    let core = Some([1.0, 0.0, 0.0]);
    let cards = [word(0.0, -5.0), word(0.5, -3.0), word(1.0, -1.0), (still(1.0, RED), 1.0), (EmitterDef { core, ..still(1.0, RED) }, 3.0), (EmitterDef { core, blend: Blend::Add, ..still(1.0, RED) }, 5.0)];
    let mut stage = show(&cards);
    stage.app.insert_resource(ClearColor(Color::linear_rgb(0.0, 0.0, 1.0)));
    stage.run(3);
    let shot = stage.shoot();
    let blue = cards.each_ref().map(|(_, right)| {
        let p = shot.0[80 * 240 + (120.0 + right * 20.0) as usize];
        assert!(p[0] > 240, "{p:?} at {right}");
        p[2]
    });
    eprintln!("blue left: {blue:?}");
    assert!(blue[0] == 255 && (150..210).contains(&blue[1]) && blue[2] < 60, "{blue:?}");
    assert!(blue[3].abs_diff(blue[2]) < 8 && blue[4].abs_diff(blue[2]) < 8 && blue[5] == 255, "{blue:?}");
}

/// A saved number shows on what runs, played or standing, without a new shader.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_new_number_shows_at_once() {
    let fire = |core: [f32; 3]| EmitterDef { core: Some(core), erode: Some(ERODE), ..card(Spawn::Rate(30.0), RED, 0.5) };
    let mut stage = Stage::new(vec![("fire".to_owned(), fire(BLUE))]);
    stage.play("fire", FxPlace::World(there(-2.0, 0.0)), Some(1));
    let fx = StandingFx { effect: FxSource::Record(RecordId::new("fire")), offset: Vec3::ZERO, turn: Quat::IDENTITY, size: 1.0 };
    stage.app.world_mut().spawn((fx, to_grid(there(2.0, 0.0)), Visibility::Inherited, ChildOf(stage.root)));
    stage.wait(10);
    stage.run(30);
    stage.wait(10);
    let look = |stage: &mut Stage| {
        let shot = stage.shoot();
        [-2.0, 2.0].map(|right| shot.at(right, -0.05, 2))
    };
    let blue = look(&mut stage);
    let effects = stage.app.world().resource::<Assets<EffectAsset>>().len();
    stage.set("fire", EffectDef { max_distance_m: 60.0, emitters: vec![fire([0.0, 1.0, 0.0])] });
    stage.run(8);
    let green = look(&mut stage);
    eprintln!("{blue:?}, then {green:?}");
    assert!(blue.iter().all(|p| p[2] > 60 && p[1] == 0) && green.iter().all(|p| p[1] > 60 && p[2] == 0), "{blue:?} {green:?}");
    assert_eq!(stage.app.world().resource::<Assets<EffectAsset>>().len(), effects);
}

/// Whatever the file says within its bounds, no pixel is anything but a number, and none is below 0: read before anything clamps it.
#[test]
#[ignore = "needs a GPU adapter"]
fn no_pixel_is_no_number() {
    let e = |cell_m, rise_m_s, bend, feather| Some(Erode { cell_m, rise_m_s, bend, feather });
    let hot = Light::Glow { nits: 50_000.0, on_screen: 3.0 };
    let base = card(Spawn::Rate(20.0), [0.8, 0.2, 0.05, 1.0], 1.0);
    let fades = vec![(0.0, [1.0, 0.4, 0.1, 0.0]), (0.2, [1.0, 0.4, 0.1, 1.0]), (1.0, [0.5, 0.0, 0.0, 0.0])];
    let cards = [
        EmitterDef { erode: e(1e-4, 100.0, 5.0, 0.0), ..base.clone() },
        EmitterDef { erode: e(1e4, 0.0, 0.0, 10.0), core: Some([5.0; 3]), light: hot, color: fades.clone(), ..base.clone() },
        EmitterDef { erode: e(0.1, 1.0, 0.5, 0.0), cover: Some(0.0), color: fades.clone(), grow_s: 0.3, fade_s: 0.3, light: hot, ..base.clone() },
        EmitterDef { core: Some([0.0; 3]), light: Light::Lit, color: fades, ..base.clone() },
        // Thinner than a pixel, and right before the eye.
        EmitterDef { erode: Some(ERODE), core: Some([1.0; 3]), size_m: vec![(0.0, 0.002)], ..base.clone() },
        EmitterDef { erode: Some(ERODE), core: Some([1.0; 3]), cover: Some(0.0), size_m: vec![(0.0, 9.0)], facing: Facing::Velocity, speed: (0.0, 3.0), stretch_s: 0.2, ..base.clone() },
        EmitterDef { erode: Some(ERODE), core: Some([1.0; 3]), facing: Facing::Upright, tall: 1e-3, lean: 100.0, grow_s: 0.5, ..base },
    ];
    let mut stage = Stage::new(cards.iter().enumerate().map(|(i, d)| (format!("c{i}"), d.clone())).collect());
    let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba16Float, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let world = stage.app.world_mut();
    let target = world.resource_mut::<Assets<Image>>().add(image);
    let eye = world.query_filtered::<Entity, With<Camera3d>>().single(world).unwrap();
    world.entity_mut(eye).insert((bevy::camera::Hdr, RenderTarget::Image(target.clone().into())));
    for i in 0..cards.len() {
        stage.play(&format!("c{i}"), FxPlace::World(there(i as f64 * 1.4 - 4.2, 0.0)), Some(i as u64));
    }
    stage.wait(60);
    stage.run(60);
    let values: Vec<f32> = stage.fetch(target).as_chunks::<2>().0.iter().map(|b| half_to_f32(u16::from_le_bytes(*b))).collect();
    let lit = values.as_chunks::<4>().0.iter().filter(|p| p[0] > 0.0).count();
    let most = values.iter().copied().fold(0.0, f32::max);
    eprintln!("{lit} pixels lit, the most {most}");
    assert!(lit > 1000 && most > 1.0);
    assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
}

/// An IEEE half as a float.
fn half_to_f32(bits: u16) -> f32 {
    let (sign, exp, part) = (if bits >> 15 == 1 { -1.0 } else { 1.0 }, i32::from(bits >> 10 & 31), f32::from(bits & 1023));
    match exp {
        0 => sign * part * 2.0_f32.powi(-24),
        31 if part == 0.0 => sign * f32::INFINITY,
        31 => f32::NAN,
        _ => sign * (1.0 + part / 1024.0) * 2.0_f32.powi(exp - 15),
    }
}
