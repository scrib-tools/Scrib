//! What is born where falling things land (`Shape::Landing`), from a made-up map: a roof of 4 m by 4 m, 3 m over the ground.

use sf_fx::{EmitterDef, On, Shape, Spawn};
use sf_render_order_bevy::{Landing, LandingMap};
use sf_wind_bevy::WindOrigin;
use sf_world_bevy::to_grid;

use super::*;

/// Half the map, metres; its depth range; its texels.
const HALF: f32 = 48.0;
const RANGE: f32 = 160.0;
const EDGE: i32 = 512;
/// Heights in the picture, metres from its middle.
const GROUND: f32 = -2.0;
const ROOF: f32 = 1.0;

/// Where the render space's origin is while the eye does not move.
fn origin() -> WorldPos {
    WorldPos::from_f64(EYE - to_grid(WorldPos::from_f64(EYE)).1.translation.as_dvec3())
}

/// Seen from above, the middle of the map under the middle of the picture.
fn clip_from_render() -> Mat4 {
    let middle = origin().delta_f32(there(0.0, 0.0));
    // Up in the map is -Z; 1 is 100 m over the middle, 0 at the far end of the range.
    let axes = Mat4::from_cols(Vec4::X / HALF, Vec4::Z / RANGE, Vec4::NEG_Y / HALF, Vec4::new(0.0, 0.0, 1.0 - 100.0 / RANGE, 1.0));
    axes * Mat4::from_translation(-middle)
}

/// The picture a copied map of heights `at(right, toward the eye)` gives; `None`: nothing there.
#[allow(clippy::cast_precision_loss)]
fn picture(at: impl Fn(f32, f32) -> Option<f32>) -> Image {
    let texel = 2.0 * HALF / EDGE as f32;
    let place = |i: i32| (i as f32 + 0.5) * texel - HALF;
    let data = (0..EDGE * EDGE).flat_map(|i| {
        let depth = at(place(i % EDGE), place(i / EDGE)).map_or(0.0, |height| 1.0 - (100.0 - height) / RANGE);
        let coarse = (depth * 1024.0).floor() / 1024.0;
        [coarse, (depth - coarse) * 1024.0].into_iter().flat_map(|v| half_float(v).to_le_bytes())
    });
    let size = wgpu::Extent3d { width: 512, height: 512, depth_or_array_layers: 1 };
    Image::new(size, wgpu::TextureDimension::D2, data.collect(), TextureFormat::Rg16Float, bevy::asset::RenderAssetUsages::all())
}

/// `v`, 0 to 1, as a half float.
fn half_float(v: f32) -> u16 {
    if v < 6.2e-5 { 0 } else { u16::try_from((v.to_bits() >> 13) - (112 << 10)).unwrap() }
}

#[allow(clippy::unnecessary_wraps)] // one of the maps there can be
fn roof(right: f32, near: f32) -> Option<f32> {
    Some(if right.abs() < 2.0 && near.abs() < 2.0 { ROOF } else { GROUND })
}

/// A stage where things fall on `heights`, water at `floor` metres.
pub(super) fn stage(effects: Vec<(String, EmitterDef)>, heights: impl Fn(f32, f32) -> Option<f32>, floor: Option<f32>) -> Stage {
    let mut stage = Stage::new(effects);
    stage.app.insert_resource(WindOrigin(origin()));
    let world = stage.app.world_mut();
    let to = world.resource::<Landing>().picture.id();
    world.resource_mut::<Assets<Image>>().insert(to, picture(heights)).unwrap();
    let mut landing = world.resource_mut::<Landing>();
    // Nobody has this picture: nothing is copied over ours.
    let image = Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(0x5f_1a4d), std::marker::PhantomData);
    landing.map = Some(LandingMap { image, clip_from_render: clip_from_render(), redraw: 1 });
    landing.floor = floor.map(|up| origin().delta_f32(there(0.0, f64::from(up))).y);
    stage
}

/// Still small cards born within 5 m: 5 to 15 m from the eye, so a height shows from twice to two thirds as far from the middle.
pub(super) fn lands(on: On, color: [f32; 4]) -> EmitterDef {
    EmitterDef { shape: Shape::Landing { half_m: 5.0, on, angle_deg: 0.0 }, size_m: vec![(0.0, 0.1)], capacity: 512, ..card(Spawn::Rate(400.0), color, 1.0) }
}

/// Runs `on` until its shader draws and it is steady, and counts the lit pixels in bands of 0.5 m: (up, right) from `-4, -6`.
fn seen(def: EmitterDef, heights: impl Fn(f32, f32) -> Option<f32>, floor: Option<f32>) -> (Stage, Vec<Vec<u32>>) {
    let mut stage = stage(vec![("it".into(), def)], heights, floor);
    stage.play("it", FxPlace::World(there(0.0, 0.0)), Some(1));
    stage.wait(100);
    stage.run(70);
    let bands = bands(&stage.shoot());
    (stage, bands)
}

