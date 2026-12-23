//! `IN1d1` exact tests: the shell cut of a crate (8 pieces, face counts, disjoint, inside, wall
//! thickness), a pot (5, no lid), a sack (whole faces), masses, determinism and the set's name.

use glam::Vec3;
use sf_records::RecordId;

use crate::break_class::tests::class;
use crate::breakable::{Breakable, destructible_def};
use crate::debris::{ShellPiece, debris_set, shell_pieces};
use crate::tunables::{BreakParams, DebrisParams};

const EPS: f32 = 1e-5;

/// The axis a piece is thinnest along (its face's normal).
fn normal_axis(p: &ShellPiece) -> usize {
    let h = p.half.to_array();
    (0..3).min_by(|&a, &b| h[a].total_cmp(&h[b])).unwrap_or(0)
}

/// Every pair separated by a gap on some axis (no two boxes touch).
fn assert_disjoint(pieces: &[ShellPiece]) {
    for (i, a) in pieces.iter().enumerate() {
        for (j, b) in pieces.iter().enumerate().skip(i + 1) {
            let (amin, amax) = (a.local - a.half, a.local + a.half);
            let (bmin, bmax) = (b.local - b.half, b.local + b.half);
            let apart = (0..3).any(|k| amax[k] + 1e-4 <= bmin[k] || bmax[k] + 1e-4 <= amin[k]);
            assert!(apart, "pieces {i} and {j} touch: {a:?} {b:?}");
        }
    }
}

fn assert_inside(pieces: &[ShellPiece], half: Vec3) {
    for p in pieces {
        assert!(((p.local.abs() + p.half) - half).max_element() <= EPS, "{p:?} leaves {half:?}");
        assert!(p.half.min_element() > 0.0, "{p:?}");
    }
}

#[test]
fn crate_cuts_eight_disjoint_planks() {
    let p = DebrisParams::default();
    let half = Vec3::splat(0.5);
    let pieces = shell_pieces(half, class("crate").pieces, &p);
    assert_eq!(pieces.len(), 8);
    // Face order -x +x -z +z (one strip each: 4 each, trimmed to 1), -y +y (two strips each).
    let faces: Vec<(usize, bool)> = pieces.iter().map(|q| (normal_axis(q), q.local[normal_axis(q)] > 0.0)).collect();
    assert_eq!(faces, [(0, false), (0, true), (2, false), (2, true), (1, false), (1, false), (1, true), (1, true)]);
    for q in &pieces {
        assert!((q.half[normal_axis(q)] * 2.0 - 0.03).abs() < EPS, "{q:?} not 0.03 thick");
    }
    assert_disjoint(&pieces);
    assert_inside(&pieces, half);
    // The -x wall spans the whole side: 0.03 x 1 x 1 m of wood at 500 kg/m^3.
    assert!((pieces[0].half - Vec3::new(0.015, 0.5, 0.5)).abs().max_element() < EPS, "{:?}", pieces[0]);
    assert!((pieces[0].local - Vec3::new(-0.485, 0.0, 0.0)).abs().max_element() < EPS, "{:?}", pieces[0]);
    assert!((pieces[0].mass - 15.0).abs() < 1e-3, "{:?}", pieces[0]);
    // The z walls sit between the x walls, inset by the gap at the joints.
    assert!((pieces[2].half.x - (0.47 - 0.005)).abs() < EPS, "{:?}", pieces[2]);
    // The bottom's two strips split x (its longer side, ties to x) with a gap on the cut.
    let (b0, b1) = (pieces[4], pieces[5]);
    assert!(b0.local.x < 0.0 && b1.local.x > 0.0, "{b0:?} {b1:?}");
    assert!((b1.local.x - b1.half.x) - (b0.local.x + b0.half.x) - 0.01 > -EPS, "cut gap {b0:?} {b1:?}");
}

#[test]
fn pot_cuts_five_without_lid() {
    let p = DebrisParams::default();
    let half = Vec3::new(0.1, 0.15, 0.1);
    let pieces = shell_pieces(half, class("pottery").pieces, &p);
    assert_eq!(pieces.len(), 5);
    assert!(pieces.iter().all(|q| !(normal_axis(q) == 1 && q.local.y > 0.0)), "a lid: {pieces:?}");
    for q in &pieces {
        assert!((q.half[normal_axis(q)] * 2.0 - 0.012).abs() < EPS, "{q:?} not 0.012 thick");
    }
    assert_disjoint(&pieces);
    assert_inside(&pieces, half);
}

#[test]
fn sack_keeps_whole_faces() {
    // Long faces that would cut into strips in wood stay whole scraps in cloth.
    let pieces = shell_pieces(Vec3::new(0.3, 0.6, 0.3), class("sack").pieces, &DebrisParams::default());
    assert_eq!(pieces.len(), 5);
    assert_disjoint(&pieces);
}

#[test]
fn masses_are_density_times_volume() {
    let p = DebrisParams::default();
    for (name, density) in [("crate", 500.0), ("barrel", 500.0), ("urn", 2000.0), ("glass", 2500.0), ("sack", 300.0)] {
        for q in shell_pieces(Vec3::new(0.4, 0.5, 0.3), class(name).pieces, &p) {
            let volume = 8.0 * q.half.x * q.half.y * q.half.z;
            assert!((q.mass - density * volume).abs() <= 1e-4 * q.mass.max(1.0), "{name} {q:?}");
        }
    }
    // A tuned density reaches its material only.
    let heavy = DebrisParams { clay: crate::tunables::ShellMaterial { density_kg_m3: 4000.0, ..p.clay }, ..p };
    let (a, b) = (shell_pieces(Vec3::splat(0.2), class("urn").pieces, &p), shell_pieces(Vec3::splat(0.2), class("urn").pieces, &heavy));
    assert!((b[0].mass - 2.0 * a[0].mass).abs() < 1e-4, "{a:?} {b:?}");
    assert_eq!(shell_pieces(Vec3::splat(0.2), class("crate").pieces, &p), shell_pieces(Vec3::splat(0.2), class("crate").pieces, &heavy));
}

#[test]
fn same_input_same_output_and_set_names() {
    let p = DebrisParams::default();
    for name in ["crate", "barrel", "urn", "sack", "pottery", "glass"] {
        let half = Vec3::new(0.35, 0.45, 0.25);
        assert_eq!(shell_pieces(half, class(name).pieces, &p), shell_pieces(half, class(name).pieces, &p), "{name}");
        assert!(shell_pieces(half, class(name).pieces, &p).len() <= p.pieces_max as usize, "{name}");
    }
    assert_eq!(debris_set(&RecordId::new("Contain_Crate_01")), RecordId::new("mw_debris:contain_crate_01"));
    let d = destructible_def(&RecordId::new("contain_crate_01"), &Breakable { class: class("crate"), spills: true }, &BreakParams::default())
        .expect("a def");
    assert_eq!(d.stages[0].debris.as_slice(), &[RecordId::new("mw_debris:contain_crate_01")]);
}
