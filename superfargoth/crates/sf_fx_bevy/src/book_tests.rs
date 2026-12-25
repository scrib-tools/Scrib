//! `flipbook`: that its shaders compile, that a frame goes over into the next along its way, and that a sheet with sides is lit from
//! where the light stands. Made-up sheets, counted pixels (llvmpipe will do).
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // places and pixels

use sf_fx::Flipbook;

use super::*;
use crate::{FxSource, StandingFx};

/// A side of a frame, texels.
const SIDE: usize = 32;

/// A sheet of `frames` in one row and `pages` pages, by what is at (page, frame, right, down), both 0 to 1.
fn sheet(name: &str, frames: usize, pages: usize, at: impl Fn(usize, usize, f32, f32) -> [f32; 4]) -> String {
    let files = std::env::temp_dir().join(format!("sf_fx_bevy_{}", std::process::id()));
    std::fs::create_dir_all(&files).unwrap();
    let middle = |i: usize| ((i % SIDE) as f32 + 0.5) / SIDE as f32;
    let texel = |i: usize| {
        let (x, y) = (i % (frames * SIDE), i / (frames * SIDE));
        at(y / SIDE, x / SIDE, middle(x), middle(y)).map(|v| (v * 255.0).round() as u8)
    };
    let size = wgpu::Extent3d { width: (frames * SIDE) as u32, height: (pages * SIDE) as u32, depth_or_array_layers: 1 };
    let data = (0..frames * pages * SIDE * SIDE).flat_map(texel).collect();
    let image = Image::new(size, wgpu::TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, bevy::asset::RenderAssetUsages::all());
    image.try_into_dynamic().unwrap().save(files.join(name)).unwrap();
    name.to_owned()
}

fn played(texture: String, flipbook: Flipbook, life: f32) -> EmitterDef {
    EmitterDef { texture: Some(texture), flipbook: Some(flipbook), size_m: vec![(0.0, 4.0)], capacity: 1, ..card(Spawn::Burst(1), GREEN, life) }
}

/// How bright the green is at each place of the row through the middle, `from` to `to` metres right.
fn row(shot: &Shot, places: &[f32]) -> Vec<u8> {
    places.iter().map(|x| shot.at(*x, 0.0, 1)[1]).collect()
}

/// A blob goes from the left to the right within one frame. Half way it is in the middle, once: not a faint one at each end.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_frame_goes_over_into_the_next_along_its_way() {
    const WAY: f32 = 0.5;
    let blob = |motion: f32| {
        move |_: usize, frame: usize, x: f32, y: f32| {
            let here = 0.25 + WAY * frame as f32;
            let lit = f32::from(u8::from((x - here).hypot(y - 0.5) < 0.12));
            [lit, lit, if motion > 0.0 { 1.0 } else { 0.5 }, 0.5]
        }
    };
    let half_way = |name: &str, motion: f32| {
        let texture = sheet(name, 2, 1, blob(motion));
        let mut stage = Stage::new(vec![("c".into(), played(texture, Flipbook { columns: 2, rows: 1, per_s: 0.0, motion, lit: false }, 4.0))]);
        stage.play("c", FxPlace::World(there(0.0, 0.0)), None);
        stage.wait(1);
        let (mut best, mut ends) = (0, 255);
        // It is half way at some moment of its life.
        for _ in 0..60 {
            stage.run(4);
            let seen = row(&stage.shoot(), &[-1.0, 0.0, 1.0]);
            // Of the moments it is in the middle, the one it is there most.
            best = best.max(seen[1]);
            if seen[1] > 200 {
                ends = ends.min(seen[0].max(seen[2]));
            }
        }
        (best, ends)
    };
    let (with, without) = (half_way("way.png", WAY), half_way("still.png", 0.0));
    eprintln!("half way, middle and ends: with ways {with:?}, without {without:?}");
    assert!(with.0 > 200 && with.1 < 20, "{with:?}");
    assert!(without.0 < 20, "{without:?}");
}

