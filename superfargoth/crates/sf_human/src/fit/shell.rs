//! A garment cut from the body itself: named parts of the template, pushed out. Shirts, trousers, caps of hair, simple armour, for any
//! model and without a modelling program.

use std::collections::HashMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::{FitError, Garment, GarmentRow};
use crate::{HumanModel, HumanShape, evaluate};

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
                u32::try_from(out.positions.len() - 1).unwrap_or(u32::MAX)
            })
        });
        out.triangles.push(triangle);
    }
    if out.triangles.is_empty() {
        return Err(FitError::Empty(name.clone()));
    }
    if cut.plate {
        out.plates.push((0..).take(out.positions.len()).collect());
    }
    Ok(out)
}
