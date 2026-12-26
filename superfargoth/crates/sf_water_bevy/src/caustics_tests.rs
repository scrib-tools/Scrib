//! U5b1: the caustics array's size per tier, the frame's gating, the margin, the uniform and the
//! once-per-frame guard (spec `water-caustics.md` "U5: caustics", "Test").

#![allow(clippy::float_cmp)] // the uniform carries the twin's values exactly

use bevy_math::{UVec4, Vec3};
use sf_water::caustics::{flat_refracted, plane_depths};

use crate::caustics::margin_texels;
use crate::{CausticsDepthMode, CausticsDims, CausticsFrame, CausticsGuard, CausticsUniform, WaterCausticsSettings, WaterQuality, MAX_CAUSTICS_PLANES};

#[allow(clippy::unnecessary_wraps)] // compared with `WaterQuality::caustics`
const fn dims(planes: u32, grid: u32) -> Option<CausticsDims> {
    Some(CausticsDims { planes, grid, mips: 1 })
}

/// The planes arm: the default mode is one plane and mips (owner 2026-12-15), these tests pin the planes.
fn planes_settings() -> WaterCausticsSettings {
    WaterCausticsSettings { depth_mode: CausticsDepthMode::Planes, ..WaterCausticsSettings::default() }
}

/// The shipped default is the one-plane mode (measured -0.49 ms GPU), the planes stay a choice.
#[test]
fn default_depth_mode_is_one_plane() {
    assert_eq!(WaterCausticsSettings::default().depth_mode, CausticsDepthMode::Mip);
    assert_eq!(super::WATER_CAUSTICS_DEPTH_MODE.default_value(), "mip");
}

/// Low none, Medium 2 × 128², High and Ultra 4 × 256² at the default planes; the tier caps what the
/// tunable asks (Medium 2, High 8) and never goes under 2.
#[test]
fn caustics_array_follows_quality() {
    let planes = WaterCausticsSettings::default().planes;
    assert_eq!(WaterQuality::Low.caustics(planes), None);
    assert_eq!(WaterQuality::Medium.caustics(planes), dims(2, 128));
    assert_eq!(WaterQuality::High.caustics(planes), dims(4, 256));
    assert_eq!(WaterQuality::Ultra.caustics(planes), dims(4, 256));
    assert_eq!(WaterQuality::Medium.caustics(8), dims(2, 128));
    assert_eq!(WaterQuality::High.caustics(8), dims(8, 256));
    assert_eq!(WaterQuality::High.caustics(20), dims(u32::try_from(MAX_CAUSTICS_PLANES).expect("small"), 256));
    assert_eq!(WaterQuality::High.caustics(1), dims(2, 256));
    for q in [WaterQuality::Medium, WaterQuality::High, WaterQuality::Ultra] {
        assert_eq!(q.caustics(planes).map(|d| d.grid as usize), Some(q.resolution()), "{q:?}: one texel per FFT texel");
    }
}

/// Two water views in one frame: one raster; the next frame rasters again.
#[test]
fn caustics_raster_once_per_frame() {
    let guard = CausticsGuard::default();
    assert!(guard.claim(1), "first view of frame 1");
    assert!(!guard.claim(1), "second view of frame 1");
    assert!(guard.claim(2), "first view of frame 2");
    assert!(!guard.claim(2));
}

/// Noon sun (white, 100 klx) and a full moon (0.3 lx), toward each.
fn sky(sun_y: f32) -> Vec<(Vec3, Vec3)> {
    vec![(Vec3::splat(0.3), Vec3::new(0.0, 0.8, 0.6)), (Vec3::splat(100_000.0), Vec3::new(0.6, sun_y, 0.0).normalize())]
}