/// A sheet whose right half is lit from the right and whose left half from the left, the sun on either side; and one that stands, shared.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_sheet_with_sides_is_lit_from_where_the_light_stands() {
    let texture = sheet("sides.png", 1, 2, |page, _, x, _| if page == 0 { [0.0, 1.0, 0.5, 0.5] } else { [x, 1.0 - x, 0.5, 0.5] });
    let book = Flipbook { columns: 1, rows: 1, per_s: 10.0, motion: 0.0, lit: true };
    let smoke = EmitterDef { light: Light::Lit, color: vec![(0.0, [0.8, 0.8, 0.8, 1.0])], ..played(texture, book, 1000.0) };
    assert_eq!(Variant::of(&smoke).book, Some(true));
    for sun in [1.0, -1.0_f32] {
        let mut stage = Stage::new(vec![("c".into(), smoke.clone())]);
        let toward = Vec3::new(sun, 0.2, 0.0).normalize();
        let turned = Transform::from_rotation(Quat::from_rotation_arc(Vec3::Z, toward));
        stage.app.world_mut().spawn((DirectionalLight { illuminance: 5000.0, ..default() }, turned, GlobalTransform::from(turned)));
        stage.play("c", FxPlace::World(there(-3.0, 0.0)), None);
        let fire = Arc::new(EffectDef { max_distance_m: 60.0, emitters: vec![EmitterDef { spawn: Spawn::Rate(1.0), life_s: (1.0, 1.0), facing: Facing::Upright, ..smoke.clone() }] });
        let fx = StandingFx { effect: FxSource::Made(fire), offset: Vec3::ZERO, turn: Quat::IDENTITY, size: 1.0 };
        stage.app.world_mut().spawn((fx, to_grid(there(3.0, -2.0)), Visibility::Inherited, ChildOf(stage.root)));
        stage.wait(1);
        stage.run(60);
        let seen = row(&stage.shoot(), &[-4.4, -1.6, 1.6, 4.4]);
        eprintln!("sun {sun}: left and right of the played, of the standing: {seen:?}");
        for pair in seen.as_chunks::<2>().0 {
            let (near, far) = if sun > 0.0 { (pair[1], pair[0]) } else { (pair[0], pair[1]) };
            assert!(near > far.saturating_add(20), "sun {sun}: {seen:?}");
        }
    }
}

/// Stripes a texel wide on a card far off, three texels to a pixel: seen as an even grey, not as a pattern that would crawl with each step.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_far_sheet_is_read_from_its_smaller_copies() {
    let stripes = |_: usize, _: usize, x: f32, _: f32| {
        let on = f32::from(u8::from(((x * SIDE as f32) as usize).is_multiple_of(2)));
        [on, on, 0.5, 0.5]
    };
    let texture = sheet("stripes.png", 1, 1, stripes);
    let book = Flipbook { columns: 1, rows: 1, per_s: 10.0, motion: 0.0, lit: false };
    let mut stage = Stage::new(vec![("c".into(), EmitterDef { size_m: vec![(0.0, 0.5)], ..played(texture, book, 1000.0) })]);
    stage.play("c", FxPlace::World(there(0.0, 0.0)), None);
    stage.wait(1);
    stage.run(10);
    let shot = stage.shoot();
    // The card is 10 pixels wide; its edges are left out.
    let seen: Vec<u8> = (117..123).map(|x| shot.0[80 * 240 + x][1]).collect();
    let (least, most) = (*seen.iter().min().unwrap(), *seen.iter().max().unwrap());
    eprintln!("the stripes from far: {seen:?}");
    assert!(least > 40 && most - least < 25, "{seen:?}");
}

/// A sheet costs only who has one, and says neither noise nor sides it has not.
#[test]
fn only_a_sheet_with_sides_carries_its_light() {
    let made = |def: &EmitterDef| {
        let made = bevy_hanabi::EffectShaderSources::generate(&Variant::of(def).asset(), None, 0).unwrap();
        [made.init_shader_source, made.update_shader_source, made.render_shader_source].concat()
    };
    let book = Flipbook { columns: 8, rows: 8, per_s: 30.0, motion: 0.1, lit: true };
    let lit = EmitterDef { light: Light::Lit, ..played("a.png".into(), book, 1.0) };
    let glows = played("a.png".into(), book, 1.0);
    let (lit, glows) = (made(&lit), made(&glows));
    assert!(lit.contains("f32x3_3") && lit.contains("sides.r") && !lit.contains("fx_blobs"));
    assert!(!glows.contains("f32x3_3") && glows.contains("fx_leaf") && !glows.contains("LIGHTS") && !glows.contains("s.erode.xy * sized"));
}
