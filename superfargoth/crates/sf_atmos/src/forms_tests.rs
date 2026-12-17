//! Cloud forms (`weather/cloud-forms.md`): the bake, the atlas and the placement. Shapes under made-up names: no real recipe.
#![allow(clippy::float_cmp, reason = "exact zeros and ones")]

use glam::{Vec2, Vec3};

use crate::forms::{
    bake_form, form_base, form_envelope, form_strength, FormAtlas, FormGroup, FormPlacement, FormRecipe, FormSet, FormSpread, FORM_SEEDS, FORM_SIZE,
    MAX_FORM_SLOTS,
};

fn group(count: u32, at: Vec3, spread: Vec3, radius: Vec3) -> FormGroup {
    FormGroup {
        count,
        at,
        spread,
        within: FormSpread::Disc,
        radius: [radius, radius],
        taper: 0.0,
        grounded: false,
        blend: 0.05,
        billows: 0,
        billow_size: [0.2, 0.5],
    }
}

/// A thin stalk under a wide cap: what a height profile over a coverage map cannot draw.
fn mushroom() -> FormRecipe {
    FormRecipe {
        aspect: 1.0,
        edge: 0.05,
        groups: vec![
            FormGroup { grounded: true, ..group(1, Vec3::ZERO, Vec3::ZERO, Vec3::new(0.15, 0.4, 0.15)) },
            group(1, Vec3::new(0.0, 0.8, 0.0), Vec3::ZERO, Vec3::new(0.7, 0.12, 0.7)),
        ],
    }
}

fn lumps() -> FormRecipe {
    FormRecipe { aspect: 0.6, edge: 0.1, groups: vec![FormGroup { billows: 6, ..group(12, Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.5, 0.2, 0.5), Vec3::splat(0.2)) }] }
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
fn the_atlas_stacks_every_recipes_variants_and_stops_at_the_texture_limit() {
    let atlas = FormAtlas::bake(&[lumps(), mushroom()]);
    let one = FORM_SIZE.iter().product::<usize>();
    assert_eq!((atlas.slots, atlas.data.len()), (2 * FORM_SEEDS, 2 * FORM_SEEDS as usize * one));
    assert_eq!(atlas.sample(FORM_SEEDS, Vec2::new(0.5, 0.0), 0.3), 0.0, "the second recipe's slots hold the second recipe");
    assert_eq!(FormAtlas::bake(&[]), FormAtlas::default());
    let many = vec![FormRecipe { groups: Vec::new(), ..lumps() }; 9];
    assert!(FormAtlas::bake(&many).slots <= MAX_FORM_SLOTS);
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

#[test]
fn the_noise_only_takes_cloud_away_from_a_form() {
    for n in [[0.0, 0.0, 0.0, 0.0], [1.0, 1.0, 1.0, 1.0], [0.6, 0.4, 0.5, 0.3]] {
        assert_eq!(form_base(n, 0.0), 0.0);
        for e in [0.1, 0.5, 1.0] {
            assert!((0.0..=e).contains(&form_base(n, e)), "{n:?} at {e}");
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
