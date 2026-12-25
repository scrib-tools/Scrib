//! What a damaged glTF file must not do. The `gltf` crate checks a file's indices against its lists, but its readers take
//! types, counts and lengths on trust: a wrong one is a panic, and nodes that lead back to themselves are an endless walk.
//! [`open`] refuses such a file, for the part of it an importer is about to read ([`Part`]).
//!
//! spec: none (a repair: the check both glTF importers need before the gltf crate reads for them)

use std::collections::HashSet;

use gltf::accessor::{DataType, Dimensions};
use gltf::animation::Property;
use gltf::buffer::Source;
use gltf::json::validation::Checked;
use gltf::{Accessor, Gltf, Semantic};

/// Nodes of one scene: a node with two parents counts twice.
const MAX_NODES: usize = 1 << 20; // tunables: const (a memory guard, far above any authored model)
/// Bytes of vertices, indices and keys once read: a mesh that hangs on two nodes counts twice.
const MAX_BYTES: usize = 1 << 30; // tunables: const (a memory guard, far above any authored model)
/// The magic word, the version and the length.
const HEADER_BYTES: usize = 12; // tunables: const (file layout)

/// What an importer reads of a file; only that is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The names alone.
    Names,
    /// The first scene's nodes, meshes and skins.
    Scene,
    /// Every animation, and the nodes they and the skins move.
    Clips,
}

/// Opens a `.glb` or `.gltf` whose `part` can be read without harm.
pub fn open(bytes: &[u8], part: Part) -> Result<Gltf, String> {
    check_header(bytes)?;
    check_words(Gltf::from_slice_without_validation(bytes).map_err(|e| e.to_string())?.document.as_json())?;
    let file = Gltf::from_slice(bytes).map_err(|e| e.to_string())?;
    let blob = file.blob.as_ref().map_or(0, Vec::len);
    match part {
        Part::Names => {}
        Part::Scene => scene(&file, blob)?,
        Part::Clips => clips(&file, blob)?,
    }
    Ok(file)
}

/// The length in a `.glb`'s header counts the header: the crate takes that off without looking.
pub fn check_header(bytes: &[u8]) -> Result<(), String> {
    let length = bytes.get(8..HEADER_BYTES).map(|l| u32::from_le_bytes([l[0], l[1], l[2], l[3]]) as usize);
    if bytes.starts_with(b"glTF") && length.is_some_and(|l| l < HEADER_BYTES) {
        return Err("the header says the file is shorter than its header".into());
    }
    Ok(())
}

/// What the crate's own check trips over, or forgets: a mesh without its points, and words an animation cannot have.
fn check_words(root: &gltf::json::Root) -> Result<(), String> {
    for p in root.meshes.iter().flat_map(|m| &m.primitives) {
        if p.attributes.values().any(|a| a.value() >= root.accessors.len()) {
            return Err("a mesh names an accessor that is not there".into());
        }
    }
    if root.images.iter().any(|i| if i.buffer_view.is_some() { i.mime_type.is_none() } else { i.uri.is_none() }) {
        return Err("an image has no source".into());
    }
    for a in &root.animations {
        let unknown = a.channels.iter().any(|c| matches!(c.target.path, Checked::Invalid) || c.sampler.value() >= a.samplers.len() || c.target.node.value() >= root.nodes.len()) || a.samplers.iter().any(|s| matches!(s.interpolation, Checked::Invalid));
        if unknown {
            return Err("an animation moves something unknown, or in an unknown way".into());
        }
    }
    Ok(())
}

/// The scene an importer reads.
pub fn first_scene(file: &Gltf) -> Option<gltf::Scene<'_>> {
    file.default_scene().or_else(|| file.scenes().next())
}

/// Bytes read so far, held under [`MAX_BYTES`].
struct Reading {
    blob: usize,
    bytes: usize,
}

impl Reading {
    /// `a` holds `kinds` of `shapes` and lies inside its view and the file.
    fn check(&mut self, what: &str, a: &Accessor<'_>, shapes: &[Dimensions], kinds: &[DataType]) -> Result<(), String> {
        let fail = |why: &str| Err(format!("{what} (accessor {}) {why}", a.index()));
        if !shapes.contains(&a.dimensions()) || !kinds.contains(&a.data_type()) {
            return fail(&format!("cannot be {:?} of {:?}", a.dimensions(), a.data_type()));
        }
        if a.count() == 0 {
            return fail("has no elements");
        }
        // Read as four bytes a number at most.
        let read = a.count().saturating_mul(a.dimensions().multiplicity()).saturating_mul(4);
        self.bytes = self.bytes.saturating_add(read);
        if self.bytes > MAX_BYTES {
            return fail("makes the file too large to read");
        }
        if let Some(view) = a.view()
            && !self.fits(&view, a.offset(), a.count(), a.size())
        {
            return fail("reaches past the end of its data");
        }
        if let Some(s) = a.sparse() {
            let (indices, values) = (s.indices(), s.values());
            let fits = s.count() > 0
                && s.count() <= a.count()
                && self.fits(&indices.view(), indices.offset(), s.count(), indices.index_type().size())
                && self.fits(&values.view(), values.offset(), s.count(), a.size());
            if !fits {
                return fail("has changed values that reach past the end of their data");
            }
        }
        Ok(())
    }

