//! Google's GNM body file (`gnm_body.npz`) to a [`HumanModel`] (feature `convert`; `docs/specs/parametric-human.md`, "The converter").
//!
//! Written against the published reader, <https://github.com/google/GNM> commit `69a73d4e70c0daacdb2af9e71cc8e52260868781` (Apache-2.0):
//! `gnm/shape/` `gnm_data_schema.py` (names), `gnm_common.py` (what they mean), `gnm_udim.py` (surfaces), `gnm_deformation_rig.py` (twists),
//! `README_BODY.md` (counts, `skeletal_pca_mapping`). The names below are that file format's. What the reader takes for granted is checked: an
//! error where nothing sound could come out, else a line in [`Converted::doubts`].

mod archive;
mod axes;

use std::collections::HashMap;
use std::fmt::Write as _;

use glam::{Mat3, Quat, Vec3};
use sf_model::SkinVertex;

use crate::{Corner, Deltas, HumanModel, Joint, Mix, ModelError, Shape, ShapeKind, Surface, Twist, TwistRig, VertexGroup};
use archive::{Archive, Table};
use axes::Turn;

/// The address the published reader downloads from (`oss_data_loaders.py`).
pub const ADDRESS: &str = "https://huggingface.co/google/gnm-v4/resolve/main/v4_0/gnm_body.npz";
/// Lies beside the cooked file.
pub const LICENSE: &str = include_str!("GNM-LICENSE.txt");
/// The file the right hash is written into.
const PIN: &str = include_str!("gnm_body.sha256");

/// A vertex is in a group from this weight on (`gnm_xnp.py` `_NONZERO_THRESHOLD`).
const IN_GROUP: f32 = 1e-4; // tunables: const (format)
/// Offsets no larger than this along any axis count as none, metres.
const STILL_EPSILON: f32 = 1e-6;

/// The seven texture tiles (`gnm_udim.py` `UDIM_TILE_REGIONS`): a vertex belongs to one when it is in any of the first groups and in all of
/// the second.
const TILES: [(&str, &[&str], &[&str]); 7] = [
    ("skin", &["skin"], &[]),
    ("left_eye_interior", &["left_eye"], &["eye_interiors"]),
    ("left_eye_exterior", &["left_eye"], &["eye_exteriors"]),
    ("right_eye_interior", &["right_eye"], &["eye_interiors"]),
    ("right_eye_exterior", &["right_eye"], &["eye_exteriors"]),
    ("teeth_and_gums", &["upper_teeth_and_gums", "lower_teeth_and_gums"], &[]),
    ("tongue", &["tongue"], &[]),
];

#[derive(Debug, thiserror::Error)]
pub enum ConvertError {
    #[error("this is no zip archive, or only a part of one ({0})")]
    Archive(String),
    #[error("the archive has no array {array:?}; it holds: {held}")]
    Missing { array: String, held: String },
    #[error("array {array:?} is {found}, {wanted} expected")]
    Shape { array: String, found: String, wanted: String },
    #[error("array {array:?}: {why}")]
    Array { array: String, why: String },
    #[error("axes: {0}")]
    Axes(String),
    #[error("{0}")]
    Content(String),
    #[error("the converted model does not fit together: {0}")]
    Model(#[from] ModelError),
}

pub struct Converted {
    pub model: HumanModel,
    /// What was found, for a person to read.
    pub page: Vec<String>,
    /// What is not as the published documents say. Empty for the file they describe.
    pub doubts: Vec<String>,
}

/// The hash to compare a file with, if someone has written it down.
pub fn pinned() -> Option<&'static str> {
    PIN.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'))
}