/// The frame is off with the switch off, on Low, with no light or every light below the horizon;
/// on, it keys on the brightest light (by day the sun), with the tier's planes at the geometric depths.
#[test]
fn caustics_frame_gates_and_keys_on_the_sun() {
    let s = planes_settings();
    let off = WaterCausticsSettings { enabled: false, ..s };
    assert_eq!(CausticsFrame::of(&off, WaterQuality::High, &sky(0.8), 1), None, "switch off");
    assert_eq!(CausticsFrame::of(&s, WaterQuality::Low, &sky(0.8), 1), None, "Low");
    assert_eq!(CausticsFrame::of(&s, WaterQuality::High, &[], 1), None, "no light");
    let night = [(Vec3::splat(100_000.0), Vec3::new(0.0, -0.5, 0.8).normalize())];
    assert_eq!(CausticsFrame::of(&s, WaterQuality::High, &night, 1), None, "sun below the horizon");

    let f = CausticsFrame::of(&s, WaterQuality::High, &sky(0.8), 7).expect("sun up");
    assert_eq!(f.key, 1, "the sun outshines the moon");
    assert!((f.to_sun - Vec3::new(0.6, 0.8, 0.0)).length() < 1e-6, "unit toward the sun");
    assert_eq!(f.dims, CausticsDims { planes: 4, grid: 256, mips: 1 });
    assert_eq!(f.tick, 7);
    let want = plane_depths(4, s.look.depth_min_m, s.look.depth_max_m);
    assert_eq!(&f.depths[..4], want.as_slice());
    assert!(f.depths[4..].iter().all(|&d| d == 0.0));
    // The moon alone above the horizon keys the frame at night.
    let moon = CausticsFrame::of(&s, WaterQuality::Medium, &sky(-0.5), 1).expect("moon up");
    assert_eq!((moon.key, moon.dims.planes), (0, 2));
}

/// The margin is `ceil(min(margin_m, L)·N/L)` texels: 1.5 m on the 4 m tile at 256² is 96, on the
/// 16 m tile at 128² 12; a margin past the tile is clamped to it (one tile, ≤ 9 aliases).
#[test]
fn margin_is_clamped_to_one_tile() {
    assert_eq!(margin_texels(1.5, 4.0, 256), 96);
    assert_eq!(margin_texels(1.5, 16.0, 128), 12);
    assert_eq!(margin_texels(1.51, 4.0, 256), 97, "rounds up");
    assert_eq!(margin_texels(6.0, 4.0, 256), 256, "clamped to the tile");
    assert_eq!(margin_texels(1.5, 0.0, 256), 0);
}

/// The uniform carries the twin's quantities: `1/n_w`, the flat refraction and its floor, the grid,
/// margin, target side and layer, the tile, texel and rest area, the clamp and the depths.
#[test]
fn caustics_uniform_carries_the_twins_quantities() {
    let s = planes_settings();
    let f = CausticsFrame::of(&s, WaterQuality::High, &sky(0.8), 1).expect("sun up");
    let u = CausticsUniform::new(&f, 3, 4.0);
    assert_eq!(u.grid, UVec4::new(256, 96, 448, 3));
    let h = 4.0 / 256.0;
    assert_eq!((u.tile.x, u.tile.y, u.tile.z, u.tile.w), (4.0, h, 0.5 * h * h, s.max_ratio));
    assert!((u.to_sun.w - 1.0 / sf_water::underwater::WATER_IOR).abs() < 1e-7);
    assert_eq!(u.flat.truncate(), flat_refracted(f.to_sun));
    assert_eq!(u.flat.w, sf_water::caustics::MIN_DESCENT);
    assert_eq!([u.depths[0].x, u.depths[0].y, u.depths[0].z, u.depths[0].w], [f.depths[0], f.depths[1], f.depths[2], f.depths[3]]);
}

