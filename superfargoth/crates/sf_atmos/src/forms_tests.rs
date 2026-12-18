//! Cloud forms (`weather/cloud-forms.md`): the bake, the atlas and the placement. Shapes under made-up names: no real recipe.
#![allow(clippy::float_cmp, reason = "exact zeros and ones")]

use glam::{Vec2, Vec3};

use crate::forms::{
    bake_form, form_base, form_envelope, form_strength, form_sun, FormAtlas, FormGroup, FormPlacement, FormRecipe, FormSet, FormSpread, FORM_SEEDS, FORM_SIZE,
    MAX_FORM_SLOTS,
};

fn group(count: u32, at: Vec3, spread: Vec3, radius: Vec3) -> FormGroup {
    FormGroup { count, at, spread, within: FormSpread::Disc, radius: [radius, radius], blend: 0.05, billow_size: [0.2, 0.5], ..FormGroup::default() }
}

/// A thin stalk under a wide cap: what a height profile over a coverage map cannot draw.
fn mushroom() -> FormRecipe {
    FormRecipe {
        aspect: 1.0,
        edge: 0.05,
        warp: 0.0,
        lumps: 0.0,
        lump_size: 0.2,
        groups: vec![
            FormGroup { grounded: true, ..group(1, Vec3::ZERO, Vec3::ZERO, Vec3::new(0.15, 0.4, 0.15)) },
            group(1, Vec3::new(0.0, 0.8, 0.0), Vec3::ZERO, Vec3::new(0.7, 0.12, 0.7)),
        ],
        ..FormRecipe::default()
    }
}

fn lumps() -> FormRecipe {
    FormRecipe { aspect: 0.6, edge: 0.1, warp: 0.0, lumps: 0.0, lump_size: 0.2, groups: vec![FormGroup { billows: 6, ..group(12, Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.5, 0.2, 0.5), Vec3::splat(0.2)) }], ..FormRecipe::default() }
}

#[test]
fn a_form_is_deterministic_varies_with_its_seed_and_is_empty_on_every_face() {
    let a = bake_form(&lumps(), 3);
    assert_eq!(a, bake_form(&lumps(), 3));
    assert_ne!(a, bake_form(&lumps(), 4));
    assert!(a.contains(&255), "it has a core");
    let [nx, ny, nz] = FORM_SIZE;
    for (i, v) in a.iter().enumerate() {
        let (x, y, z) = (i % nx, (i / nx) % ny, i / (nx * ny));
        if x == 0 || y == 0 || z == 0 || x == nx - 1 || y == ny - 1 || z == nz - 1 {
            assert_eq!(*v, 0, "texel {x} {y} {z}: a filled face bleeds into the next slot");
        }
    }
}

#[test]
fn a_form_hangs_over_clear_air() {
    let atlas = FormAtlas::bake(&[mushroom()]);
    let under_the_cap = Vec2::new(0.5, 0.0);
    assert!(atlas.sample(0, under_the_cap, 0.8) > 0.5, "the cap");
    assert_eq!(atlas.sample(0, under_the_cap, 0.3), 0.0, "clear air under it");
    assert!(atlas.sample(0, Vec2::ZERO, 0.3) > 0.5, "the stalk");
}

#[test]
fn lumps_and_bends_roughen_a_form_without_growing_it_out_of_its_volume() {
    let plain = bake_form(&lumps(), 3);
    let rough = bake_form(&FormRecipe { lumps: 0.04, lump_size: 0.15, ..lumps() }, 3);
    let bent = bake_form(&FormRecipe { warp: 0.08, ..lumps() }, 3);
    assert!(rough.iter().zip(&plain).all(|(r, p)| r <= p), "creases only cut in");
    assert!(rough.iter().zip(&plain).any(|(r, p)| r < p) && rough.contains(&255), "and leave a core");
    assert_ne!(bent, plain);
    let [nx, ny, nz] = FORM_SIZE;
    assert!(bent.iter().enumerate().all(|(i, v)| *v == 0 || !(i % nx == 0 || (i / nx) % ny == 0 || i / (nx * ny) == nz - 1)), "faces stay empty");
}

