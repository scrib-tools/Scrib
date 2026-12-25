//! From weights to a person: template plus the weighted shapes, for vertices and joints alike.

use std::collections::HashMap;

use glam::Vec3;

use crate::{HumanModel, HumanShape};

/// One person at rest, before any pose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EvaluatedHuman {
    /// For each vertex of the model.
    pub positions: Vec<[f32; 3]>,
    /// For each vertex, unit length, smooth over texture seams.
    pub normals: Vec<[f32; 3]>,
    /// For each joint.
    pub joints: Vec<[f32; 3]>,
    /// Names the model does not have, and weights that are no numbers: left out. The host says so once.
    pub ignored: Vec<String>,
}

/// Sums the shapes of a person. Milliseconds for a full model, so off the frame, once for each change; [`HumanShape::key`] names the
/// result in a cache. `model` has passed [`HumanModel::check`].
#[must_use]
pub fn evaluate(model: &HumanModel, person: &HumanShape) -> EvaluatedHuman {
    let mut out = EvaluatedHuman {
        positions: model.positions.clone(),
        joints: model.joints.iter().map(|j| j.position).collect(),
        ..EvaluatedHuman::default()
    };
    let (weights, ignored) = weights(model, person);
    out.ignored = ignored;
    for (shape, weight) in model.shapes.iter().zip(weights) {
        if weight != 0.0 {
            shape.vertices.add_to(&mut out.positions, weight);
            shape.joints.add_to(&mut out.joints, weight);
        }
    }
    out.normals = normals(model, &out.positions);
    out
}

/// The weight of each shape of the model, mixes resolved, and the names left out.
fn weights(model: &HumanModel, person: &HumanShape) -> (Vec<f32>, Vec<String>) {
    let shapes: HashMap<&str, usize> = model.shapes.iter().enumerate().map(|(i, s)| (s.name.as_str(), i)).collect();
    let mut last: Vec<(&str, f32)> = Vec::new();
    for (name, weight) in &person.0 {
        match last.iter_mut().find(|(n, _)| n == name) {
            Some(old) => old.1 = *weight,
            None => last.push((name, *weight)),
        }
    }
    let mut out = vec![0.0; model.shapes.len()];
    let mut ignored = Vec::new();
    for (name, weight) in last {
        if !weight.is_finite() {
            ignored.push(name.to_owned());
        } else if let Some(&i) = shapes.get(name) {
            out[i] += weight;
        } else if let Some(mix) = model.mixes.iter().find(|m| m.name == name) {
            for (part, share) in &mix.parts {
                if let Some(&i) = shapes.get(part.as_str()) {
                    out[i] += weight * share;
                }
            }
        } else {
            ignored.push(name.to_owned());
        }
    }
    (out, ignored)
}

/// The sum of the triangles' normals at each vertex, larger triangles counting more; up where a vertex has none.
fn normals(model: &HumanModel, positions: &[[f32; 3]]) -> Vec<[f32; 3]> {
    let mut sums = vec![Vec3::ZERO; positions.len()];
    for triangle in model.surfaces.iter().flat_map(|s| &s.triangles) {
        let vertices = triangle.map(|corner| model.corners[corner as usize].vertex as usize);
        let [a, b, c] = vertices.map(|i| Vec3::from_array(positions[i]));
        let normal = (b - a).cross(c - a);
        for i in vertices {
            sums[i] += normal;
        }
    }
    sums.into_iter().map(|n| n.normalize_or(Vec3::Y).to_array()).collect()
}