/// SHA-256 of a file's bytes, 64 small letters.
pub fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes).iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// `name`: the model's, by which a scene asks for it.
pub fn convert(bytes: &[u8], name: &str) -> Result<Converted, ConvertError> {
    let mut a = Archive::open(bytes)?;
    let mut say = Notes::default();
    versions(&mut a, &mut say)?;

    let joint_names = a.texts("joint_names", &[None])?;
    let joints = joint_names.len();
    let points = a.floats("template_vertex_positions", &[None, Some(3)])?;
    let vertices = points.shape[0];
    let places = a.floats("template_joint_positions", &[Some(joints), Some(3)])?;
    let place = |name: &str| {
        let i = joint_names.iter().position(|n| n == name);
        let i = i.ok_or_else(|| ConvertError::Axes(format!("no joint is called {name:?}; there are: {}", joint_names.join(", "))))?;
        Ok(Vec3::from(triple(places.row(i))))
    };
    let turn = Turn::measure(place, threes(&points.values))?;
    let mut model = HumanModel { name: name.to_owned(), ..HumanModel::default() };
    model.positions = threes(&points.values).iter().map(|p| turn.point(*p)).collect();
    let height = model.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
    say.count("vertices", vertices, 37_105);
    say.count("joints", joints, 64);
    say.page.push(format!("height {height:.3} m (their document: 1.708)"));
    say.page.push(format!("axes: {}", turn.told()));
    say.doubt((height - 1.708).abs() > 0.02, || format!("the body is {height:.3} m tall, their document says 1.708"));
    say.doubt(turn.lift.abs() > 0.01, || format!("the feet were not on the ground: the body was raised by {:.3} m", turn.lift));

    model.joints = joints_of(&mut a, &joint_names, &places, &turn, &mut say)?;
    let weights = a.floats("skinning_weights", &[Some(joints), Some(vertices)])?;
    model.skin = skin("skinning_weights", &weights, &mut say)?;
    let (names, weights) = groups(&mut a, vertices, &mut say)?;
    surfaces(&mut a, &mut model, &names, &weights, &mut say)?;
    model.groups = names.iter().enumerate().map(|(i, n)| VertexGroup { name: n.clone(), vertices: members(weights.row(i)) }).collect();
    say.page.push(format!("vertex groups: {}", model.groups.iter().map(|g| format!("{} {}", g.name, g.vertices.len())).collect::<Vec<_>>().join(", ")));
    mirror(&mut a, &mut model, &mut say)?;
    model.shapes = identities(&mut a, &turn, vertices, joints, &mut say)?;
    model.mixes = mixes(&mut a, &model.shapes, &mut say)?;
    let live = expressions(&mut a, &turn, vertices, &mut say)?;
    model.shapes.extend(live);
    model.twists = twists(&mut a, &joint_names, vertices, &mut say)?;
    eyes(&model, &mut say);
    model.check()?;
    say.page.push(format!("left out, nothing here needs it: {}", a.unread().join("; ")));
    Ok(Converted { model, page: say.page, doubts: say.doubts })
}

#[derive(Default)]
struct Notes {
    page: Vec<String>,
    doubts: Vec<String>,
}

impl Notes {
    fn doubt(&mut self, wrong: bool, what: impl FnOnce() -> String) {
        if wrong {
            self.doubts.push(what());
        }
    }

    /// `documented`: what `README_BODY.md` says of version 4.0.
    fn count(&mut self, what: &str, found: usize, documented: usize) {
        self.page.push(format!("{what}: {found}"));
        self.doubt(found != documented, || format!("{found} {what}, their document says {documented}"));
    }
}

fn threes(values: &[f32]) -> &[[f32; 3]] {
    values.as_chunks::<3>().0
}

fn triple(row: &[f32]) -> [f32; 3] {
    [row[0], row[1], row[2]]
}

/// Indices of something there are `count` of.
fn indices(array: &str, values: &[i64], count: usize) -> Result<Vec<u32>, ConvertError> {
    let index = |v: &i64| u32::try_from(*v).ok().filter(|i| (*i as usize) < count);
    let wrong = |v: i64| ConvertError::Array { array: array.to_owned(), why: format!("it names number {v} of {count}") };
    values.iter().map(|v| index(v).ok_or_else(|| wrong(*v))).collect()
}

fn joint_index(array: &str, value: i64, joints: usize) -> Result<u16, ConvertError> {
    let i = indices(array, &[value], joints.min(usize::from(u16::MAX)))?[0];
    Ok(u16::try_from(i).unwrap_or(u16::MAX))
}