#[test]
fn a_form_gets_back_the_sun_its_weathers_deck_holds_back() {
    assert_eq!(form_sun(0.2, 0.0), 1.0, "as the deck");
    assert!((form_sun(0.2, 1.0) * 0.2 - 1.0).abs() < 1e-5, "the whole sun");
    assert_eq!(form_sun(1.0, 1.0), 1.0, "a weather that holds nothing back");
}

#[test]
#[allow(clippy::cast_precision_loss)]
fn the_atlas_stacks_every_recipes_variants_and_stops_at_the_texture_limit() {
    let atlas = FormAtlas::bake(&[lumps(), mushroom()]);
    assert_eq!(atlas.slots, 2 * FORM_SEEDS);
    assert_eq!(atlas.size().iter().product::<u32>() as usize, atlas.data.len(), "a part-filled last row too");
    assert_eq!(atlas.sample(FORM_SEEDS, Vec2::new(0.5, 0.0), 0.3), 0.0, "the second recipe's slots hold the second recipe");
    assert_eq!(FormAtlas::bake(&[]), FormAtlas::default());
    let many = vec![FormRecipe { groups: Vec::new(), ..lumps() }; 20];
    let full = FormAtlas::bake(&many);
    assert!(full.slots <= MAX_FORM_SLOTS && full.size().iter().all(|s| *s <= 2048), "{:?}", full.size());
    assert_eq!(full.size().iter().product::<u32>() as usize, full.data.len(), "the data fills the texture");
    // Every slot reads back its own form.
    for slot in [0, 1, 6] {
        let own = bake_form(&if slot < 4 { lumps() } else { mushroom() }, slot / FORM_SEEDS * FORM_SEEDS * 7919 + slot % FORM_SEEDS + 1);
        let [nx, ny, nz] = FORM_SIZE;
        let (i, j, k) = (nx / 2 + 3, ny / 4, nz / 2 - 5);
        let u = Vec2::new((i as f32 + 0.5) / nx as f32, (k as f32 + 0.5) / nz as f32) * 2.0 - Vec2::ONE;
        assert!((atlas.sample(slot, u, (j as f32 + 0.5) / ny as f32) - f32::from(own[(k * ny + j) * nx + i]) / 255.0).abs() < 1e-3, "slot {slot}");
    }
}

#[test]
fn coverage_fills_the_cells_one_by_one_and_no_cell_jumps() {
    for rank in [0.0, 0.3, 0.99] {
        assert_eq!(form_strength(0.0, 2.0, rank), 0.0, "clear sky, rank {rank}");
        assert!((form_strength(1.0, 1.0, rank) - 1.0).abs() < 1e-5, "full, rank {rank}");
        let mut last = 0.0;
        for i in 0..=1000u16 {
            let s = form_strength(f32::from(i) / 1000.0, 2.0, rank);
            assert!(s >= last && s - last < 0.02, "rank {rank}: {last} -> {s}");
            last = s;
        }
    }
}

#[test]
fn the_sky_repeats_with_the_field_and_has_no_seam_at_a_cell_wall() {
    let atlas = FormAtlas::bake(&[lumps()]);
    let set = FormSet { first: 0, count: FORM_SEEDS };
    let place = FormPlacement::new(45_000.0, 7_000.0, 2.0);
    assert_eq!(place.cells, 6);
    let at = |x: f32, z: f32| form_envelope(&atlas, place, set, Vec2::new(x, z), 0.3, 0.6);
    let (mut filled, mut last) = (0, at(0.0, 0.37));
    // A 10 m walk over the whole tile: the steepest edge rises over 0.1 of a >= 2.6 km radius.
    for i in 1..=4500u16 {
        let x = f32::from(i) / 4500.0;
        let v = at(x, 0.37);
        assert!((v - last).abs() < 0.12, "a jump at {x}: {last} -> {v}");
        assert!((v - at(x - 1.0, 1.37)).abs() < 0.02, "the field's wrap moves the clouds at {x}");
        filled += u32::from(v > 0.0);
        last = v;
    }
    assert!(filled > 200, "there are clouds on the walk");
    assert_eq!(form_envelope(&atlas, place, FormSet::default(), Vec2::splat(0.3), 0.3, 1.0), 0.0, "a genus without forms");
}

