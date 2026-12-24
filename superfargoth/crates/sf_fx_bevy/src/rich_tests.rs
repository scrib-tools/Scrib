//! `erode`, `core` and `cover`: that their shaders compile and what they do to the pixels, counted (llvmpipe will do).
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // places and pixels

use bevy_hanabi::EffectAsset;
use sf_fx::Erode;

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
    let words = ["f32x4_3", "f32x3_", "erode", "core", "fx_blobs", "WORDS"];
    for shared in [false, true] {
        for blend in [Blend::Blend, Blend::Add] {
            for facing in [Facing::Camera, Facing::Velocity] {
                let old = EmitterDef { blend, facing, ..still(1.0, RED) };
                let text = made(&old, shared);
                assert!(!Variant::of(&old).rich && words.iter().all(|w| !text.contains(w)), "{blend:?} {facing:?}");
                let all = [EmitterDef { erode: Some(ERODE), ..old.clone() }, EmitterDef { core: Some(BLUE), ..old.clone() }, EmitterDef { cover: Some(0.5), ..old.clone() }];
                let rich = made(&all[0], shared);
                assert!(words[..5].iter().all(|w| rich.contains(w)) && !rich.contains("WORDS"));
                assert!(all.iter().all(|def| Variant::of(def) == Variant::of(&all[0]) && made(def, shared) == rich), "{blend:?} {facing:?}");
            }
        }
    }
}

/// Alone and shared, each on its own place. A card with a picture shows its left half alone.
#[test]
#[ignore = "needs a GPU adapter"]
fn every_rich_shader_draws() {
    let variants: Vec<Variant> = Variant::more().collect();
    let def = |v: &Variant| EmitterDef {
        facing: v.facing,
        texture: v.textured.then(|| "half.png".to_owned()),
        soft_m: if v.soft { 0.5 } else { 0.0 },
        erode: Some(Erode { bend: 0.0, ..ERODE }),
        core: Some([0.0, 1.0, 0.2]),
        cover: Some(0.5),
        ..card(Spawn::Rate(20.0), GREEN, 2.0)
    };
    let mut stage = Stage::new(variants.iter().enumerate().map(|(i, v)| (format!("v{i}"), def(v))).collect());
    let place = |i: usize| i as f64 * 1.3 - 4.6;
    for (i, v) in variants.iter().enumerate() {
        assert_eq!(Variant::of(&def(v)), *v);
        stage.play(&format!("v{i}"), FxPlace::World(there(place(i), 1.5)), Some(i as u64));
        let fire = Arc::new(EffectDef { max_distance_m: 60.0, emitters: vec![def(v)] });
        let fx = StandingFx { effect: FxSource::Made(fire), offset: Vec3::ZERO, turn: Quat::IDENTITY };
        stage.app.world_mut().spawn((fx, to_grid(there(place(i), -1.5)), Visibility::Inherited, ChildOf(stage.root)));
    }
    stage.wait(u32::try_from(variants.len() * 30).unwrap());
    stage.run(60);
    stage.wait(1);
    let shot = stage.shoot();
    for (i, v) in variants.iter().enumerate() {
        for up in [1.5, -1.5] {
            let right = place(i) as f32;
            assert!(shot.at(right - 0.1, up, 1)[1] > 60, "{v:?} at {up}: nothing drawn");
            assert_eq!(shot.at(right + 0.65, up, 1)[1], 0, "{v:?} at {up}: drawn beside its place");
            if v.textured && v.facing == Facing::Camera {
                assert!(shot.at(right + 0.12, up, 1)[1] < 20, "{v:?} at {up}: not its picture");
            }
        }
    }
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
    let fx = StandingFx { effect: FxSource::Record(RecordId::new("fire")), offset: Vec3::ZERO, turn: Quat::IDENTITY };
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
        EmitterDef { erode: Some(ERODE), core: Some([1.0; 3]), size_m: vec![(0.0, 9.0)], facing: Facing::Velocity, speed: (0.0, 3.0), stretch_s: 0.2, ..base },
    ];
    let mut stage = Stage::new(cards.iter().enumerate().map(|(i, d)| (format!("c{i}"), d.clone())).collect());
    let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba16Float, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let world = stage.app.world_mut();
    let target = world.resource_mut::<Assets<Image>>().add(image);
    let eye = world.query_filtered::<Entity, With<Camera3d>>().single(world).unwrap();
    world.entity_mut(eye).insert((bevy::camera::Hdr, RenderTarget::Image(target.clone().into())));
    for i in 0..cards.len() {
        stage.play(&format!("c{i}"), FxPlace::World(there(i as f64 * 1.5 - 3.7, 0.0)), Some(i as u64));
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
