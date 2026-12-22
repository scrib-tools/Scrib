//! The stand-in trees: they have their species' numbers, and their triangles face outwards.

use crate::{CanopySpecies, SpeciesDims, StandInShape, stand_in};

const BROAD: CanopySpecies =
    CanopySpecies { dims: SpeciesDims { height_m: 17.0, crown_m: 9.0 }, albedo: [0.03, 0.07, 0.01], rho: 1.2 };
/// Asks for a crown taller than the tree.
const NARROW: CanopySpecies =
    CanopySpecies { dims: SpeciesDims { height_m: 20.0, crown_m: 8.0 }, albedo: [0.02, 0.04, 0.02], rho: 9.0 };

#[test]
fn a_stand_in_has_its_species_size_and_colour() {
    for (species, crown_tall) in [(BROAD, 9.0 * 1.2), (NARROW, 20.0)] {
        let shape = StandInShape::default();
        let mesh = stand_in(&species, &shape);
        let of = |albedo: [f32; 3]| {
            let mut span = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
            for (p, c) in mesh.positions.iter().zip(&mesh.colors).filter(|(_, c)| c[..3] == albedo) {
                assert!((c[3] - 1.0).abs() < 1e-6);
                for i in 0..3 {
                    span[0][i] = span[0][i].min(p[i]);
                    span[1][i] = span[1][i].max(p[i]);
                }
            }
            span
        };
        let [low, high] = of(species.albedo);
        assert!((high[1] - species.dims.height_m).abs() < 1e-4, "its top at the tree's height: {high:?}");
        assert!((high[1] - low[1] - crown_tall).abs() < 1e-3 && low[1] > -1e-3, "{low:?} {high:?}");
        // The low-poly crown stays inside the round one and reaches nearly as far.
        assert!((0.93..=1.0001).contains(&((high[0] - low[0]) / species.dims.crown_m)), "{low:?} {high:?}");
        let [low, high] = of(shape.trunk_albedo);
        let wide = species.dims.crown_m * shape.trunk_width;
        assert!((high[0] - low[0] - wide).abs() < 1e-4 && (low[1] + wide).abs() < 1e-4, "{low:?} {high:?}");
    }
}

#[test]
fn every_triangle_faces_out_with_its_normals() {
    let mesh = stand_in(&BROAD, &StandInShape::default());
    assert_eq!((mesh.normals.len(), mesh.colors.len()), (mesh.positions.len(), mesh.positions.len()));
    let (triangles, rest) = mesh.indices.as_chunks::<3>();
    assert!(rest.is_empty() && triangles.len() < 120, "{} triangles", triangles.len());
    for triangle in triangles {
        let [p0, p1, p2] = triangle.map(|i| mesh.positions[i as usize]);
        let [u, v] = [p1, p2].map(|p| [0, 1, 2].map(|i| p[i] - p0[i]));
        let face = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        for i in *triangle {
            let normal = mesh.normals[i as usize];
            assert!((normal.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-4, "{normal:?}");
            assert!(face.iter().zip(normal).map(|(a, b)| a * b).sum::<f32>() > 0.0, "{triangle:?}: {face:?}, {normal:?}");
        }
    }
}