fn versions(a: &mut Archive<'_>, say: &mut Notes) -> Result<(), ConvertError> {
    let mut word = |array: &str| a.texts(array, &[]).map(|t| t.concat());
    let (version, variant) = (word("version")?, word("variant")?);
    if variant != "body" {
        return Err(ConvertError::Content(format!("this is the {variant:?} model; the body is wanted (gnm_body.npz)")));
    }
    say.page.push(format!("GNM {variant}, version {version}"));
    say.doubt(version != "4.0", || format!("version {version}; this tool was written for 4.0"));
    Ok(())
}

fn joints_of(a: &mut Archive<'_>, names: &[String], places: &Table<f32>, turn: &Turn, say: &mut Notes) -> Result<Vec<Joint>, ConvertError> {
    let parents = a.ints("joint_parent_indices", &[Some(names.len())])?.values;
    let turns = a.floats("bone_aligned_template_joint_orientations", &[Some(names.len()), Some(3), Some(3)])?;
    let mut out = Vec::with_capacity(names.len());
    let mut skew = 0.0_f32;
    for (i, name) in names.iter().enumerate() {
        // The root names itself, or nobody.
        let root = parents[i] < 0 || usize::try_from(parents[i]) == Ok(i);
        if root && i > 0 {
            return Err(ConvertError::Content(format!("joint {name:?} has no parent, but is not the first")));
        }
        let parent = if root { None } else { Some(joint_index("joint_parent_indices", parents[i], names.len())?) };
        // Rows as stored; the columns are the joint's own axes.
        let own = Mat3::from_cols_slice(turns.row(i)).transpose();
        skew = skew.max((own * own.transpose()).to_cols_array().iter().zip(Mat3::IDENTITY.to_cols_array()).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max));
        skew = skew.max((own.determinant() - 1.0).abs());
        let rotation = Quat::from_mat3(&turn.matrix(own)).normalize().to_array();
        out.push(Joint { name: name.clone(), parent, position: turn.point(triple(places.row(i))), rotation });
    }
    if skew > 0.01 {
        return Err(ConvertError::Array { array: "bone_aligned_template_joint_orientations".to_owned(), why: "a joint's turn is no turn".to_owned() });
    }
    say.page.push(format!("joints by name: {}", names.join(", ")));
    // Their twist turns about a joint's own third axis, ours about the line to the next joint.
    let limbs = ["arm", "elbow", "leg", "knee"].iter().zip(["elbow", "hand", "knee", "foot"]);
    let mut off = 0.0_f32;
    for (side, (from, to)) in ["left", "right"].into_iter().flat_map(|s| limbs.clone().map(move |l| (s, l))) {
        let find = |n: &str| out.iter().find(|j| j.name == format!("{side}_{n}"));
        if let (Some(from), Some(to)) = (find(from), find(to)) {
            let line = Vec3::from(to.position) - Vec3::from(from.position);
            off = off.max((Quat::from_array(from.rotation) * Vec3::Z).angle_between(line).to_degrees());
        }
    }
    say.page.push(format!("a limb's own third axis is at most {off:.1} degrees off the line to the next joint"));
    say.doubt(off > 10.0, || format!("a limb's own third axis is {off:.0} degrees off the line to the next joint: twists may turn wrongly"));
    Ok(out)
}

