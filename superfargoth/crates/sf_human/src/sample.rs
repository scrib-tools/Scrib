//! A made-up human of a few dozen vertices: square tubes for trunk, head, arms and legs. For tests, and for a scene on a machine that
//! has no real model. Its joints carry the names of a real one's, so that a map of joints works on both.

use sf_model::SkinVertex;

use crate::{Corner, Deltas, HumanModel, Joint, Mix, Shape, ShapeKind, Surface, VertexGroup};

// tunables: const (fixture: the made-up body)
const JOINTS: [(&str, Option<u16>, [f32; 3]); 22] = [
    ("hips", None, [0.0, 0.95, 0.0]),
    ("spine_1", Some(0), [0.0, 1.05, 0.0]),
    ("spine_2", Some(1), [0.0, 1.18, 0.0]),
    ("spine_3", Some(2), [0.0, 1.30, 0.0]),
    ("neck", Some(3), [0.0, 1.45, 0.0]),
    ("head", Some(4), [0.0, 1.55, 0.0]),
    ("left_shoulder", Some(3), [0.05, 1.42, 0.0]),
    ("left_arm", Some(6), [0.18, 1.40, 0.0]),
    ("left_elbow", Some(7), [0.38, 1.20, 0.0]),
    ("left_hand", Some(8), [0.56, 1.02, 0.0]),
    ("right_shoulder", Some(3), [-0.05, 1.42, 0.0]),
    ("right_arm", Some(10), [-0.18, 1.40, 0.0]),
    ("right_elbow", Some(11), [-0.38, 1.20, 0.0]),
    ("right_hand", Some(12), [-0.56, 1.02, 0.0]),
    ("left_leg", Some(0), [0.10, 0.90, 0.0]),
    ("left_knee", Some(14), [0.10, 0.50, 0.0]),
    ("left_foot", Some(15), [0.10, 0.08, 0.0]),
    ("left_toe_base", Some(16), [0.10, 0.03, 0.14]),
    ("right_leg", Some(0), [-0.10, 0.90, 0.0]),
    ("right_knee", Some(18), [-0.10, 0.50, 0.0]),
    ("right_foot", Some(19), [-0.10, 0.08, 0.0]),
    ("right_toe_base", Some(20), [-0.10, 0.03, 0.14]),
];

/// A ring of a tube: its middle, half its width and depth, the joint it hangs on.
type Ring = ([f32; 3], [f32; 2], u16);

// tunables: const (fixture: the made-up body)
const TRUNK: [Ring; 4] = [([0.0, 0.88, 0.0], [0.16, 0.10], 0), ([0.0, 1.05, 0.0], [0.14, 0.09], 1), ([0.0, 1.25, 0.0], [0.17, 0.11], 3), ([0.0, 1.44, 0.0], [0.13, 0.08], 3)];
// tunables: const (fixture: the made-up body)
const HEAD: [Ring; 3] = [([0.0, 1.46, 0.0], [0.05, 0.05], 4), ([0.0, 1.60, 0.0], [0.09, 0.10], 5), ([0.0, 1.74, 0.0], [0.07, 0.08], 5)];
// tunables: const (fixture: the made-up body; the right side mirrors the left)
const ARM: [Ring; 3] = [([0.18, 1.40, 0.0], [0.05, 0.05], 7), ([0.38, 1.20, 0.0], [0.04, 0.04], 8), ([0.62, 0.96, 0.0], [0.03, 0.04], 9)];
// tunables: const (fixture: the made-up body; the right side mirrors the left)
const LEG: [Ring; 4] = [([0.10, 0.90, 0.0], [0.08, 0.09], 14), ([0.10, 0.50, 0.0], [0.05, 0.06], 15), ([0.10, 0.08, 0.02], [0.04, 0.06], 16), ([0.10, 0.0, 0.06], [0.05, 0.13], 16)];

/// Under names a real model's sliders have (`framework/records/human.ron`), so that a moved slider is seen without one. Stand-ins: they say
/// nothing true about people, and a fitted slider takes the place of the one with its name.
// tunables: const (fixture: the made-up body)
const STAND_INS: [(&str, &[(&str, f32)]); 8] = [
    ("legs", &[("skel_left_knee", 1.0), ("skel_right_knee", 1.0)]),
    ("height", &[("skel_left_knee", 0.12), ("skel_right_knee", 0.12)]),
    ("weight", &[("body_000", 1.0)]),
    ("build", &[("body_000", 0.4), ("face_000", 0.3)]),
    ("age", &[("body_000", 0.3), ("skel_left_knee", -0.04), ("skel_right_knee", -0.04)]),
    ("jaw_width", &[("face_000", 1.0)]),
    ("cheeks_width", &[("face_000", 0.6)]),
    ("mouth_width", &[("face_000", 0.3)]),
];

/// The made-up human: 1.74 m, arms held away from the body.
///
/// Its shapes: `skel_left_knee` and `skel_right_knee` (thighs longer by the weight, the body rises with them), `body_000` (heavier),
/// `face_000` (a wider jaw), the expression `mouth_open`; the mix `legs` sets both thighs. The other mixes are stand-ins ([`STAND_INS`]).
#[must_use]
pub fn made_up() -> HumanModel {
    let mut b = Builder::default();
    b.tube(&TRUNK, "torso", false);
    b.tube(&HEAD, "head", false);
    for (rings, left, right) in [(&ARM[..], "left_arm", "right_arm"), (&LEG[..], "left_leg", "right_leg")] {
        b.tube(rings, left, false);
        b.tube(rings, right, true);
    }
    let mut model = b.model;
    "made-up".clone_into(&mut model.name);
    model.joints = JOINTS
        .iter()
        .map(|&(name, parent, position)| Joint { name: name.to_owned(), parent, position, rotation: [0.0, 0.0, 0.0, 1.0] })
        .collect();
    model.mirror = (0..model.positions.len()).map(|i| mirror_of(&model.positions, i)).collect();
    model.shapes = shapes(&model);
    model.mixes = STAND_INS
        .iter()
        .map(|(name, parts)| Mix { name: (*name).to_owned(), parts: parts.iter().map(|&(shape, share)| (shape.to_owned(), share)).collect() })
        .collect();
    model
}

