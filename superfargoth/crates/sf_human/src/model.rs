//! What a parametric human is made of.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sf_model::SkinVertex;

use crate::Deltas;

/// A human of any origin: a mesh at rest, its joints, and the shapes that turn it into a person.
///
/// *Vertices* are the points of the surface; shapes, weights and groups speak of them. *Corners* are what is drawn: a vertex on a seam
/// of the texture has one for each side.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HumanModel {
    pub name: String,
    /// Where each vertex is with every weight at 0.
    pub positions: Vec<[f32; 3]>,
    /// At most four joints for each vertex.
    pub skin: Vec<SkinVertex>,
    /// Parents before children.
    pub joints: Vec<Joint>,
    pub corners: Vec<Corner>,
    /// Skin, eyes, teeth: what may have a material of its own.
    pub surfaces: Vec<Surface>,
    pub groups: Vec<VertexGroup>,
    /// For each vertex the one on the other side of the body (itself on the middle line); empty when the model does not say.
    pub mirror: Vec<u32>,
    pub shapes: Vec<Shape>,
    /// Names that set several shapes at once.
    pub mixes: Vec<Mix>,
    /// Finer joints for the limbs, for who wants them; `skin` never names one.
    pub twists: Option<TwistRig>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    pub parent: Option<u16>,
    /// At rest, in the model's space.
    pub position: [f32; 3],
    /// How the model turns the joint at rest (`[x, y, z, w]`, model space); the mesh itself is bound to unturned joints.
    pub rotation: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Corner {
    pub vertex: u32,
    /// Top left is (0, 0).
    pub uv: [f32; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub name: String,
    /// Corners, counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VertexGroup {
    pub name: String,
    /// Ascending.
    pub vertices: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeKind {
    /// Who the person is: set once, summed when the person is made.
    Identity,
    /// What the face does: may change every frame.
    Expression,
    /// Added beside the model by a game or a mod; summed like an identity.
    Extra,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub name: String,
    pub kind: ShapeKind,
    /// Offsets of [`HumanModel::positions`] at weight 1.
    pub vertices: Deltas,
    /// Offsets of the joints' positions at weight 1.
    pub joints: Deltas,
}

/// A name that sets several shapes: its weight times each part's. Parts are shapes, never mixes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mix {
    pub name: String,
    pub parts: Vec<(String, f32)>,
}

/// Joints that share a limb's twist, so that a turned wrist does not wring the arm.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TwistRig {
    pub joints: Vec<Twist>,
    /// For each vertex, as [`HumanModel::skin`], but naming `joints` here.
    pub skin: Vec<SkinVertex>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Twist {
    pub name: String,
    /// The joint of the model it moves with.
    pub follows: u16,
    /// The joint whose twist it takes a share of.
    pub driver: Option<u16>,
    pub share: f32,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    #[error("{what}: {found} entries, {wanted} expected")]
    Count { what: String, found: usize, wanted: usize },
    #[error("{what} names number {index} of {count}")]
    Range { what: String, index: usize, count: usize },
    #[error("two of the {what} are called {name:?}")]
    Twice { what: &'static str, name: String },
    #[error("joint {0:?} stands before its parent")]
    Order(String),
    #[error("{0} holds a number that is none")]
    NotFinite(String),
    #[error("shape {0:?} does not belong to this model: it moves points the model does not have")]
    Shape(String),
    #[error("mix {mix:?} names {part:?}, which is no shape of this model")]
    Part { mix: String, part: String },
}

impl HumanModel {
    #[must_use]
    pub fn shape(&self, name: &str) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.name == name)
    }

    #[must_use]
    pub fn joint(&self, name: &str) -> Option<u16> {
        self.joints.iter().position(|j| j.name == name).and_then(|i| u16::try_from(i).ok())
    }

    /// The vertices of a group; none when there is no such group.
    #[must_use]
    pub fn group(&self, name: &str) -> &[u32] {
        self.groups.iter().find(|g| g.name == name).map_or(&[], |g| &g.vertices)
    }

    /// The vertices of a surface's triangle of corners.
    pub(crate) fn vertices_of(&self, triangle: [u32; 3]) -> [usize; 3] {
        triangle.map(|corner| self.corners[corner as usize].vertex as usize)
    }

    /// Adds a shape from beside the model. One with a name that is there takes its place.
    pub fn add_shape(&mut self, shape: Shape) -> Result<(), ModelError> {
        if self.mixes.iter().any(|m| m.name == shape.name) {
            return Err(ModelError::Twice { what: "shapes and mixes", name: shape.name });
        }
        self.check_shape(&shape)?;
        match self.shapes.iter_mut().find(|s| s.name == shape.name) {
            Some(old) => *old = shape,
            None => self.shapes.push(shape),
        }
        Ok(())
    }

    /// Adds a mix from beside the model. One with a name that is there takes its place.
    pub fn add_mix(&mut self, mix: Mix) -> Result<(), ModelError> {
        if self.shape(&mix.name).is_some() {
            return Err(ModelError::Twice { what: "shapes and mixes", name: mix.name });
        }
        self.check_mix(&mix)?;
        match self.mixes.iter_mut().find(|m| m.name == mix.name) {
            Some(old) => *old = mix,
            None => self.mixes.push(mix),
        }
        Ok(())
    }

    /// Whether every number in it names something that is there. A model that passes never makes [`evaluate`](crate::evaluate) panic.
    pub fn check(&self) -> Result<(), ModelError> {
        let vertices = self.positions.len();
        let joints = self.joints.len();
        count("skin", self.skin.len(), vertices)?;
        finite("positions", self.positions.iter().flatten())?;
        skin("skin", &self.skin, joints)?;
        for (i, j) in self.joints.iter().enumerate() {
            if j.parent.is_some_and(|p| usize::from(p) >= i) {
                return Err(ModelError::Order(j.name.clone()));
            }
            finite(&j.name, j.position.iter().chain(&j.rotation))?;
        }
        range("a corner", self.corners.iter().map(|c| c.vertex), vertices)?;
        finite("a corner's place in the picture", self.corners.iter().flat_map(|c| &c.uv))?;
        for s in &self.surfaces {
            range(&s.name, s.triangles.iter().flatten().copied(), self.corners.len())?;
        }
        for g in &self.groups {
            range(&g.name, g.vertices.iter().copied(), vertices)?;
        }
        if !self.mirror.is_empty() {
            count("mirror", self.mirror.len(), vertices)?;
            range("mirror", self.mirror.iter().copied(), vertices)?;
        }
        if let Some(t) = &self.twists {
            count("the twists' skin", t.skin.len(), vertices)?;
            skin("the twists' skin", &t.skin, t.joints.len())?;
            finite("a twist's share", t.joints.iter().map(|j| &j.share))?;
            range("a twist", t.joints.iter().flat_map(|j| [Some(j.follows), j.driver]).flatten().map(u32::from), joints)?;
        }
        unique("joints", self.joints.iter().map(|j| &j.name))?;
        unique("surfaces", self.surfaces.iter().map(|s| &s.name))?;
        unique("groups", self.groups.iter().map(|g| &g.name))?;
        unique("shapes and mixes", self.shapes.iter().map(|s| &s.name).chain(self.mixes.iter().map(|m| &m.name)))?;
        self.shapes.iter().try_for_each(|s| self.check_shape(s))?;
        let names: HashSet<&str> = self.shapes.iter().map(|s| s.name.as_str()).collect();
        self.mixes.iter().try_for_each(|m| check_parts(m, |p| names.contains(p)))
    }

    fn check_shape(&self, shape: &Shape) -> Result<(), ModelError> {
        if shape.vertices.fits(self.positions.len()) && shape.joints.fits(self.joints.len()) {
            return Ok(());
        }
        Err(ModelError::Shape(shape.name.clone()))
    }

    fn check_mix(&self, mix: &Mix) -> Result<(), ModelError> {
        check_parts(mix, |p| self.shape(p).is_some())
    }
}