fn bands(shot: &Shot) -> Vec<Vec<u32>> {
    let lit = |x: usize, y: usize| u32::from(shot.0[y * 240 + x][..3].iter().any(|v| *v > 40));
    (0..16).map(|up| (0..24).map(|right| (0..100).map(|i| lit(right * 10 + i % 10, 159 - up * 10 - i / 10)).sum()).collect()).collect()
}

fn sum(bands: &[Vec<u32>], up: std::ops::Range<f32>, right: std::ops::Range<f32>) -> u32 {
    let inside = |i: usize, from: f32, of: &std::ops::Range<f32>| of.contains(&(f32::from(u8::try_from(i).unwrap()) * 0.5 + from + 0.25));
    bands.iter().enumerate().filter(|(i, _)| inside(*i, -4.0, &up)).flat_map(|(_, row)| row.iter().enumerate().filter(|(i, _)| inside(*i, -6.0, &right)).map(|(_, n)| n)).sum()
}

/// On the roof and on the ground round it, not in the air between, nor under it. Nothing while no map is known, or a new one.
#[test]
#[ignore = "needs a GPU adapter"]
fn splashes_lie_on_the_roof_and_the_ground() {
    let (mut stage, seen) = seen(lands(On::Ground, GREEN), roof, None);
    let (on_roof, on_ground, all) = (sum(&seen, 0.5..1.5, -3.0..3.0), sum(&seen, -4.0..-1.0, -6.0..6.0), sum(&seen, -4.0..4.0, -6.0..6.0));
    // The ground below the roof is 8 to 12 m from the eye: only it shows here, a card's width inside its outline.
    let shot = stage.shoot();
    let under = (90..150).flat_map(|x| (116..127).map(move |y| y * 240 + x)).filter(|i: &usize| shot.0[*i][..3].iter().any(|v| *v > 8)).count();
    eprintln!("roof {on_roof}, ground {on_ground}, under the roof {under}, all {all}");
    assert!(under == 0 && on_roof > 50 && on_ground > 50 && on_roof + on_ground == all, "{seen:?}");
    let asks = |stage: &Stage| stage.app.world().resource::<Landing>().seen_by.is_some();
    assert!(asks(&stage));

    // The map changes in every frame: its picture is never the one it says.
    for i in 0_u8..90 {
        let to = clip_from_render() * Mat4::from_translation(Vec3::X * 0.01 * f32::from(i));
        stage.app.world_mut().resource_mut::<Landing>().map.as_mut().unwrap().clip_from_render = to;
        stage.run(1);
    }
    assert_eq!(stage.stats().particles, 0);
    stage.run(30);
    assert!(stage.stats().particles > 50, "and again once it holds still");
    stage.app.world_mut().resource_mut::<Landing>().map = None;
    stage.run(90);
    assert_eq!((stage.stats().particles, stage.stats().running), (0, 1), "nothing falls: it waits");
    stage.stop(1);
    stage.run(5);
    assert!(!asks(&stage), "nobody reads the map any more");
}

/// Drops leave the roof's edge alone and are gone at the ground; their splashes are below it.
#[test]
#[ignore = "needs a GPU adapter"]
fn drips_fall_from_the_edge_to_the_ground() {
    let falling = EmitterDef { gravity: 1.0, life_s: (5.0, 5.0), ..lands(On::Edge, GREEN) };
    let (_, seen_falling) = seen(falling, roof, None);
    let (column, below, all) = (sum(&seen_falling, -3.0..1.5, -3.0..3.0), sum(&seen_falling, -4.0..-3.0, -6.0..6.0), sum(&seen_falling, -4.0..4.0, -6.0..6.0));
    eprintln!("falling {column}, below the ground {below}, all {all}");
    assert!(column > 100 && below == 0 && column == all, "{seen_falling:?}");

    let (_, still) = seen(lands(On::Edge, GREEN), roof, None);
    let (rim, all) = (sum(&still, 0.5..1.5, -3.0..3.0), sum(&still, -4.0..4.0, -6.0..6.0));
    assert!(rim > 50 && rim == all, "{still:?}");
    let (_, under) = seen(lands(On::UnderEdge, GREEN), roof, None);
    let (foot, all) = (sum(&under, -3.0..-1.0, -3.0..3.0), sum(&under, -4.0..4.0, -6.0..6.0));
    eprintln!("still at the rim {rim}, below it {foot}");
    assert!(foot > 50 && foot == all, "{under:?}");
}