/// The four strongest joints of each vertex, summing to 1. `table`: joint x vertex.
fn skin(array: &str, table: &Table<f32>, say: &mut Notes) -> Result<Vec<SkinVertex>, ConvertError> {
    let (joints, vertices) = (table.shape[0], table.shape[1]);
    let (mut more, mut lost, mut off) = (0_usize, 0.0_f32, 0.0_f32);
    let mut out = Vec::with_capacity(vertices);
    for v in 0..vertices {
        let mut hold: Vec<(u16, f32)> = Vec::new();
        for j in 0..joints {
            let weight = table.values[j * vertices + v];
            if weight > 0.0 {
                hold.push((joint_index(array, i64::try_from(j).unwrap_or(i64::MAX), joints)?, weight));
            }
        }
        hold.sort_by(|x, y| y.1.total_cmp(&x.1));
        let all: f32 = hold.iter().map(|h| h.1).sum();
        more += usize::from(hold.len() > 4);
        hold.truncate(4);
        let kept: f32 = hold.iter().map(|h| h.1).sum();
        if kept <= 0.0 {
            return Err(ConvertError::Array { array: array.to_owned(), why: format!("vertex {v} hangs on no joint") });
        }
        lost = lost.max(1.0 - kept / all);
        off = off.max((all - 1.0).abs());
        let mut skin = SkinVertex { joints: [0; 4], weights: [0.0; 4] };
        for (k, (joint, weight)) in hold.into_iter().enumerate() {
            (skin.joints[k], skin.weights[k]) = (joint, weight / kept);
        }
        out.push(skin);
    }
    say.page.push(format!("{array}: {more} vertices had more than four joints, at most {:.1} % of a vertex's weight was dropped", lost * 100.0));
    say.doubt(off > 0.01, || format!("{array}: the weights of a vertex miss 1 by {off:.3}"));
    Ok(out)
}

fn groups(a: &mut Archive<'_>, vertices: usize, say: &mut Notes) -> Result<(Vec<String>, Table<f32>), ConvertError> {
    let names = a.texts("vertex_group_names", &[None])?;
    let weights = a.floats("vertex_groups", &[Some(names.len()), Some(vertices)])?;
    say.count("vertex groups", names.len(), 53);
    say.doubt(!names.iter().any(|n| n == "head"), || "no vertex group is called \"head\": the sliders of the face need it".to_owned());
    Ok((names, weights))
}

fn members(weights: &[f32]) -> Vec<u32> {
    (0..).zip(weights).filter(|(_, w)| **w > IN_GROUP).map(|(v, _)| v).collect()
}

fn surfaces(a: &mut Archive<'_>, model: &mut HumanModel, names: &[String], weights: &Table<f32>, say: &mut Notes) -> Result<(), ConvertError> {
    let vertices = model.positions.len();
    let table = a.ints("triangles", &[None, Some(3)])?;
    let triangles = indices("triangles", &table.values, vertices)?;
    let triangles = triangles.as_chunks::<3>().0;
    let uvs = a.floats("triangle_uvs", &[Some(triangles.len()), Some(3), Some(2)])?;
    say.count("triangles", triangles.len(), 74_000);

    let mut tile_of: Vec<Option<&str>> = vec![None; triangles.len()];
    for (tile, any, all) in TILES {
        let find = |list: &[&str]| list.iter().map(|g| names.iter().position(|n| n == g).map(|i| weights.row(i))).collect::<Option<Vec<_>>>();
        let (Some(any), Some(all)) = (find(any), find(all)) else {
            say.doubts.push(format!("no surface {tile:?}: a vertex group it is made of is not there"));
            continue;
        };
        let inside = |v: u32| any.iter().any(|g| g[v as usize] > IN_GROUP) && all.iter().all(|g| g[v as usize] > IN_GROUP);
        for (t, of) in triangles.iter().zip(&mut tile_of) {
            if t.iter().all(|&v| inside(v))
                && let Some(other) = of.replace(tile)
            {
                return Err(ConvertError::Content(format!("a triangle lies both on {other:?} and {tile:?}")));
            }
        }
    }
    let homeless = tile_of.iter().filter(|t| t.is_none()).count();
    if homeless > 0 {
        return Err(ConvertError::Content(format!("{homeless} of {} triangles lie on none of the seven surfaces", triangles.len())));
    }

    // Counter-clockwise from outside: then the skin holds a positive volume.
    let volume = |tile: &str| {
        let own = triangles.iter().zip(&tile_of).filter(|(_, of)| **of == Some(tile));
        own.map(|(t, _)| t.map(|v| Vec3::from(model.positions[v as usize]))).map(|[a, b, c]| a.dot(b.cross(c)) / 6.0).sum::<f32>()
    };
    let litres = volume("skin") * 1000.0;
    let order = if litres < 0.0 { [0, 2, 1] } else { [0, 1, 2] };
    say.page.push(format!("the skin holds {:.1} litres", litres.abs()));
    say.doubt(litres < 0.0, || "the triangles ran clockwise seen from outside: turned round".to_owned());

    let mut known: HashMap<(u32, [u32; 2]), u32> = HashMap::new();
    let (mut upright, mut flat, mut low, mut high) = (0_usize, 0_usize, f32::INFINITY, f32::NEG_INFINITY);
    for (tile, ..) in TILES {
        let mut own = Vec::new();
        for (t, triangle) in triangles.iter().enumerate().filter(|(t, _)| tile_of[*t] == Some(tile)) {
            let uv = uvs.row(t).as_chunks::<2>().0;
            let [p, q, r] = order.map(|k| Vec3::new(uv[k][0], uv[k][1], 0.0));
            let area = (q - p).cross(r - p).z;
            upright += usize::from(area > 0.0);
            flat += usize::from(area == 0.0);
            (low, high) = uv.iter().flatten().fold((low, high), |(l, h), c| (l.min(*c), h.max(*c)));
            own.push(order.map(|k| {
                // `+ 0.0`: minus zero and zero are one place. Theirs has v upward from the lower left (UDIM), ours downward from the top left.
                let place = uv[k].map(|c| c + 0.0);
                let next = u32::try_from(model.corners.len()).unwrap_or(u32::MAX);
                *known.entry((triangle[k], place.map(f32::to_bits))).or_insert_with(|| {
                    model.corners.push(Corner { vertex: triangle[k], uv: [place[0], 1.0 - place[1]] });
                    next
                })
            }));
        }
        if !own.is_empty() {
            say.page.push(format!("surface {tile}: {} triangles", own.len()));
            model.surfaces.push(Surface { name: tile.to_owned(), triangles: own });
        }
    }
    say.count("corners (vertices once cut at the texture's seams)", model.corners.len(), 38_978);
    let drawn = triangles.len() - flat;
    #[expect(clippy::cast_precision_loss, reason = "a share to read")]
    let share = upright as f32 / drawn.max(1) as f32 * 100.0;
    say.page.push(format!("texture: places from {low:.3} to {high:.3}; with v upward {share:.0} % of the triangles are not mirrored"));
    say.doubt(share < 50.0, || format!("with v upward only {share:.0} % of the triangles are not mirrored: v may run downward"));
    say.doubt(low < 0.0 || high > 1.0, || format!("texture places from {low} to {high}: outside of 0 to 1"));
    Ok(())
}