fn check_parts(mix: &Mix, known: impl Fn(&str) -> bool) -> Result<(), ModelError> {
    finite(&mix.name, mix.parts.iter().map(|(_, w)| w))?;
    match mix.parts.iter().find(|(p, _)| !known(p)) {
        Some((part, _)) => Err(ModelError::Part { mix: mix.name.clone(), part: part.clone() }),
        None => Ok(()),
    }
}

fn count(what: &str, found: usize, wanted: usize) -> Result<(), ModelError> {
    if found == wanted { Ok(()) } else { Err(ModelError::Count { what: what.to_owned(), found, wanted }) }
}

fn range(what: &str, mut named: impl Iterator<Item = u32>, count: usize) -> Result<(), ModelError> {
    match named.find(|&i| i as usize >= count) {
        Some(i) => Err(ModelError::Range { what: what.to_owned(), index: i as usize, count }),
        None => Ok(()),
    }
}

fn finite<'a>(what: &str, mut numbers: impl Iterator<Item = &'a f32>) -> Result<(), ModelError> {
    if numbers.all(|n| n.is_finite()) { Ok(()) } else { Err(ModelError::NotFinite(what.to_owned())) }
}

fn skin(what: &str, skin: &[SkinVertex], joints: usize) -> Result<(), ModelError> {
    range(what, skin.iter().flat_map(|s| s.joints).map(u32::from), joints)?;
    finite(what, skin.iter().flat_map(|s| &s.weights))
}

fn unique<'a>(what: &'static str, names: impl Iterator<Item = &'a String>) -> Result<(), ModelError> {
    let mut seen = HashSet::new();
    for n in names {
        if !seen.insert(n) {
            return Err(ModelError::Twice { what, name: n.clone() });
        }
    }
    Ok(())
}