/// U5c: the water draw's slots are all zero (0 planes: no apply) without a frame; with one they
/// carry strength × `s_dir`, the planes, the key light, the twin's `t0`, the fades and the plane
/// depths, and each body puts its own look in slot 0's y.
#[test]
fn caustics_slots_carry_the_frame() {
    use crate::WaterCausticsSlots;
    let settings = WaterCausticsSettings { strength: 1.5, ..planes_settings() };
    assert_eq!(WaterCausticsSlots::new(None, &settings, 0.8), WaterCausticsSlots::default());
    assert_eq!(WaterCausticsSlots::default().with_look(1.0)[0].z, 0.0, "off: 0 planes");
    let frame = CausticsFrame::of(&settings, WaterQuality::High, &sky(0.8), 1).expect("noon");
    let s = WaterCausticsSlots::new(Some(&frame), &settings, 0.8);
    let l = settings.look;
    assert!((s.0[0].x - 1.2).abs() < 1e-6, "strength x s_dir");
    assert_eq!((s.0[0].y, s.0[0].z), (0.0, 4.0));
    assert_eq!(s.0[1].truncate(), frame.to_sun);
    assert_eq!(s.0[2].truncate(), flat_refracted(frame.to_sun));
    assert_eq!(s.0[3].truncate(), Vec3::new(l.fade_in_m, l.fade_start_m, l.depth_max_m));
    assert_eq!((s.0[4].x, s.0[4].y), (l.view_fade_start_m, l.view_fade_end_m));
    let depths = plane_depths(4, l.depth_min_m, l.depth_max_m);
    assert_eq!([s.0[5].x, s.0[5].y, s.0[5].z, s.0[5].w], [depths[0], depths[1], depths[2], depths[3]]);
    assert_eq!(s.0[6], bevy_math::Vec4::ZERO, "unused planes");
    let body = s.with_look(0.2);
    assert_eq!(body[0].y, 0.2, "the body's look");
    assert_eq!(s.with_look(-1.0)[0].y, 0.0, "no negative look");
    assert_eq!(WaterCausticsSlots::new(Some(&frame), &settings, 2.0).0[0].x, 1.5, "s_dir at most 1");
}

/// U5c: `WaterLook` copies `WaterOptics::caustics` and packs it into the optics table's free `c.z`.
#[test]
fn look_carries_the_optics_caustics() {
    let optics = sf_water::WaterOptics { caustics: 0.2, ..sf_water::WaterOptics::default() };
    let look = crate::WaterLook::from_optics(&optics);
    assert_eq!(look.caustics, 0.2);
    assert_eq!(look.table()[2].z, 0.2);
    assert_eq!(crate::WaterLook::default().caustics, sf_water::WaterOptics::default().caustics);
}

/// U5c: the array image the material binds is the frame's size (the stand-in 1×1×1 without one),
/// every texel 1 (a flat bed before the first raster), an array view even with one layer, drawable.
#[test]
fn caustics_image_follows_its_dims() {
    use bevy_render::render_resource::{TextureUsages, TextureViewDimension};
    let one = crate::f16_bits(1.0).to_le_bytes();
    for (dims, side, layers) in [(None, 1, 1), (Some(CausticsDims { planes: 4, grid: 256, mips: 1 }), 256, 4)] {
        let image = crate::caustics::caustics_image(dims);
        let size = image.texture_descriptor.size;
        assert_eq!((size.width, size.height, size.depth_or_array_layers), (side, side, layers));
        assert_eq!(image.texture_view_descriptor.as_ref().and_then(|v| v.dimension), Some(TextureViewDimension::D2Array));
        assert!(image.texture_descriptor.usage.contains(TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST));
        let data = image.data.as_ref().expect("filled");
        assert_eq!(data.len(), 2 * (side * side * layers) as usize);
        assert!(data.chunks(2).all(|t| t == one), "every texel 1");
    }
}