fn mirror(a: &mut Archive<'_>, model: &mut HumanModel, say: &mut Notes) -> Result<(), ConvertError> {
    let vertices = model.positions.len();
    model.mirror = indices("mirror_indices", &a.ints("mirror_indices", &[Some(vertices)])?.values, vertices)?;
    let miss = |(p, m): (&[f32; 3], &u32)| Vec3::from(*p).distance(Vec3::from(model.positions[*m as usize]) * Vec3::new(-1.0, 1.0, 1.0));
    let worst = model.positions.iter().zip(&model.mirror).map(miss).fold(0.0, f32::max);
    say.page.push(format!("mirror: a vertex's partner is at most {:.2} mm from its mirror image", worst * 1000.0));
    say.doubt(worst > 0.01, || format!("mirror: a vertex's partner is {:.0} mm from its mirror image", worst * 1000.0));
    Ok(())
}

fn identities(a: &mut Archive<'_>, turn: &Turn, vertices: usize, joints: usize, say: &mut Notes) -> Result<Vec<Shape>, ConvertError> {
    let names = a.texts("identity_names", &[None])?;
    say.count("identity shapes", names.len(), 352);
    let places = a.floats("joint_identity_basis", &[Some(names.len()), Some(joints), Some(3)])?;
    let points = a.floats("vertex_identity_basis", &[Some(names.len()), Some(vertices), Some(3)])?;
    let shape = |(i, name): (usize, &String)| Shape {
        name: name.clone(),
        kind: ShapeKind::Identity,
        vertices: offsets(points.row(i), turn),
        joints: offsets(places.row(i), turn),
    };
    let shapes: Vec<Shape> = names.iter().enumerate().map(shape).collect();
    for (family, own) in families(&shapes) {
        say.page.push(format!("  {family}: {}", own.len()));
    }
    for wanted in ["skel_", "body_", "face_"] {
        say.doubt(!names.iter().any(|n| n.starts_with(wanted)), || format!("no identity shape begins with {wanted:?}: the named sliders expect it"));
    }
    Ok(shapes)
}

