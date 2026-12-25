//! What the wind does to each vertex of a tree ([`wind_paint`]), found from its geometry alone: branches swing by where they
//! are, leaf cards move about their stalk. The trunk's own sway needs nothing per vertex. Read by
//! `sf_bigworld_bevy/src/shaders/tree_wind.wesl`.

use std::collections::HashMap;

/// How much of the tree's height over the ground a part's lowest vertex may be for it to stand there.
// tunables: const (how a part is told apart: a trunk's or a whole tree on crossed cards, never a leaf)
const STANDS_BELOW: f32 = 0.02;

/// Where a tree stands in its own model: the foot is `lift_m` under the origin, the top `height_m` over the foot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeFrame {
    pub lift_m: f32,
    pub height_m: f32,
}

/// `[branch weight, branch phase, leaf weight, leaf phase]` of every vertex, each in 0..=1 (a phase is a share of a turn). The
/// weights are in heights of the tree. `leaves`: the mesh's material is one of leaves, cut out or seen from both sides.
#[must_use]
pub fn wind_paint(positions: &[[f32; 3]], indices: &[u32], frame: TreeFrame, leaves: bool) -> Vec<[f32; 4]> {
    let height = frame.height_m.max(f32::MIN_POSITIVE);
    let share = |p: &[f32; 3]| ((p[1] + frame.lift_m) / height).clamp(0.0, 1.0);
    let mut out: Vec<[f32; 4]> = positions
        .iter()
        .map(|p| {
            let out = (p[0].hypot(p[2]) / height).min(1.0);
            // Plus zero: -0 and 0 are one place.
            let angle = (p[2] + 0.0).atan2(p[0] + 0.0) / std::f32::consts::TAU;
            [out * share(p), (angle + share(p)).rem_euclid(1.0), 0.0, 0.0]
        })
        .collect();
    if !leaves {
        return out;
    }
    let parts = parts(positions, indices);
    let mut stalks: HashMap<usize, (usize, f32)> = HashMap::new();
    for (v, part) in parts.iter().enumerate() {
        let (stalk, lowest) = stalks.entry(*part).or_insert((v, f32::MAX));
        *lowest = lowest.min(share(&positions[v]));
        let key = |i: usize| {
            let [x, y, z] = positions[i];
            [x.hypot(z), y, x, z]
        };
        if key(v).partial_cmp(&key(*stalk)).is_some_and(std::cmp::Ordering::is_lt) {
            *stalk = v;
        }
    }
    for (v, part) in parts.iter().enumerate() {
        let (stalk, lowest) = stalks[part];
        if lowest > STANDS_BELOW {
            let ([x, y, z], [sx, sy, sz]) = (positions[v], positions[stalk]);
            out[v][2] = ((x - sx).hypot(y - sy).hypot(z - sz) / height).min(1.0);
            out[v][3] = phase_of(positions[stalk]);
        }
    }
    out
}

/// A phase of the place's own.
fn phase_of(at: [f32; 3]) -> f32 {
    let word = |v: f32| u64::from((v + 0.0).to_bits());
    let seed = crate::hash::mix64((word(at[0]) << 32) ^ word(at[1])) ^ word(at[2]);
    #[allow(clippy::cast_precision_loss, reason = "16 bits")]
    let phase = (crate::hash::mix64(seed) >> 48) as f32 / 65_535.0;
    phase
}

/// For every vertex the number of its part: vertices at one place are one, and so is what a triangle joins.
fn parts(positions: &[[f32; 3]], indices: &[u32]) -> Vec<usize> {
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut first: HashMap<[u32; 3], usize> = HashMap::new();
    let mut up: Vec<usize> = positions.iter().enumerate().map(|(i, p)| *first.entry(p.map(|v| (v + 0.0).to_bits())).or_insert(i)).collect();
    for [a, b, c] in indices.as_chunks::<3>().0 {
        for (a, b) in [(*a, *b), (*b, *c)] {
            let (a, b) = (root(&mut up, a as usize), root(&mut up, b as usize));
            up[a.max(b)] = a.min(b);
        }
    }
    (0..up.len()).map(|i| root(&mut up, i)).collect()
}

#[cfg(test)]
#[allow(clippy::float_cmp, reason = "the very same numbers")]
mod tests {
    use super::*;

    const FRAME: TreeFrame = TreeFrame { lift_m: 1.0, height_m: 10.0 };

    /// A card of four vertices from its lower inner corner, `side` wide outward along x and as tall.
    fn card(at: [f32; 3], side: f32) -> Vec<[f32; 3]> {
        let [x, y, z] = at;
        vec![[x, y, z], [x + side, y, z], [x + side, y + side, z], [x, y + side, z]]
    }

    const QUAD: [u32; 6] = [0, 1, 2, 0, 2, 3];

    #[test]
    fn a_branch_moves_by_where_it_is_and_the_foot_stays() {
        let at = [[0.0, -1.0, 0.0], [3.0, -1.0, 0.0], [0.0, 9.0, 0.0], [2.0, 4.0, 0.0], [2.0, 4.0, 0.0], [2.0, 9.0, 0.0]];
        let paint = wind_paint(&at, &[0, 1, 3, 4, 5, 2], FRAME, false);
        assert_eq!(paint[0], [0.0; 4], "the foot");
        assert!(paint[1][0].abs() < 1e-6, "a root on the ground");
        assert!(paint[2][0].abs() < 1e-6, "the top of the trunk");
        assert!((paint[3][0] - 0.1).abs() < 1e-6, "0.2 out, half way up");
        assert_eq!(paint[3], paint[4], "one place, one motion");
        assert!((paint[5][0] - 0.2).abs() < 1e-6);
        assert!(paint.iter().flatten().all(|v| (0.0..=1.0).contains(v)) && paint.iter().all(|p| p[2] == 0.0));
    }

    #[test]
    fn a_leaf_card_moves_about_its_stalk() {
        // Two cards, the second split into triangles that share places but no vertices.
        let mut at = card([1.0, 4.0, 0.0], 1.0);
        let far = card([2.0, 6.0, 0.5], 1.0);
        at.extend([far[0], far[1], far[2], far[0], far[2], far[3]]);
        let indices: Vec<u32> = QUAD.into_iter().chain(4..10).collect();
        let paint = wind_paint(&at, &indices, FRAME, true);
        assert_eq!(paint[0][2], 0.0, "the stalk");
        assert!((paint[1][2] - 0.1).abs() < 1e-6 && (paint[2][2] - 0.1 * 2f32.sqrt()).abs() < 1e-6);
        assert!(paint[..4].iter().all(|p| p[3] == paint[0][3]), "one card, one phase");
        assert_eq!((paint[4], paint[6]), (paint[7], paint[8]), "one place, one motion");
        assert!(paint[4..].iter().all(|p| p[3] == paint[4][3]));
        assert!((paint[0][3] - paint[4][3]).abs() > 1e-3, "each card its own");
    }

    #[test]
    fn what_stands_on_the_ground_is_no_leaf() {
        let paint = wind_paint(&card([0.0, -1.0, 0.0], 5.0), &QUAD, FRAME, true);
        assert!(paint.iter().all(|p| p[2] == 0.0 && p[3] == 0.0), "{paint:?}");
    }
}