/// The one-plane mode (spec "Depth modes", HDRP's form): one layer at `water.caustics.mip.plane_m`
/// with mips down to the tier's coarsest receiver mip (High 256²: 3 levels, Medium 128²: 2), the
/// slots carry the blend depth and that mip (planes: 0, 0). The image fills every level with 1 and
/// is no storage texture: the downsample chain renders its mips (BG-289), on every adapter.
#[test]
fn one_plane_mode_draws_one_plane_with_mips() {
    use bevy_render::render_resource::TextureUsages;
    use crate::WaterCausticsSlots;
    let s = WaterCausticsSettings { depth_mode: CausticsDepthMode::Mip, ..WaterCausticsSettings::default() };
    assert_eq!(s.dims(WaterQuality::High), Some(CausticsDims { planes: 1, grid: 256, mips: 3 }));
    assert_eq!(s.dims(WaterQuality::Medium), Some(CausticsDims { planes: 1, grid: 128, mips: 2 }));
    assert_eq!(s.dims(WaterQuality::Low), None);
    assert!(s.mip_downsample, "the chain is built by default");
    let off = WaterCausticsSettings { mip_downsample: false, ..s };
    assert_eq!(off.dims(WaterQuality::High), s.dims(WaterQuality::High), "the debug arm keeps the mips, unbuilt");
    assert!(!CausticsFrame::of(&off, WaterQuality::High, &sky(0.8), 1).expect("sun up").mip_downsample, "reaches the frame");
    assert_eq!(planes_settings().dims(WaterQuality::High), WaterQuality::High.caustics(4), "planes: the tier's");

    let f = CausticsFrame::of(&s, WaterQuality::High, &sky(0.8), 1).expect("sun up");
    assert_eq!((f.mode, f.dims.planes, f.depths[0]), (CausticsDepthMode::Mip, 1, s.look.mip_plane_m));
    assert!(f.depths[1..].iter().all(|&d| d == 0.0));
    assert_eq!(f.planes_drawn(false), 1, "the one plane every frame");
    let slots = WaterCausticsSlots::new(Some(&f), &s, 0.8);
    assert_eq!((slots.0[0].z, slots.0[4].z, slots.0[4].w), (1.0, s.look.mip_blend_m, 2.0));
    let planes = CausticsFrame::of(&planes_settings(), WaterQuality::High, &sky(0.8), 1).expect("sun up");
    assert_eq!((slots.0[4].x, slots.0[4].y), (s.look.view_fade_start_m, s.look.view_fade_end_m));
    let p = WaterCausticsSlots::new(Some(&planes), &planes_settings(), 0.8);
    assert_eq!((p.0[4].z, p.0[4].w), (0.0, 0.0), "planes: no mip blend");

    let image = crate::caustics::caustics_image(f.dims.into());
    assert_eq!((image.texture_descriptor.size.depth_or_array_layers, image.texture_descriptor.mip_level_count), (1, 3));
    assert!(image.texture_descriptor.usage.contains(TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING));
    assert!(!image.texture_descriptor.usage.contains(TextureUsages::STORAGE_BINDING), "no storage: the chain renders");
    assert_eq!(image.data.as_ref().map(Vec::len), Some(2 * (256 * 256 + 128 * 128 + 64 * 64)), "every mip filled");
    let bevy_image::ImageSampler::Descriptor(sampler) = &image.sampler else { panic!("own sampler") };
    assert_eq!(sampler.mipmap_filter, bevy_image::ImageFilterMode::Linear, "trilinear between the mips");
    assert_eq!(CausticsDepthMode::from_name("mip"), CausticsDepthMode::Mip);
    assert_eq!(CausticsDepthMode::from_name("planes"), CausticsDepthMode::Planes);
}

/// A light whose +Z (toward it) is `elevation_deg` up, north; and its `DirectionalLight`.
fn light_at(illuminance: f32, elevation_deg: f32) -> (bevy_light::DirectionalLight, bevy_transform::components::GlobalTransform) {
    let at = bevy_transform::components::GlobalTransform::from_rotation(bevy_math::Quat::from_rotation_x(-elevation_deg.to_radians()));
    (bevy_light::DirectionalLight { illuminance, color: bevy::color::Color::WHITE, ..bevy_light::DirectionalLight::default() }, at)
}

/// U3-T: a light's pair carries the atmosphere's share per channel and `surface_sun` sums
/// `sun_term` over those pairs; absent or 1 leaves the light as it is.
#[test]
fn pairs_carry_the_atmosphere_share() {
    use crate::caustics::light_pairs;
    use crate::medium::surface_sun;
    use crate::WaterLightTransmittance;
    let (light, at) = light_at(1000.0, 60.0);
    let dir = at.rotation() * Vec3::Z;
    assert!((dir.y - 60f32.to_radians().sin()).abs() < 1e-5, "60 deg up");
    let through = WaterLightTransmittance(Vec3::new(0.3, 0.2, 0.1));
    let pairs = light_pairs([(&light, &at, Some(&through))].into_iter());
    assert!((pairs[0].0 - Vec3::new(300.0, 200.0, 100.0)).abs().max_element() < 1e-3, "{:?}", pairs[0].0);
    assert_eq!(pairs[0].1, dir);
    assert_eq!(surface_sun(&pairs), sf_water::sun_term(pairs[0].0, dir));
    let one = WaterLightTransmittance::default();
    assert_eq!(one.0, Vec3::ONE);
    for t in [None, Some(&one)] {
        assert_eq!(light_pairs([(&light, &at, t)].into_iter()), vec![(Vec3::splat(1000.0), dir)], "{t:?}: as today");
    }
}

