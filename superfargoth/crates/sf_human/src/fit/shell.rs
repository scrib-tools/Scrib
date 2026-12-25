//! A garment cut from the body itself: named parts of the template, pushed out. Shirts, trousers, caps of hair, simple armour, for any
//! model and without a modelling program.

use std::collections::HashMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::bind::vectors;
use super::surface::{Surface, open_edges};
use super::{FitError, Garment, GarmentRow};
use crate::{EvaluatedHuman, HumanModel, HumanShape, evaluate};

// tunables: const (algorithm: rounds after which steps of single triangles are gone from an edge)
const EDGE_ROUNDS: u32 = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shell {
    /// Groups of the model.
    pub over: Vec<String>,
    /// How far off the skin, m.
    pub off: f32,
    /// Lowest and highest place on the template, m; a triangle that reaches past is left out.
    #[serde(default)]
    pub between: Option<(f32, f32)>,
    /// Lowest and highest corner of boxes on the template, m; a triangle that lies wholly in none of them is left out. None: no such limit.
    #[serde(default)]
    pub within: Vec<([f32; 3], [f32; 3])>,
    /// It stays stiff.
    #[serde(default)]
    pub plate: bool,
}

pub(super) fn shell(model: &HumanModel, row: &GarmentRow) -> Result<Garment, FitError> {
    let (name, cut) = (&row.name, &row.shell);
    let person = evaluate(model, &HumanShape::default());
    let mut on = vec![false; model.positions.len()];
    for group in &cut.over {
        let vertices = model.group(group);
        if vertices.is_empty() {
            return Err(FitError::Group { garment: name.clone(), group: group.clone() });
        }
        for &v in vertices {
            on[v as usize] = true;
        }
    }
    let within = |v: usize| cut.between.is_none_or(|(low, high)| (low..=high).contains(&person.positions[v][1]));
    let mut out = Garment {
        name: name.clone(),
        look: row.look.clone(),
        over: cut.over.clone(),
        layer: row.layer,
        kind: row.kind.clone(),
        flattens: row.flattens.clone(),
        ..Garment::default()
    };
    let mut known: HashMap<u32, u32> = HashMap::new();
    let (mut vertex_of, mut kept): (Vec<u32>, Vec<[u32; 3]>) = (Vec::new(), Vec::new());
    for t in model.surfaces.iter().flat_map(|s| &s.triangles) {
        let vertices = model.vertices_of(*t);
        let boxed = |(low, high): &([f32; 3], [f32; 3])| vertices.iter().all(|&v| (0..3).all(|c| (low[c]..=high[c]).contains(&person.positions[v][c])));
        if !vertices.iter().all(|&v| on[v] && within(v)) || !(cut.within.is_empty() || cut.within.iter().any(boxed)) {
            continue;
        }
        let triangle = t.map(|corner| {
            *known.entry(corner).or_insert_with(|| {
                let at = model.corners[corner as usize];
                let (p, n) = (person.positions[at.vertex as usize], person.normals[at.vertex as usize]);
                out.positions.push((Vec3::from(p) + Vec3::from(n) * cut.off).to_array());
                out.normals.push(n);
                out.uvs.push(at.uv);
                vertex_of.push(at.vertex);
                u32::try_from(out.positions.len() - 1).unwrap_or(u32::MAX)
            })
        });
        out.triangles.push(triangle);
        kept.push(t.map(|corner| model.corners[corner as usize].vertex));
    }
    if out.triangles.is_empty() {
        return Err(FitError::Empty(name.clone()));
    }
    let edge = clean_edge(model, &person, &kept);
    for (i, v) in vertex_of.iter().enumerate() {
        if let Some((p, n)) = edge.get(v) {
            out.positions[i] = (*p + *n * cut.off).to_array();
            out.normals[i] = n.to_array();
        }
    }
    if cut.plate {
        out.plates.push((0..).take(out.positions.len()).collect());
    }
    Ok(out)
}

/// Whole triangles end in steps. The vertices on the open edges slide along the skin until those run smoothly: for each, its new
/// place on the skin and the normal there. None slides farther than half way to the next vertex, or
/// triangles would turn over. The texture places stay, so a picture is drawn out a little there.
fn clean_edge(model: &HumanModel, person: &EvaluatedHuman, kept: &[[u32; 3]]) -> HashMap<u32, (Vec3, Vec3)> {
    let (positions, normals) = vectors(person);
    let mut along: HashMap<u32, Vec<u32>> = HashMap::new();
    for [a, b] in open_edges(kept) {
        along.entry(a).or_default().push(b);
        along.entry(b).or_default().push(a);
    }
    let mut room: HashMap<u32, f32> = HashMap::new();
    for t in kept {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let half = positions[a as usize].distance(positions[b as usize]) / 2.0;
            for v in [a, b].into_iter().filter(|v| along.contains_key(v)) {
                room.entry(v).and_modify(|r| *r = r.min(half)).or_insert(half);
            }
        }
    }
    let mut now: HashMap<u32, Vec3> = along.keys().map(|&v| (v, positions[v as usize])).collect();
    for _ in 0..EDGE_ROUNDS {
        now = along
            .iter()
            .map(|(&v, next)| {
                let (from, at, normal) = (positions[v as usize], now[&v], normals[v as usize]);
                // Where two edges meet it stays.
                let [a, b] = next[..] else { return (v, at) };
                let pull = (now[&a] + now[&b]) / 2.0 - at;
                // Only along the skin: across it, a ring around a limb would shrink.
                let slide = at + (pull - normal * pull.dot(normal)) / 2.0 - from;
                (v, from + slide.clamp_length_max(room[&v]))
            })
            .collect();
    }
    let skin: Vec<[u32; 3]> = model.surfaces.iter().flat_map(|s| &s.triangles).map(|t| t.map(|c| model.corners[c as usize].vertex)).collect();
    let Some(skin) = Surface::new(&positions, &normals, &skin) else { return HashMap::new() };
    let place = |(v, p): (u32, Vec3)| {
        let at = skin.closest(p, f32::MAX)?;
        Some((v, (at.of(&positions), at.of(&normals).normalize_or(normals[v as usize]))))
    };
    now.into_iter().filter_map(place).collect()
}