/// A deck of round heaps on a grid over a solid layer.
fn deck() -> FormRecipe {
    FormRecipe {
        aspect: 0.2,
        edge: 0.03,
        warp: 0.03,
        lumps: 0.008,
        sheet: true,
        layer: Some([0.0, 0.5, 0.1]),
        groups: vec![FormGroup {
            within: FormSpread::Grid,
            grid: [5, 4],
            stagger: 0.5,
            stray: 0.2,
            ..group(1, Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.05, 1.0), Vec3::new(0.12, 0.3, 0.12))
        }],
        ..FormRecipe::default()
    }
}

#[test]
fn a_sheet_meets_itself_at_its_edges_and_closes_the_sky() {
    let atlas = FormAtlas::bake(&[deck()]);
    // The same step across the seam as anywhere else: the steepest edge is 0.03 of a radius, a texel 0.02.
    for i in 0..200u16 {
        let z = f32::from(i) / 200.0;
        for h in [0.3, 0.6] {
            let (a, b) = (atlas.sample_sheet(0, Vec2::new(0.9995, z), h), atlas.sample_sheet(0, Vec2::new(0.0005, z), h));
            assert!((a - b).abs() < 0.1, "the seam along x at {z}, {h}: {a} {b}");
            let (a, b) = (atlas.sample_sheet(0, Vec2::new(z, 0.9995), h), atlas.sample_sheet(0, Vec2::new(z, 0.0005), h));
            assert!((a - b).abs() < 0.1, "the seam along z at {z}, {h}: {a} {b}");
        }
    }
    let set = FormSet { first: 0, count: FORM_SEEDS };
    let place = FormPlacement { sheet: true, ..FormPlacement::new(45_000.0, 12_000.0, 2.0) };
    let cover = |coverage: f32| {
        let hit = |i: u16| form_envelope(&atlas, place, set, Vec2::new(f32::from(i % 60), f32::from(i / 60)) / 60.0, 0.25, coverage) > 0.5;
        (0..3_600u16).filter(|i| hit(*i)).count()
    };
    assert_eq!(cover(1.0), 3_600, "a solid layer leaves no hole");
    assert!((200..3_400).contains(&cover(0.25)), "low coverage opens it in patches: {}", cover(0.25));
    assert_eq!(cover(0.0), 0);
    assert_eq!(form_envelope(&atlas, place, set, Vec2::splat(0.4), 0.25, 1.0), form_envelope(&atlas, place, set, Vec2::splat(0.4), 0.25, 1.0));
}

#[test]
fn a_grid_puts_a_puff_on_every_node_but_the_skipped() {
    // Heaps small enough to count: four by three, apart.
    let heaps = |skip: f32| {
        let dots = FormGroup { within: FormSpread::Grid, grid: [4, 3], skip, ..group(1, Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.0, 1.0), Vec3::new(0.1, 0.3, 0.1)) };
        let atlas = FormAtlas::bake(&[FormRecipe { aspect: 0.3, edge: 0.02, sheet: true, groups: vec![dots], ..FormRecipe::default() }]);
        (0..12u8).filter(|i| atlas.sample_sheet(0, Vec2::new((f32::from(i % 4) + 0.5) / 4.0, (f32::from(i / 4) + 0.5) / 3.0), 0.5) > 0.5).count()
    };
    assert_eq!(heaps(0.0), 12);
    assert!((2..11).contains(&heaps(0.5)), "{}", heaps(0.5));
}