/// U3-T (U3-TV): a sun just over the horizon, dimmed and reddened by the atmosphere, still beats a
/// high moon as the key light, so caustics and shafts keep the same light.
#[test]
fn a_dimmed_low_sun_stays_the_key() {
    use crate::caustics::light_pairs;
    use crate::WaterLightTransmittance;
    let (sun, sun_at) = light_at(100_000.0, 2.0);
    let (moon, moon_at) = light_at(0.3, 40.0);
    let (sun_share, moon_share) = (WaterLightTransmittance(Vec3::new(0.05, 0.02, 0.01)), WaterLightTransmittance(Vec3::splat(0.8)));
    let pairs = light_pairs([(&sun, &sun_at, Some(&sun_share)), (&moon, &moon_at, Some(&moon_share))].into_iter());
    assert_eq!(sf_water::caustics::key_light(&pairs), Some(0));
    let frame = CausticsFrame::of(&planes_settings(), WaterQuality::High, &pairs, 1).expect("the sun is up");
    assert_eq!(frame.key, 0);
}

/// `water.caustics.every_plane`: on (the default) draws every plane every frame; off draws
/// `ceil(P/2)` of them round robin, so every plane is redrawn at least every second frame; fresh
/// targets draw them all. The frame carries `land_once` (default on).
#[test]
fn half_the_planes_round_robin_when_not_every_plane() {
    let s = planes_settings();
    assert!(s.land_once && s.every_plane, "land once, every plane by default");
    let frame = |every_plane: bool, planes: u32, tick: u64| {
        let settings = WaterCausticsSettings { planes, every_plane, ..s };
        CausticsFrame::of(&settings, WaterQuality::High, &sky(0.8), tick).expect("sun up")
    };
    for tick in 0..6 {
        assert_eq!(frame(true, 4, tick).planes_drawn(false), 0b1111, "default: all");
        assert_eq!(frame(false, 4, tick).planes_drawn(true), 0b1111, "fresh targets: all");
    }
    assert_eq!((0..4).map(|t| frame(false, 4, t).planes_drawn(false)).collect::<Vec<_>>(), [0b0011, 0b1100, 0b0011, 0b1100]);
    for planes in 2..=8_u32 {
        let k = planes.div_ceil(2);
        for start in 0..12_u64 {
            let pair = frame(false, planes, start).planes_drawn(false) | frame(false, planes, start + 1).planes_drawn(false);
            assert_eq!(pair, (1 << planes) - 1, "P {planes}: every plane within 2 frames from {start}");
            assert_eq!(frame(false, planes, start).planes_drawn(false).count_ones(), k, "P {planes}: ceil(P/2) a frame");
        }
    }
}

/// `water.caustics.sun_disc_deg`: 0 by default (today's picture: the resolve takes its plain path), and each plane's resolve
/// gets its own disc, in texels: 1.2 of them on High's 5 m plane under the real sun, more on a deeper one, capped.
#[test]
fn each_plane_resolves_with_its_own_sun_disc() {
    let s = WaterCausticsSettings::default();
    let frame = CausticsFrame::of(&s, WaterQuality::High, &sky(0.93), 1).expect("noon");
    assert_eq!(frame.sun_disc_deg, 0.0, "a point sun until the owner's look");
    let uniform = CausticsUniform::new(&frame, 3, 4.0);
    assert_eq!(uniform.with_disc(frame.sun_disc_deg, 5.0), uniform, "off: the same uniform");
    let texels = |z: f32| uniform.with_disc(0.53, z).disc.x;
    assert!((1.1..1.3).contains(&texels(5.0)), "{}", texels(5.0));
    assert!(texels(12.0) > 2.0 * texels(5.0));
    assert_eq!(uniform.with_disc(2.0, 30.0).disc.x, sf_water::caustics::MAX_DISC_TEXELS);
}