fn shapes(model: &HumanModel) -> Vec<Shape> {
    // A longer thigh: what hangs above the knee rises, and the other leg with it from its hip, so that the feet stay on the ground.
    let thigh = |name: &str, x: f32| {
        let rise = |p: [f32; 3]| [0.0, if p[1] > 0.55 { 0.2 } else { 0.0 }, 0.0].map(|c| if p[0] * x > 0.0 || p[1] > 0.55 { c } else { 0.0 });
        shape(model, name, ShapeKind::Identity, rise, rise)
    };
    let jaw = |p: [f32; 3]| if p[1] > 1.55 && p[1] < 1.65 { [p[0] * 0.2, 0.0, 0.0] } else { [0.0; 3] };
    let mouth = |p: [f32; 3]| if p[1] > 1.55 && p[1] < 1.65 && p[2] > 0.0 { [0.0, -0.02, 0.0] } else { [0.0; 3] };
    let still = |_: [f32; 3]| [0.0; 3];
    vec![
        thigh("skel_left_knee", 1.0),
        thigh("skel_right_knee", -1.0),
        shape(model, "body_000", ShapeKind::Identity, |p| if p[1] < 1.45 { [p[0] * 0.1, 0.0, p[2] * 0.4] } else { [0.0; 3] }, still),
        shape(model, "face_000", ShapeKind::Identity, jaw, still),
        shape(model, "mouth_open", ShapeKind::Expression, mouth, still),
    ]
}

fn shape(model: &HumanModel, name: &str, kind: ShapeKind, vertex: impl Fn([f32; 3]) -> [f32; 3], joint: impl Fn([f32; 3]) -> [f32; 3]) -> Shape {
    let vertices: Vec<_> = model.positions.iter().map(|&p| vertex(p)).collect();
    let joints: Vec<_> = model.joints.iter().map(|j| joint(j.position)).collect();
    Shape { name: name.to_owned(), kind, vertices: Deltas::whole(&vertices, 0.0), joints: Deltas::whole(&joints, 0.0) }
}

#[expect(clippy::cast_possible_truncation, reason = "a few dozen vertices")]
fn mirror_of(positions: &[[f32; 3]], i: usize) -> u32 {
    let [x, y, z] = positions[i];
    let far = |p: &[f32; 3]| (p[0] + x).abs() + (p[1] - y).abs() + (p[2] - z).abs();
    (0..positions.len()).min_by(|&a, &b| far(&positions[a]).total_cmp(&far(&positions[b]))).unwrap_or(i) as u32
}

#[derive(Default)]
struct Builder {
    model: HumanModel,
}

impl Builder {
    /// A closed tube of four sides; its texture has a seam, so the first side's corners come twice.
    #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss, reason = "a few dozen vertices")]
    fn tube(&mut self, rings: &[Ring], group: &str, mirrored: bool) {
        let m = &mut self.model;
        if m.surfaces.is_empty() {
            m.surfaces.push(Surface { name: "skin".to_owned(), triangles: Vec::new() });
        }
        let first = m.positions.len() as u32;
        let corner = m.corners.len() as u32;
        let side = if mirrored { -1.0 } else { 1.0 };
        for (r, &(middle, half, joint)) in rings.iter().enumerate() {
            // Limbs of the right side hang on the joints four after the left's.
            let joint = if mirrored { joint + 4 } else { joint };
            for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                m.positions.push([side * middle[0] + x * half[0], middle[1], middle[2] + z * half[1]]);
                m.skin.push(SkinVertex { joints: [joint, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0] });
            }
            for k in 0..5_u32 {
                let uv = [k as f32 / 4.0, r as f32 / (rings.len() - 1) as f32];
                m.corners.push(Corner { vertex: first + r as u32 * 4 + k % 4, uv });
            }
        }
        let rows = rings.len() as u32;
        // Trunk and head are listed from below, limbs from above: which way round a side is seen from outside.
        let upward = rings[0].0[1] < rings[rings.len() - 1].0[1];
        let turn = |t: [u32; 3]| if upward { t } else { [t[0], t[2], t[1]] };
        let triangles = &mut m.surfaces[0].triangles;
        for r in 0..rows - 1 {
            for k in 0..4 {
                let quad = [r * 5 + k, r * 5 + k + 1, (r + 1) * 5 + k + 1, (r + 1) * 5 + k].map(|i| corner + i);
                triangles.extend([turn([quad[0], quad[2], quad[1]]), turn([quad[0], quad[3], quad[2]])]);
            }
        }
        for (row, start) in [(0, true), (rows - 1, false)] {
            let quad = [0, 1, 2, 3].map(|k| corner + row * 5 + k);
            let cap = [[quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]];
            triangles.extend(cap.map(|t| turn(if start { t } else { [t[0], t[2], t[1]] })));
        }
        m.groups.push(VertexGroup { name: group.to_owned(), vertices: (first..m.positions.len() as u32).collect() });
    }
}
