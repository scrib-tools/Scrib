//! The decoded submeshes of the models one node places: a model placed fifty times in a cell is decoded once.

use std::collections::HashMap;
use std::sync::Arc;

use sf_model::{CookedSubmesh, FormatError, Tangent, Vertex};

/// What one node keeps decoded at most: about 500,000 vertices. More decodes once per placement.
// tunables: const (a memory bound of the build tool; a smaller one only costs second decodes)
pub(crate) const LIMIT_BYTES: usize = 32 * 1024 * 1024;

/// A submesh, decoded.
pub(crate) struct Geometry {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// One per vertex; empty when the submesh has none, or when they were not asked for.
    pub tangents: Vec<Tangent>,
}

impl Geometry {
    fn decode(sub: &CookedSubmesh, tangents: bool) -> Result<Self, FormatError> {
        let (vertices, indices) = sub.decode()?;
        let tangents = if tangents {
            sub.decode_tangents()?.unwrap_or_default()
        } else {
            Vec::new()
        };
        Ok(Self {
            vertices,
            indices,
            tangents,
        })
    }

    fn bytes(&self) -> usize {
        size_of_val(self.vertices.as_slice())
            + size_of_val(self.indices.as_slice())
            + size_of_val(self.tangents.as_slice())
    }
}

/// A model's submesh: LOD level and place in it.
type At = (usize, usize);

/// A model still to be placed, and what is decoded of it.
struct Uses {
    left: usize,
    kept: Vec<(At, Arc<Geometry>)>,
}

/// Decoded submeshes, kept from a model's first placement to its last while they fit the limit. The node being built holds a
/// placed copy of all of it already, so this never doubles what a node takes.
pub(crate) struct Submeshes<'a> {
    limit: usize,
    held: usize,
    tangents: bool,
    models: HashMap<&'a str, Uses>,
}

impl<'a> Submeshes<'a> {
    /// For a node that places `models` (one name per placement, any order). `tangents`: decode them too.
    pub fn new(models: impl IntoIterator<Item = &'a str>, tangents: bool, limit: usize) -> Self {
        let mut uses: HashMap<&str, Uses> = HashMap::new();
        for model in models {
            uses.entry(model)
                .or_insert(Uses {
                    left: 0,
                    kept: Vec::new(),
                })
                .left += 1;
        }
        Self {
            limit,
            held: 0,
            tangents,
            models: uses,
        }
    }

    /// `sub`, which stands `at` in `model`, decoded.
    pub fn get(
        &mut self,
        model: &str,
        at: At,
        sub: &CookedSubmesh,
    ) -> Result<Arc<Geometry>, FormatError> {
        let mut uses = self.models.get_mut(model);
        if let Some((_, kept)) = uses
            .as_ref()
            .and_then(|u| u.kept.iter().find(|(k, _)| *k == at))
        {
            return Ok(kept.clone());
        }
        let geometry = Arc::new(Geometry::decode(sub, self.tangents)?);
        if let Some(uses) = &mut uses
            && self.held + geometry.bytes() <= self.limit
        {
            self.held += geometry.bytes();
            uses.kept.push((at, geometry.clone()));
        }
        Ok(geometry)
    }

    /// A placement of `model` is done; after its last one the model's geometry is dropped.
    pub fn placed(&mut self, model: &str) {
        let Some(uses) = self.models.get_mut(model) else {
            return;
        };
        uses.left = uses.left.saturating_sub(1);
        if uses.left == 0 {
            self.held -= uses.kept.drain(..).map(|(_, g)| g.bytes()).sum::<usize>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(x: f32) -> CookedSubmesh {
        let v = |y: f32| Vertex {
            position: [x, y, 0.0],
            ..Vertex::default()
        };
        CookedSubmesh::encode_with_tangents(
            0,
            &[v(0.0), v(1.0), v(2.0)],
            &[[1.0, 0.0, 0.0, 1.0]; 3],
            &[0, 1, 2],
        )
        .unwrap()
    }

    #[test]
    fn keeps_a_submesh_from_first_to_last_placement_within_the_limit() {
        let one = 3 * (size_of::<Vertex>() + size_of::<Tangent>() + 4);
        let (a, b) = (sub(1.0), sub(2.0));
        let mut s = Submeshes::new(["a", "b", "a"], true, one);
        let first = s.get("a", (0, 0), &a).unwrap();
        assert_eq!(
            (first.vertices.len(), first.tangents.len(), s.held),
            (3, 3, one)
        );
        // `b` is past the limit: decoded, not kept.
        let past = s.get("b", (0, 0), &b).unwrap();
        assert!(!Arc::ptr_eq(&past, &s.get("b", (0, 0), &b).unwrap()));
        assert!((past.vertices[0].position[0] - 2.0).abs() < f32::EPSILON);
        s.placed("a");
        assert!(
            Arc::ptr_eq(&first, &s.get("a", (0, 0), &a).unwrap()),
            "kept for its second placement"
        );
        s.placed("a");
        assert_eq!(s.held, 0, "dropped after the last");
        s.get("b", (0, 0), &b).unwrap();
        assert_eq!(s.held, one, "room again");
        // Not announced: decoded, never kept.
        s.placed("b");
        s.get("c", (0, 0), &a).unwrap();
        s.placed("c");
        assert_eq!(s.held, 0);
    }
}