fn offsets(row: &[f32], turn: &Turn) -> Deltas {
    let turned: Vec<[f32; 3]> = threes(row).iter().map(|d| turn.offset(*d)).collect();
    Deltas::whole(&turned, STILL_EPSILON)
}

/// Shapes whose names differ in the number at the end only, in their order.
fn families(shapes: &[Shape]) -> Vec<(&str, Vec<&Shape>)> {
    let mut out: Vec<(&str, Vec<&Shape>)> = Vec::new();
    for s in shapes {
        // The bones' shapes end in a joint's name, which may have a number of its own.
        let family = if s.name.starts_with("skel_") { "skel" } else { s.name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_') };
        match out.iter_mut().find(|(f, _)| *f == family) {
            Some((_, own)) => own.push(s),
            None => out.push((family, vec![s])),
        }
    }
    out
}

/// One mix for each row of `skeletal_pca_mapping`: numbers of the first identity shapes are `z @ mapping`.
fn mixes(a: &mut Archive<'_>, shapes: &[Shape], say: &mut Notes) -> Result<Vec<Mix>, ConvertError> {
    if !a.has("skeletal_pca_mapping") {
        say.doubts.push("no skeletal_pca_mapping: no mixes skeleton_*, so no sliders of height and proportions".to_owned());
        return Ok(Vec::new());
    }
    let table = a.floats("skeletal_pca_mapping", &[None, None])?;
    let size = table.shape[0];
    if table.shape[1] != size || size > shapes.len() {
        return Err(ConvertError::Content(format!("skeletal_pca_mapping is {} x {}: a square no larger than the {} identity shapes expected", size, table.shape[1], shapes.len())));
    }
    let stranger = shapes[..size].iter().find(|s| !s.name.starts_with("skel_"));
    say.doubt(stranger.is_some(), || format!("skeletal_pca_mapping sets {:?}, which is no shape of the bones", stranger.map_or("", |s| &s.name)));
    say.page.push(format!("mixes skeleton_000 and on: {size}"));
    let parts = |i: usize| shapes.iter().zip(table.row(i)).filter(|(_, w)| **w != 0.0).map(|(s, w)| (s.name.clone(), *w)).collect();
    Ok((0..size).map(|i| Mix { name: format!("skeleton_{i:03}"), parts: parts(i) }).collect())
}

fn expressions(a: &mut Archive<'_>, turn: &Turn, vertices: usize, say: &mut Notes) -> Result<Vec<Shape>, ConvertError> {
    let names = a.texts("expression_names", &[None])?;
    say.count("expression shapes", names.len(), 383);
    let points = a.floats("expression_basis", &[Some(names.len()), Some(vertices), Some(3)])?;
    let shape = |(i, name): (usize, &String)| Shape {
        name: name.clone(),
        kind: ShapeKind::Expression,
        vertices: offsets(points.row(i), turn),
        joints: Deltas::default(),
    };
    let shapes: Vec<Shape> = names.iter().enumerate().map(shape).collect();
    // How many vertices move, and the farthest in millimetres.
    let reach = |s: &Shape| {
        let far = s.vertices.iter().map(|(_, d)| Vec3::from(d).length()).fold(0.0, f32::max);
        (s.vertices.iter().filter(|(_, d)| d.iter().any(|c| *c != 0.0)).count(), far * 1000.0)
    };
    let mut widest = 0;
    for (family, own) in families(&shapes) {
        let mut moved = vec![false; vertices];
        own.iter().flat_map(|s| s.vertices.iter()).filter(|(_, d)| d.iter().any(|c| *c != 0.0)).for_each(|(v, _)| moved[v] = true);
        let all: Vec<(usize, f32)> = own.iter().map(|s| reach(s)).collect();
        widest = widest.max(all.iter().map(|r| r.0).max().unwrap_or(0));
        let first: Vec<String> = own.iter().zip(&all).take(4).map(|(s, (n, far))| format!("{} {n} by {far:.1} mm", s.name)).collect();
        let each = all.iter().map(|r| r.0).sum::<usize>() / all.len().max(1);
        let together = moved.iter().filter(|m| **m).count();
        say.page.push(format!("  {family}: {} shapes, together {together} vertices, {each} for each on average; at weight 1: {}", own.len(), first.join(", ")));
    }
    say.doubt(widest * 2 > vertices, || format!("an expression moves {widest} vertices, more than half of the body: a live one costs the whole mesh"));
    Ok(shapes)
}

fn twists(a: &mut Archive<'_>, joint_names: &[String], vertices: usize, say: &mut Notes) -> Result<Option<TwistRig>, ConvertError> {
    let key = |field: &str| format!("deformation_rig/{field}");
    let fields = ["joint_names", "skinning_weights", "control_joint_indices", "twist_driver_indices", "twist_fractions"];
    if !fields.iter().any(|f| a.has(&key(f))) {
        say.doubts.push("no deformation_rig: forearms and shins without their finer joints".to_owned());
        return Ok(None);
    }
    let names = a.texts(&key(fields[0]), &[None])?;
    say.count("finer joints", names.len(), 88);
    let weights = a.floats(&key(fields[1]), &[Some(names.len()), Some(vertices)])?;
    let follows = a.ints(&key(fields[2]), &[Some(names.len())])?.values;
    let drivers = a.ints(&key(fields[3]), &[Some(names.len())])?.values;
    let shares = a.floats(&key(fields[4]), &[Some(names.len())])?.values;
    if !names.starts_with(joint_names) || (0..).zip(&follows).take(joint_names.len()).any(|(i, f): (i64, _)| i != *f) {
        return Err(ConvertError::Content("the finer joints do not begin with the joints themselves".to_owned()));
    }
    let joints = joint_names.len();
    let mut rig = TwistRig { joints: Vec::new(), skin: skin(&key(fields[1]), &weights, say)? };
    for (i, name) in names.into_iter().enumerate() {
        let follows = joint_index(&key(fields[2]), follows[i], joints)?;
        let driver = if drivers[i] == -1 { None } else { Some(joint_index(&key(fields[3]), drivers[i], joints)?) };
        rig.joints.push(Twist { name, follows, driver, share: shares[i] });
    }
    Ok(Some(rig))
}

/// Where the middle of an iris lies in the texture, for who paints one.
#[expect(clippy::many_single_char_names, reason = "a triangle's points and their places in the texture")]
fn eyes(model: &HumanModel, say: &mut Notes) {
    for surface in model.surfaces.iter().filter(|s| s.name.ends_with("eye_interior")) {
        let front = |t: &[u32; 3]| t.map(|c| model.positions[model.corners[c as usize].vertex as usize][2]).into_iter().fold(f32::NEG_INFINITY, f32::max);
        let Some(triangle) = surface.triangles.iter().max_by(|x, y| front(x).total_cmp(&front(y))) else { continue };
        let corners = triangle.map(|c| model.corners[c as usize]);
        let [a, b, c] = corners.map(|c| Vec3::from(model.positions[c.vertex as usize]));
        let [p, q, r] = corners.map(|c| glam::Vec2::from(c.uv));
        // One step of u and of v on the skin of the eye.
        let (e, f) = (q - p, r - p);
        let area = e.perp_dot(f);
        let u = ((b - a) * f.y - (c - a) * e.y) / area;
        let v = ((c - a) * e.x - (b - a) * f.x) / area;
        let nearest = corners.iter().max_by(|x, y| model.positions[x.vertex as usize][2].total_cmp(&model.positions[y.vertex as usize][2]));
        let at = nearest.map_or([0.0; 2], |c| c.uv);
        say.page.push(format!("{}: front-most at u {:.4}, v {:.4} (v down); one whole step of u is {:.1} mm there, of v {:.1} mm", surface.name, at[0], at[1], u.length() * 1000.0, v.length() * 1000.0));
    }
}

#[cfg(test)]
#[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::many_single_char_names, reason = "a few dozen made-up vertices")]
mod tests;