/// Rings lie on the water, over its bed and where the map ends; ground splashes keep to what is dry.
#[test]
#[ignore = "needs a GPU adapter"]
fn water_and_ground_do_not_mix() {
    // The bed on the left, nothing at all beyond it, the roof in the middle.
    let bed = |right: f32, near: f32| if right < -4.0 { None } else { roof(right, near) };
    let (_, wet) = seen(lands(On::Water, GREEN), bed, Some(-1.0));
    let (level, all) = (sum(&wet, -2.5..-0.5, -6.0..6.0), sum(&wet, -4.0..4.0, -6.0..6.0));
    let beyond = sum(&wet, -2.5..-0.5, -6.0..-4.0);
    let (_, dry) = seen(lands(On::Ground, GREEN), bed, Some(-1.0));
    let (on_roof, dry_all) = (sum(&dry, 0.5..1.5, -3.0..3.0), sum(&dry, -4.0..4.0, -6.0..6.0));
    eprintln!("water {level} of {all}, {beyond} beyond the bed; dry {on_roof} of {dry_all}");
    assert!(level > 50 && level == all && beyond > 0, "{wet:?}");
    assert!(on_roof > 50 && on_roof == dry_all, "{dry:?}");
    // No water known: none is born.
    let mut none = stage(vec![("it".into(), lands(On::Water, GREEN))], roof, None);
    none.play("it", FxPlace::World(there(0.0, 0.0)), Some(1));
    none.wait(100);
    none.run(30);
    assert_eq!(none.shoot().lit(), 0, "counted, but dead at birth");
}

/// A running stream is told how much of it there is.
#[test]
fn an_amount_scales_what_runs() {
    let mut stage = stage(vec![("it".into(), card(Spawn::Rate(30.0), GREEN, 1.0))], roof, None);
    stage.play("it", FxPlace::World(there(0.0, 0.0)), Some(1));
    stage.wait(20);
    stage.app.world_mut().write_message(FxRequest::Amount(FxKey(1), 0.0));
    stage.run(70);
    assert_eq!((stage.stats().running, stage.stats().particles), (1, 0), "it runs on and bears nothing");
    stage.app.world_mut().write_message(FxRequest::Amount(FxKey(1), 0.5));
    stage.run(70);
    let half = stage.stats().particles;
    assert!((12..=18).contains(&half), "{half}");
}

/// The whole way: rain over a real roof, its map drawn by the shadow pass, copied, read by the births.
#[test]
#[ignore = "needs a GPU adapter"]
fn real_rain_lands_on_a_real_roof() {
    let mut stage = Stage::with(vec![("it".into(), lands(On::Ground, GREEN))], |app| {
        app.add_plugins(sf_precip_bevy::PrecipPlugin).insert_resource(WindOrigin(origin()));
    });
    let black = StandardMaterial { base_color: Color::BLACK, unlit: true, ..default() };
    let world = stage.app.world_mut();
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(black);
    // The roof is below the eye here, which so sees its top.
    let low = -0.5;
    for (size, top) in [(Vec3::new(40.0, 0.2, 40.0), GROUND), (Vec3::new(4.0, 0.2, 4.0), low)] {
        let mesh = world.resource_mut::<Assets<Mesh>>().add(Cuboid::from_size(size));
        world.spawn((Mesh3d(mesh), MeshMaterial3d(material.clone()), to_grid(there(0.0, f64::from(top) - 0.1)), ChildOf(stage.root)));
    }
    let sun = Transform::default().looking_to(Vec3::NEG_Y, Vec3::X);
    world.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, sun, ChildOf(stage.root)));
    // The level stands before it rains: nothing has a place yet.
    stage.run(5);
    let mut precip = stage.app.world_mut().resource_mut::<sf_precip_bevy::Precip>();
    // Rain nobody sees: no opacity.
    precip.slots[0] = Some(sf_precip_bevy::PrecipSlot { intensity: 1.0, color: Vec4::ZERO, ..default() });
    stage.play("it", FxPlace::World(there(0.0, 0.0)), Some(1));
    stage.wait(100);
    // Until the map's own pipelines are there and it was drawn again.
    for _ in 0..200 {
        stage.run(1);
        std::thread::sleep(Duration::from_millis(5));
    }
    let seen = bands(&stage.shoot());
    let (on_roof, on_ground, all) = (sum(&seen, -1.0..0.0, -3.0..3.0), sum(&seen, -4.0..-1.0, -6.0..6.0), sum(&seen, -4.0..4.0, -6.0..6.0));
    eprintln!("real rain: roof {on_roof}, ground {on_ground}, all {all}, {:?}", stage.app.world().resource::<sf_precip_bevy::PrecipOcclusionStats>());
    assert!(on_roof > 50 && on_ground > 50 && on_roof + on_ground == all, "{seen:?}");
}
