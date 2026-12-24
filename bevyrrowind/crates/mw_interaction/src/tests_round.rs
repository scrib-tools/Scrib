//! BG-526: a round thing falls into staves, ends and hoops. The shipped barrel, and a made-up one from a file.

use glam::{Vec2, Vec3};

use crate::break_class::{BreakClasses, PieceOf, tests::class};
use crate::debris::{ShellPiece, shell_pieces};
use crate::tunables::DebrisParams;

/// The prisms of a piece in the object's frame: plan and heights.
fn placed(p: &ShellPiece) -> Vec<(Vec<Vec2>, [f32; 2])> {
    let middle = Vec2::new(p.local.x, p.local.z);
    p.prisms.iter().map(|q| (q.plan.iter().map(|c| *c + middle).collect(), [p.local.y - q.half_y, p.local.y + q.half_y])).collect()
}

/// How far two convex plans are apart along the best of their sides' normals (the separating axis test).
fn apart(a: &[Vec2], b: &[Vec2]) -> f32 {
    let normals = |p: &[Vec2]| (0..p.len()).map(|i| (p[(i + 1) % p.len()] - p[i]).perp().normalize_or_zero()).collect::<Vec<_>>();
    let span = |p: &[Vec2], n: Vec2| p.iter().map(|c| c.dot(n)).fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), d| (l.min(d), h.max(d)));
    let gap = |n: Vec2| (span(a, n).0 - span(b, n).1).max(span(b, n).0 - span(a, n).1);
    normals(a).into_iter().chain(normals(b)).map(gap).fold(f32::NEG_INFINITY, f32::max)
}

fn assert_disjoint(pieces: &[ShellPiece]) {
    for (i, a) in pieces.iter().enumerate() {
        for (j, b) in pieces.iter().enumerate().skip(i + 1) {
            for (pa, ya) in placed(a) {
                for (pb, yb) in placed(b) {
                    let up = (ya[0] - yb[1]).max(yb[0] - ya[1]);
                    assert!(up.max(apart(&pa, &pb)) > 1e-3, "pieces {i} and {j} touch");
                }
            }
        }
    }
}

fn assert_inside(pieces: &[ShellPiece], half: Vec3) {
    for p in pieces {
        assert!(((p.local.abs() + p.half) - half).max_element() <= 1e-4, "{p:?} leaves {half:?}");
        assert!(p.half.min_element() > 0.0 && p.mass > 0.0 && !p.prisms.is_empty(), "{p:?}");
    }
}

#[test]
fn a_barrel_falls_into_staves_ends_and_iron_hoops() {
    let p = DebrisParams::default();
    // Round, then squeezed: no two pieces overlap at the start either way.
    for half in [Vec3::new(0.35, 0.5, 0.35), Vec3::new(0.35, 0.5, 0.25)] {
        let pieces = shell_pieces(half, class("barrel").pieces, &p);
        let (staves, rest) = pieces.split_at(10);
        let (ends, hoops) = rest.split_at(4);
        assert_eq!(hoops.len(), 4, "two hoops in two arcs each");
        assert!(staves.iter().all(|s| (s.half.y - half.y).abs() < 1e-5 && s.of == PieceOf::Wood && s.prisms.len() == 1));
        assert!(ends[..2].iter().all(|e| e.local.y < -0.4) && ends[2..].iter().all(|e| e.local.y > 0.4), "{ends:?}");
        assert!(hoops.iter().all(|h| h.of == PieceOf::Metal && h.prisms.len() == 5 && (h.half.y - 0.02).abs() < 1e-5), "{hoops:?}");
        assert_disjoint(&pieces);
        assert_inside(&pieces, half);
        // The staves close a ring: their directions from the middle go once around.
        let angle = |s: &ShellPiece| s.local.z.atan2(s.local.x).rem_euclid(std::f32::consts::TAU);
        assert!(staves.windows(2).all(|w| angle(&w[0]) < angle(&w[1])), "in order around");
    }
}

/// One more round thing needs a file: here one with an open top, three hoops and no boards named.
#[test]
fn a_file_gives_a_round_thing_its_own_numbers() {
    let tub = r#"[define(kind: "mw.break.class", id: "tub", value: (material: "wood", health: points(5.0),
        pieces: (of: wood, round: (sides: 7, hoops: (count: 3, of: cloth, width_m: 0.03)))))]"#;
    let (classes, issues) = BreakClasses::from_files(&[tub]);
    assert!(issues.is_empty(), "{issues:?}");
    let cut = classes.get("tub").expect("the tub").pieces;
    let pieces = shell_pieces(Vec3::new(0.4, 0.2, 0.4), cut, &DebrisParams::default());
    assert_eq!(pieces.len(), 7 + 1 + 3);
    assert_disjoint(&pieces);
    // A tiny one keeps every piece it can and none is broken.
    let half = Vec3::new(0.03, 0.02, 0.03);
    assert_inside(&shell_pieces(half, cut, &DebrisParams::default()), half);
    for wrong in ["sides: 2", "sides: 8, ends: 0", "sides: 8, hoops: (count: 1, of: metal, width_m: 0.0)", "sides: 4, hoops: (count: 1, of: metal, width_m: 0.1, parts: 5)"] {
        let file = tub.replace("sides: 7, hoops: (count: 3, of: cloth, width_m: 0.03)", wrong);
        let (classes, issues) = BreakClasses::from_files(&[file.as_str()]);
        assert!(classes.get("tub").is_none() && issues.len() == 1, "{wrong}: {issues:?}");
    }
}