#[test]
fn a_bowed_form_hangs_at_its_ends_and_aligned_forms_lie_along_the_wind() {
    let bar = |bow: f32| FormRecipe {
        aspect: 0.4,
        edge: 0.03,
        bow: Vec2::new(bow, 0.0),
        groups: vec![group(1, Vec3::new(0.0, 0.7, 0.0), Vec3::ZERO, Vec3::new(0.9, 0.15, 0.15))],
        ..FormRecipe::default()
    };
    let atlas = FormAtlas::bake(&[bar(0.6)]);
    assert!(atlas.sample(0, Vec2::ZERO, 0.7) > 0.5, "its middle stays");
    assert!(atlas.sample(0, Vec2::new(0.7, 0.0), 0.7 - 0.6 * 0.49) > 0.3, "its end hangs");
    assert_eq!(atlas.sample(0, Vec2::new(0.7, 0.0), 0.78), 0.0);
    // Long bars, turned 90 degrees: cloud runs much farther along z than along x.
    let atlas = FormAtlas::bake(&[bar(0.0)]);
    let set = FormSet { first: 0, count: FORM_SEEDS };
    let run = |turn: f32, along: Vec2| {
        let place = FormPlacement { turn: Some(turn), ..FormPlacement::new(45_000.0, 12_000.0, 2.0) };
        let (mut runs, mut last) = (0u32, false);
        for line in 0..20u16 {
            for i in 0..600u16 {
                let q = along * (f32::from(i) / 600.0) + Vec2::new(along.y, along.x) * (f32::from(line) / 20.0);
                let now = form_envelope(&atlas, place, set, q, 0.7, 1.0) > 0.3;
                runs += u32::from(now && !last);
                last = now;
            }
        }
        runs
    };
    let quarter = std::f32::consts::FRAC_PI_2;
    assert!(run(quarter, Vec2::X) > run(quarter, Vec2::Y) * 2, "{} {}", run(quarter, Vec2::X), run(quarter, Vec2::Y));
    assert!(run(0.0, Vec2::Y) > run(0.0, Vec2::X) * 2);
}

#[test]
fn a_smooth_form_keeps_what_the_noise_would_take() {
    let n = [0.4, 0.5, 0.5, 0.5];
    assert!((form_base(n, 0.7, 0.0) - 0.7).abs() < 1e-5, "its own body");
    assert!(form_base(n, 0.7, 1.0) < form_base(n, 0.7, 0.3) && form_base(n, 0.7, 0.3) < 0.7);
}

#[test]
fn the_noise_only_takes_cloud_away_from_a_form() {
    for n in [[0.0, 0.0, 0.0, 0.0], [1.0, 1.0, 1.0, 1.0], [0.6, 0.4, 0.5, 0.3]] {
        assert_eq!(form_base(n, 0.0, 1.0), 0.0);
        for e in [0.1, 0.5, 1.0] {
            assert!((0.0..=e).contains(&form_base(n, e, 1.0)), "{n:?} at {e}");
        }
    }
}

/// How much of the sky the forms cover from straight below, by coverage (`--nocapture`).
#[test]
#[ignore = "measurement: share of the sky under a form, before the noise carves it"]
fn print_the_sky_share_of_the_forms() {
    let atlas = FormAtlas::bake(&[lumps()]);
    let set = FormSet { first: 0, count: FORM_SEEDS };
    for fill in [1.0, 1.5, 2.0] {
        let place = FormPlacement::new(45_000.0, 7_000.0, fill);
        for coverage in [0.15, 0.5, 0.59, 0.75] {
            let mut hit = 0u32;
            for i in 0..40_000u16 {
                let q = Vec2::new(f32::from(i % 200) / 200.0, f32::from(i / 200) / 200.0);
                hit += u32::from((1..8u8).any(|h| form_envelope(&atlas, place, set, q, f32::from(h) / 8.0, coverage) > 0.1));
            }
            println!("fill {fill} coverage {coverage}: {:.0} % of the sky", f64::from(hit) / 400.0);
        }
    }
}

