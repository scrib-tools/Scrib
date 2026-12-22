//! The far forest agrees with the near trees: cover, height and colour come out of the instances themselves.

use crate::{CanopyCell, CanopySpecies, CanopyTile, Instance, InstanceSource, SpeciesDims, SyntheticForest, TileKey};

const TILE_M: f32 = 256.0;

fn species() -> Vec<CanopySpecies> {
    vec![
        CanopySpecies { dims: SpeciesDims { height_m: 12.0, crown_m: 8.0 }, albedo: [0.1, 0.2, 0.05], rho: 1.5 },
        CanopySpecies { dims: SpeciesDims { height_m: 20.0, crown_m: 6.0 }, albedo: [0.05, 0.1, 0.04], rho: 3.0 },
    ]
}

fn tree(x: f32, z: f32, species: u16, scale: f32) -> Instance {
    Instance { pos: [x, 5.0, z], yaw: 0.0, scale, up: [0.0, 1.0, 0.0], species, seed: 0, flags: 0 }
}

fn close(a: f32, b: f32) {
    assert!((a - b).abs() <= 1e-4 * b.abs().max(1.0), "{a} is not {b}");
}

#[test]
fn one_tree_covers_its_crown_in_its_own_cell_only() {
    let t = CanopyTile::from_instances(&[tree(40.0, 200.0, 0, 1.5)], &species(), TileKey::new(3, -2), TILE_M, 8);
    let cell = t.cell(1, 6); // 32 m cells
    let area = std::f32::consts::PI * 6.0 * 6.0;
    close(cell.cover, 1.0 - (-area / (32.0 * 32.0)).exp());
    close(cell.height_m, 18.0);
    close(cell.albedo[1], 0.2);
    close(cell.rho, 1.5);
    assert_eq!(t.cells.iter().filter(|c| c.cover > 0.0).count(), 1, "neighbours stay empty");
}

/// The near and the far forest agree: the crown area recovered from the cells is the crown area of the instances
/// the near tiers draw, cell by cell, and a cell has cover exactly when a tree stands in it.
#[test]
fn far_cover_is_the_near_trees() {
    let forest = SyntheticForest {
        seed: 7,
        density_per_ha: 60.0,
        species_count: 2,
        scale: [0.7, 1.4],
        relief_m: 30.0,
        relief_wavelength_m: 900.0,
    };
    let (sp, n) = (species(), 16_u32);
    let cell_m = TILE_M / 16.0;
    let mut scratch = Vec::new();
    for key in [TileKey::new(0, 0), TileKey::new(-41, 17)] {
        let far = CanopyTile::measure(&forest, &sp, key, TILE_M, n, &mut scratch);
        let mut near = Vec::new();
        forest.tile(key, TILE_M, &mut near);
        let mut area = vec![0.0_f64; (n * n) as usize];
        for i in &near {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (x, z) = ((i.pos[0] / cell_m) as usize, (i.pos[2] / cell_m) as usize);
            let r = f64::from(sp[usize::from(i.species)].dims.crown_m * i.scale) * 0.5;
            area[z * n as usize + x] += std::f64::consts::PI * r * r;
        }
        for (cell, area) in far.cells.iter().zip(&area) {
            assert_eq!(cell.cover > 0.0, *area > 0.0);
            let recovered = -f64::from(-cell.cover).ln_1p() * f64::from(cell_m * cell_m);
            assert!((recovered - area).abs() < 0.01 + area * 1e-3, "{recovered} m² of crowns, the trees have {area}");
        }
    }
}

#[test]
fn a_clearing_and_strange_input_stay_empty() {
    let bad = [tree(1.0, 1.0, 9, 1.0), tree(1.0, 1.0, 0, f32::NAN), tree(1.0, 1.0, 0, -1.0)];
    for trees in [&[][..], &bad[..]] {
        let t = CanopyTile::from_instances(trees, &species(), TileKey::default(), TILE_M, 4);
        assert!(t.cells.iter().all(|c| *c == CanopyCell::default()));
    }
    // The far edge belongs to the last cell, and a packed stand never reaches full cover.
    let packed = vec![tree(TILE_M, TILE_M, 0, 4.0); 5000];
    let t = CanopyTile::from_instances(&packed, &species(), TileKey::default(), TILE_M, 4);
    assert!(t.cell(3, 3).cover < 1.0 && t.cell(3, 3).cover > 0.99);
}

#[test]
fn a_coarser_cell_keeps_the_mean_cover_and_ignores_the_height_of_open_ground() {
    let wood = CanopyCell { cover: 0.8, height_m: 12.0, albedo: [0.1, 0.2, 0.05], rho: 1.5 };
    let merged = CanopyCell::merge(&[wood, CanopyCell::default(), CanopyCell::default(), wood]);
    close(merged.cover, 0.4);
    close(merged.height_m, 12.0);
    close(merged.albedo[1], 0.2);
    close(merged.rho, 1.5);
    assert_eq!(CanopyCell::merge(&[]), CanopyCell::default());
}