    /// Whether `count` elements of `size` bytes from `offset` on lie in `view`, and the view in the file.
    fn fits(&self, view: &gltf::buffer::View<'_>, offset: usize, count: usize, size: usize) -> bool {
        let stride = view.stride().unwrap_or(size);
        let end = stride.checked_mul(count - 1).and_then(|n| n.checked_add(size)?.checked_add(offset));
        // Data in another file is the importer's to refuse.
        let inside = matches!(view.buffer().source(), Source::Uri(_)) || view.offset().checked_add(view.length()).is_some_and(|end| end <= self.blob);
        stride >= size && inside && end.is_some_and(|end| end <= view.length())
    }
}

const NUMBERS: [DataType; 3] = [DataType::F32, DataType::U8, DataType::U16];

fn scene(file: &Gltf, blob: usize) -> Result<(), String> {
    let mut reading = Reading { blob, bytes: 0 };
    let Some(first) = first_scene(file) else { return Ok(()) };
    let mut open: Vec<_> = first.nodes().collect();
    let mut nodes = 0;
    let mut skins = HashSet::new();
    while let Some(node) = open.pop() {
        nodes += 1;
        if nodes + open.len() > MAX_NODES {
            return Err("its nodes lead back to themselves, or repeat too often".into());
        }
        open.extend(node.children());
        for primitive in node.mesh().iter().flat_map(gltf::Mesh::primitives).filter(|p| p.mode() == gltf::mesh::Mode::Triangles) {
            check_primitive(&mut reading, &primitive)?;
        }
        if let Some(skin) = node.skin()
            && skins.insert(skin.index())
            && let Some(a) = skin.inverse_bind_matrices()
        {
            reading.check("the skin's rest pose", &a, &[Dimensions::Mat4], &[DataType::F32])?;
        }
    }
    Ok(())
}

/// What an importer reads of a primitive: the first set of texture places and colours, every set of joints.
fn check_primitive(reading: &mut Reading, primitive: &gltf::Primitive<'_>) -> Result<(), String> {
    use Dimensions::{Scalar, Vec2, Vec3, Vec4};
    for (semantic, a) in primitive.attributes() {
        let (shapes, kinds): (&[Dimensions], &[DataType]) = match semantic {
            Semantic::Positions | Semantic::Normals => (&[Vec3], &[DataType::F32]),
            Semantic::TexCoords(0) => (&[Vec2], &NUMBERS),
            Semantic::Colors(0) => (&[Vec3, Vec4], &NUMBERS),
            Semantic::Joints(_) => (&[Vec4], &[DataType::U8, DataType::U16]),
            Semantic::Weights(_) => (&[Vec4], &NUMBERS),
            _ => continue,
        };
        reading.check(&format!("{semantic:?}"), &a, shapes, kinds)?;
    }
    if let Some(a) = primitive.indices() {
        reading.check("the triangles", &a, &[Scalar], &[DataType::U8, DataType::U16, DataType::U32])?;
    }
    for target in primitive.morph_targets() {
        for a in [target.positions(), target.normals(), target.tangents()].into_iter().flatten() {
            reading.check("a morph target", &a, &[Vec3], &[DataType::F32])?;
        }
    }
    Ok(())
}

fn clips(file: &Gltf, blob: usize) -> Result<(), String> {
    let mut reading = Reading { blob, bytes: 0 };
    let turned = [DataType::F32, DataType::I8, DataType::U8, DataType::I16, DataType::U16];
    for channel in file.animations().flat_map(|a| a.channels().collect::<Vec<_>>()) {
        let sampler = channel.sampler();
        let (shape, kinds): (_, &[DataType]) = match channel.target().property() {
            Property::Translation | Property::Scale => (Dimensions::Vec3, &[DataType::F32]),
            Property::Rotation => (Dimensions::Vec4, &turned),
            Property::MorphTargetWeights => (Dimensions::Scalar, &turned),
        };
        reading.check("the key times", &sampler.input(), &[Dimensions::Scalar], &[DataType::F32])?;
        reading.check("the key values", &sampler.output(), &[shape], kinds)?;
    }
    // Each node's last parent, as the importer takes it: up from any node there is an end.
    let mut parents = vec![None; file.nodes().len()];
    for node in file.nodes() {
        for c in node.children() {
            parents[c.index()] = Some(node.index());
        }
    }
    let mut ends = vec![false; parents.len()];
    for start in 0..parents.len() {
        let (mut way, mut at) = (Vec::new(), Some(start));
        while let Some(i) = at.filter(|&i| !ends[i]) {
            if way.len() > parents.len() {
                return Err("a node is its own parent".into());
            }
            way.push(i);
            at = parents[i];
        }
        for i in way {
            ends[i] = true;
        }
    }
    Ok(())
}