/// How bright the storm's clouds are from the ground: the shipped shader's march on the CPU (`march_low`, calm v2), the usual
/// clouds beside the forms, per part of the light (`--nocapture`).
#[test]
#[ignore = "measurement: luminance of the usual and the sculpted storm clouds"]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, clippy::too_many_lines, clippy::many_single_char_names)]
fn print_how_bright_the_forms_are() {
    use crate::density2::{cloud_base_profile, cloud_detail_genus, erode_octave, octave_weights, sharpen, weather_v2_genus, Shape2};
    use crate::light2::{ambient_in_scatter, beer3, in_scatter, powder_v2, Light2};
    use crate::noise2::{weather_texel, DetailKind, NoiseVolumes2, ShapeKind, DETAIL2_SIZE, SHAPE2_SIZE};
    use rayon::prelude::*;

    let noise = NoiseVolumes2::generate(ShapeKind::default(), DetailKind::default());
    let fetch = |data: &[u8], size: u32, p: Vec3, tile: f32| -> [f32; 4] {
        let n = i64::from(size);
        let i = (p / tile * size as f32).floor();
        let [x, y, z] = [i.x, i.y, i.z].map(|v| (v as i64).rem_euclid(n) as usize);
        let at = ((z * n as usize + y) * n as usize + x) * 4;
        std::array::from_fn(|c| f32::from(data[at + c]) / 255.0)
    };
    let atlas = FormAtlas::bake(&[storm()]);
    let set = FormSet { first: 0, count: FORM_SEEDS };
    let (base_m, thick, cover, map_density, wet) = (250.0, 2_000.0, 0.59, 2.2, 1.0_f32);
    // The shipped tunables' defaults (`sf_atmos_bevy` light2.rs, shape2.rs).
    let light = Light2 {
        steps: 6, step0_m: 80.0, eroded_samples: 2, crease: 0.8, ambient_scale: 2.0, ambient_bottom: 0.55, powder_depth_m: 150.0, strong_silver: true,
        g_fwd: 0.82, g_back: -0.25, fwd_weight: 0.72, sun_scale: 2.0, march_steps: 120, light_lod: false,
    };
    for (label, formed, cell, sun_scale) in [("usual", false, 0.0, 1.0), ("forms 7 km", true, 7_000.0, 1.0), ("forms 12 km", true, 12_000.0, 1.0), ("forms 12 km, sun given back", true, 12_000.0, form_sun(0.2, 1.0))] {
        let look = Shape2 {
            shape_tile_m: 2_048.0, mid_tile_m: 1_820.0, mid_amount: 0.11, fine_tile_m: 420.0, fine_amount: 0.78, erosion: 0.45, roughness: 1.0, lean_m: 600.0,
            top_narrow: 0.5, sharpness: 1.0, extinction_per_m: 0.008_55, field_tile_m: 45_000.0, curl_tile_m: 2_341.0, curl_m: 180.0, shadow_softness: 0.35,
            shadow_steps: 20, mip_bias: 0.0, genus: crate::GenusTable::default(),
        };
        let place = FormPlacement::new(look.field_tile_m, if cell > 0.0 { cell } else { 7_000.0 }, 2.0);
        let base_at = |p: Vec3| -> f32 {
            let h = (p.y - base_m) / thick;
            if !(0.0..=1.0).contains(&h) {
                return 0.0;
            }
            let n = fetch(&noise.shape, SHAPE2_SIZE, p, look.shape_tile_m);
            let q = Vec2::new(p.x, p.z) / look.field_tile_m;
            if formed {
                return form_base(n, form_envelope(&atlas, place, set, q, h, cover), 1.0);
            }
            let f = weather_texel(q);
            let (cov, _) = weather_v2_genus(cover, 1.0, [f[0], f[1]], 0.4);
            cloud_base_profile(n, h, [0.0, 0.04, 0.88, 1.0], cov, look.top_narrow * 2.0, 1.0)
        };
        let detail = |p: Vec3, tile: f32| {
            let t = fetch(&noise.detail, DETAIL2_SIZE, p, tile);
            [t[0], t[1], t[2]]
        };
        for sun_up in [35.0_f32, 65.0] {
            let l = Vec3::new(sun_up.to_radians().cos(), sun_up.to_radians().sin(), 0.0);
            let mut px: Vec<(f32, f32, f32, f32)> = (0..1_600u32)
                .into_par_iter()
                .filter_map(|i| {
                    let (az, el) = ((i % 40) as f32 / 40.0 * std::f32::consts::TAU, (4.0 + (i / 40) as f32).to_radians());
                    let rd = Vec3::new(el.cos() * az.cos(), el.sin(), el.cos() * az.sin());
                    let cos_t = rd.dot(l);
                    let (ds, mut t, mut through) = (50.0, 25.0, 1.0_f32);
                    let (mut sun, mut amb, mut near) = (0.0, 0.0, 0.0);
                    while t < 25_000.0 && through > 0.01 {
                        let p = Vec3::new(9_000.0, 300.0, 4_000.0) + rd * t;
                        let h = (p.y - base_m) / thick;
                        if h > 1.0 {
                            break;
                        }
                        let b = base_at(p);
                        let d0 = if b > 0.0 { cloud_detail_genus(b, detail(p, look.mid_tile_m), || detail(p, look.fine_tile_m), h, &look, 0.8) } else { 0.0 };
                        let d = sharpen(d0, look.sharpness) * map_density;
                        if d > 0.0 {
                            let sigma = d * look.extinction_per_m;
                            let (mut od, mut s, mut step) = (0.0, p, light.step0_m);
                            for k in 0..light.steps {
                                s += l * step;
                                let hs = (s.y - base_m) / thick;
                                if !(0.0..=1.0).contains(&hs) {
                                    break;
                                }
                                let b = base_at(s);
                                let b = if k < light.eroded_samples && b > 0.0 {
                                    erode_octave(b, detail(s, look.mid_tile_m), octave_weights(look.roughness), hs, look.erosion * 0.8, look.mid_amount)
                                } else {
                                    b * 0.8
                                };
                                od += b * map_density * step;
                                step *= 1.8;
                            }
                            od *= look.extinction_per_m * (1.0 + 2.0 * wet);
                            let ins = in_scatter(d0, h, light.crease);
                            let part = through * (1.0 - (-sigma * ds).exp());
                            // Lux of a storm's noon: the sun as the clouds get it (`deck_sun` 0.2), the sky's irradiance / pi.
                            sun += part * 20_000.0 * sun_scale * light.sun_scale * beer3(od, cos_t, &light) * powder_v2(sigma, light.powder_depth_m, cos_t) * ins;
                            let sky = 800.0 * light.ambient_bottom * (1.0 - h) + 1_200.0 * h;
                            amb += part * sky * light.ambient_scale * ambient_in_scatter(ins) * (1.0 - 0.6 * wet);
                            near += part * ins;
                            through -= part;
                        }
                        t += ds;
                    }
                    (through < 0.2).then_some((sun + amb, sun, amb, near))
                })
                .collect();
            px.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mean = |f: fn(&(f32, f32, f32, f32)) -> f32| px.iter().map(f).sum::<f32>() / px.len().max(1) as f32;
            let at = |q: f32| px.get((px.len() as f32 * q) as usize).map_or(0.0, |p| p.0);
            println!(
                "{label}, sun {sun_up}: {} of 1600 rays on cloud; nits p10 {:.0} p50 {:.0} p90 {:.0} p99 {:.0}; mean sun {:.0} sky {:.0} in-scatter {:.2}",
                px.len(), at(0.1), at(0.5), at(0.9), at(0.99), mean(|p| p.1), mean(|p| p.2), mean(|p| p.3)
            );
        }
    }
}

