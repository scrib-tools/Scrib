//! From an evaluated person to what is drawn: a skinned [`Model`], cooked and assembled as every other character is.
//!
//! A few expressions stay live (morph targets). The renderer stores and adds a target for every vertex of the mesh that carries it, so
//! each surface is cut in two: the triangles a live expression moves or turns, and the rest, which has no targets.

use glam::{Mat4, Vec3};
use sf_character::{AssembledOutfit, AssemblyPart, assemble};
use sf_model::{CookError, CookSettings, Cooked, FormatError, MORPH_EPSILON, Material, MeshData, MeshSkin, Model, MorphKind, MorphTarget, Node, SkinJoint, SkinVertex, cook};

use crate::fit::Worn;
use crate::evaluate::{normal_sums, triangle_normal, weights};
use crate::model::Surface;
use crate::{EvaluatedHuman, HumanLook, HumanModel, HumanRig, HumanShape, ShapeKind, SurfaceLook, TwistRig};

/// A person ready to be drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HumanFigure {
    /// Its palette is in the order of [`HumanModel::joints`], so a [`HumanRig::palette`](crate::HumanRig::palette) can take its place.
    /// A mesh's material has the name of its surface; `morphed` are the parts that live expressions move.
    pub outfit: AssembledOutfit,
    /// Names of live expressions the model does not have, or that are none of its expressions: left out. The host says so once.
    pub ignored: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum FigureError {
    #[error("the person has {found} {what}, the model {wanted}")]
    Person { what: &'static str, found: usize, wanted: usize },
    #[error("the human model {0:?} has nothing to draw")]
    Empty(String),
    #[error("the human's figure: {0}")]
    Cook(#[from] CookError),
    #[error("the human's figure: {0}")]
    Assemble(#[from] FormatError),
}

/// What a renderer needs of `person`, who is one of `model`. Off the frame.
pub fn figure(model: &HumanModel, person: &EvaluatedHuman, look: &HumanLook) -> Result<HumanFigure, FigureError> {
    figure_wearing(model, person, look, &Worn::default())
}

/// [`figure`] with garments on: a mesh for each, or for each of its pictures, whose material has the garment's name, and without the skin they hide.
pub fn figure_wearing(model: &HumanModel, person: &EvaluatedHuman, look: &HumanLook, worn: &Worn) -> Result<HumanFigure, FigureError> {
    assembled(model, person, look, worn, None)
}

/// [`figure_wearing`] on a game's skeleton: the palette names the joints that move each part, and those to add ([`HumanRig::twisted`]). A
/// model with finer joints is drawn with them, its clothes too.
pub fn figure_rigged(model: &HumanModel, person: &EvaluatedHuman, look: &HumanLook, worn: &Worn, rig: &HumanRig) -> Result<HumanFigure, FigureError> {
    let finer = model.twists.as_ref().zip(rig.twisted.as_ref());
    let mut out = assembled(model, person, look, worn, finer.map(|(t, _)| t))?;
    let (palette, names): (_, Vec<String>) = match finer {
        Some((rows, twisted)) => (&twisted.palette, (0..rows.joints.len()).map(|row| finer_name(rows, row)).collect()),
        None => (&rig.palette, model.joints.iter().map(|j| j.name.clone()).collect()),
    };
    for joint in &mut out.outfit.joints {
        let place = names.iter().position(|n| *n == joint.name).and_then(|at| palette.get(at));
        *joint = place.cloned().ok_or(FigureError::Person { what: "joints on the skeleton", found: palette.len(), wanted: names.len() })?;
    }
    Ok(out)
}

/// Two rows may have one name.
fn finer_name(rows: &TwistRig, row: usize) -> String {
    format!("{row} {}", rows.joints[row].name)
}

fn assembled(model: &HumanModel, person: &EvaluatedHuman, look: &HumanLook, worn: &Worn, finer: Option<&TwistRig>) -> Result<HumanFigure, FigureError> {
    let (drawn, ignored) = drawn(model, person, look, worn, finer)?;
    // Coarser levels are not cut from a person: the model brings its own (row `human-lod`).
    let cooked = match cook(&drawn, &CookSettings { max_lods: 1, ..CookSettings::default() })? {
        Cooked::Skinned(cooked) => cooked,
        // A model without a triangle has no skinned mesh.
        Cooked::Static(_) | Cooked::Skipped { .. } => return Err(FigureError::Empty(model.name.clone())),
    };
    let outfit = assemble(&[AssemblyPart::new(&cooked, None)], 0, &HumanShape::default())?;
    Ok(HumanFigure { outfit, ignored })
}

/// The person as a model of the framework: a node for each joint, then for each surface its still and its live part; and the live names
/// left out.
pub fn figure_model(model: &HumanModel, person: &EvaluatedHuman, look: &HumanLook, worn: &Worn) -> Result<(Model, Vec<String>), FigureError> {
    drawn(model, person, look, worn, None)
}

fn drawn(model: &HumanModel, person: &EvaluatedHuman, look: &HumanLook, worn: &Worn, finer: Option<&TwistRig>) -> Result<(Model, Vec<String>), FigureError> {
    let vertices = model.positions.len();
    if !worn.cut.is_empty() && worn.cut.len() != vertices {
        return Err(FigureError::Person { what: "places for its clothes", found: worn.cut.len(), wanted: vertices });
    }
    if !person.colors.is_empty() && person.colors.len() != vertices {
        return Err(FigureError::Person { what: "colours", found: person.colors.len(), wanted: vertices });
    }
    for (what, found, wanted) in [("positions", person.positions.len(), vertices), ("normals", person.normals.len(), vertices), ("joints", person.joints.len(), model.joints.len())] {
        if found != wanted {
            return Err(FigureError::Person { what, found, wanted });
        }
    }
    // A finer joint begins where the joint does that it moves with.
    let (nodes, places, skin) = match finer {
        Some(rows) => {
            let places: Vec<[f32; 3]> = rows.joints.iter().map(|t| person.joints[usize::from(t.follows)]).collect();
            let node = |(row, &translation): (usize, &[f32; 3])| Node { translation, ..Node::new(finer_name(rows, row)) };
            (places.iter().enumerate().map(node).collect(), places, &rows.skin)
        }
        None => (joint_nodes(model, person), person.joints.clone(), &model.skin),
    };
    let mut out = Model { nodes, ..Model::default() };
    let joints: Vec<SkinJoint> = (0..)
        .zip(&places)
        // The mesh is bound to unturned joints.
        .map(|(node, at)| SkinJoint { node, inverse_bind: Mat4::from_translation(-Vec3::from_array(*at)).to_cols_array() })
        .collect();
    let (live, ignored) = live(model, person, look);
    for (material, surface) in (0..).zip(&model.surfaces) {
        let SurfaceLook { color, toned, .. } = look.surface(&surface.name);
        out.materials.push(Material { name: surface.name.clone(), base_color: [color[0], color[1], color[2], 1.0], ..Material::default() });
        let (moving, still) = parts(model, surface, &live, &worn.cut);
        for (triangles, live, name) in [(still, &[][..], surface.name.clone()), (moving, &live[..], format!("{} (live)", surface.name))] {
            if triangles.is_empty() {
                continue;
            }
            let mut mesh = mesh(model, person, skin, &triangles, live, toned && !person.colors.is_empty());
            mesh.material = material;
            mesh.skin.get_or_insert_default().joints.clone_from(&joints);
            let index = u32::try_from(out.meshes.len()).ok();
            out.nodes.push(Node { mesh: index, ..Node::new(name) });
            out.meshes.push(mesh);
        }
    }
    for garment in &worn.garments {
        let of = &garment.bound.garment;
        let color = of.look.color;
        let plain = Material { name: of.name.clone(), base_color: [color[0], color[1], color[2], 1.0], ..Material::default() };
        let painted = (0..).zip(&of.paints).map(|(i, p)| (Some(i), Material { base_color_texture: Some(p.picture.clone()), alpha: p.alpha, double_sided: p.double_sided, ..plain.clone() }));
        for (paint, material) in std::iter::once((None, plain.clone())).chain(painted) {
            let Some(mut mesh) = garment.mesh(paint, finer.is_some()) else { continue };
            mesh.material = u32::try_from(out.materials.len()).unwrap_or(u32::MAX);
            mesh.skin.get_or_insert_default().joints.clone_from(&joints);
            out.materials.push(material);
            out.nodes.push(Node { mesh: u32::try_from(out.meshes.len()).ok(), ..Node::new(of.name.clone()) });
            out.meshes.push(mesh);
        }
    }
    Ok((out, ignored))
}

fn joint_nodes(model: &HumanModel, person: &EvaluatedHuman) -> Vec<Node> {
    let places = person.local_joints(model);
    model
        .joints
        .iter()
        .zip(places)
        .map(|(j, translation)| Node { parent: j.parent.map(u32::from), translation, ..Node::new(j.name.clone()) })
        .collect()
}

/// One live expression on this person: what it adds at weight 1.
struct Live {
    name: String,
    /// For each vertex.
    positions: Vec<[f32; 3]>,
    /// For each vertex.
    normals: Vec<[f32; 3]>,
    /// The vertices that move, and those whose normal turns because a neighbour moves.
    touched: Vec<bool>,
}

fn live(model: &HumanModel, person: &EvaluatedHuman, look: &HumanLook) -> (Vec<Live>, Vec<String>) {
    let (mut out, mut ignored) = (Vec::<Live>::new(), Vec::new());
    let sums = normal_sums(model, &person.positions);
    for name in &look.live {
        if out.iter().any(|l| l.name == *name) || ignored.contains(name) {
            continue;
        }
        let (weights, unknown) = weights(model, &HumanShape(vec![(name.clone(), 1.0)]));
        let parts = || model.shapes.iter().zip(&weights).filter(|(_, w)| **w != 0.0);
        // Who the person is moves joints too, and those stand still under a morph target.
        if !unknown.is_empty() || parts().any(|(s, _)| s.kind != ShapeKind::Expression) {
            ignored.push(name.clone());
            continue;
        }
        let mut positions = vec![[0.0; 3]; person.positions.len()];
        parts().for_each(|(shape, weight)| shape.vertices.add_to(&mut positions, *weight));
        out.push(Live::new(model, person, &sums, name.clone(), positions));
    }
    (out, ignored)
}

impl Live {
    fn new(model: &HumanModel, person: &EvaluatedHuman, sums: &[Vec3], name: String, mut positions: Vec<[f32; 3]>) -> Self {
        // A step too small to see must not make a whole body live.
        let moves: Vec<bool> = positions.iter().map(|d| d.iter().any(|c| c.abs() > MORPH_EPSILON)).collect();
        positions.iter_mut().zip(&moves).filter(|(_, moves)| !**moves).for_each(|(d, _)| *d = [0.0; 3]);
        let after: Vec<[f32; 3]> = person.positions.iter().zip(&positions).map(|(p, d)| std::array::from_fn(|c| p[c] + d[c])).collect();
        let (mut touched, mut sums) = (moves.clone(), sums.to_vec());
        for vertices in model.surfaces.iter().flat_map(|s| &s.triangles).map(|t| model.vertices_of(*t)) {
            if vertices.iter().any(|&v| moves[v]) {
                let turn = triangle_normal(vertices, &after) - triangle_normal(vertices, &person.positions);
                for v in vertices {
                    touched[v] = true;
                    sums[v] += turn;
                }
            }
        }
        let normals = (0..sums.len())
            .map(|v| {
                let before = Vec3::from_array(person.normals[v]);
                if touched[v] { (sums[v].normalize_or(before) - before).to_array() } else { [0.0; 3] }
            })
            .collect();
        Self { name, positions, normals, touched }
    }
}

/// The surface's triangles that a live expression moves or turns, and the rest. Where the two meet nothing moves and nothing turns, so
/// no edge shows. Without what clothes hide (`cut`, or none).
fn parts(model: &HumanModel, surface: &Surface, live: &[Live], cut: &[bool]) -> (Vec<[u32; 3]>, Vec<[u32; 3]>) {
    let seen = |t: &&[u32; 3]| cut.is_empty() || !model.vertices_of(**t).iter().all(|&v| cut[v]);
    surface.triangles.iter().filter(seen).partition(|t| model.vertices_of(**t).iter().any(|&v| live.iter().any(|l| l.touched[v])))
}

/// Triangles of a surface with the corners they use, and the expressions that move one of them; `colored`: with the person's colours.
fn mesh(model: &HumanModel, person: &EvaluatedHuman, skin: &[SkinVertex], triangles: &[[u32; 3]], live: &[Live], colored: bool) -> MeshData {
    let mut used: Vec<u32> = triangles.iter().flatten().copied().collect();
    used.sort_unstable();
    used.dedup();
    let mut place = vec![0_u32; model.corners.len()];
    (0..).zip(&used).for_each(|(i, &corner)| place[corner as usize] = i);
    let corners: Vec<_> = used.iter().map(|&c| model.corners[c as usize]).collect();
    let pick = |of: &[[f32; 3]]| -> Vec<[f32; 3]> { corners.iter().map(|c| of[c.vertex as usize]).collect() };
    let influences = corners
        .iter()
        .map(|c| {
            let skin = &skin[c.vertex as usize];
            skin.joints.into_iter().zip(skin.weights).filter(|(_, w)| *w > 0.0).collect()
        })
        .collect();
    MeshData {
        positions: pick(&person.positions),
        normals: Some(pick(&person.normals)),
        uvs: Some(corners.iter().map(|c| c.uv).collect()),
        colors: colored.then(|| pick(&person.colors).into_iter().map(|[r, g, b]| [r, g, b, 1.0]).collect()),
        skinned: true,
        indices: triangles.iter().flatten().map(|&c| place[c as usize]).collect(),
        skin: Some(MeshSkin { joints: Vec::new(), influences }),
        morph_targets: live
            .iter()
            .filter(|l| corners.iter().any(|c| l.touched[c.vertex as usize]))
            .map(|l| MorphTarget {
                name: l.name.clone(),
                positions: pick(&l.positions),
                normals: Some(pick(&l.normals)),
                default_weight: 0.0,
                kind: MorphKind::Expression,
            })
            .collect(),
        ..MeshData::default()
    }
}