/// The storm the owner saw first (WE-26 run 1), for the measurements.
fn storm() -> FormRecipe {
    let g = |count, at: [f32; 3], spread: [f32; 3], lo: [f32; 3], hi: [f32; 3]| FormGroup { radius: [lo.into(), hi.into()], ..group(count, at.into(), spread.into(), Vec3::ONE) };
    FormRecipe {
        aspect: 1.0,
        edge: 0.12,
        warp: 0.0,
        lumps: 0.0,
        lump_size: 0.2,
        groups: vec![
            g(1, [-0.08, 0.09, 0.0], [0.0; 3], [0.55, 0.12, 0.33], [0.55, 0.12, 0.33]),
            FormGroup { within: FormSpread::Box, grounded: true, ..g(34, [0.0; 3], [0.5, 0.0, 0.21], [0.08, 0.05, 0.07], [0.19, 0.26, 0.18]) },
            FormGroup { grounded: true, taper: 0.2, billows: 14, billow_size: [0.4, 0.8], ..g(17, [-0.14, 0.0, 0.0], [0.26, 0.0, 0.26], [0.09, 0.4, 0.09], [0.16, 0.46, 0.16]) },
            g(1, [0.1, 0.8, 0.05], [0.0; 3], [0.8, 0.1, 0.42], [0.8, 0.1, 0.42]),
            g(26, [0.1, 0.8, 0.0], [0.58, 0.04, 0.26], [0.12, 0.03, 0.06], [0.28, 0.08, 0.16]),
        ],
        ..FormRecipe::default()
    }
}
