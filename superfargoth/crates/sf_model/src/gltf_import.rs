//! The framework's glTF 2.0 importer (binary `.glb`, or `.gltf` whose
//! buffers are all embedded in a GLB `BIN` chunk).
//!
//! glTF is already Y up, right-handed, in meters, like engine space, so
//! nothing is converted. External buffer files aren't read: the importer
//! sees one file's bytes, and modders ship `.glb` anyway.
//!
//! Skins: `JOINTS_n`/`WEIGHTS_n` (every set) become [`MeshSkin`]
//! influences, `skin.joints` + `inverseBindMatrices` its palette. Morph
//! targets: position/normal displacements (sparse accessors expand through
//! the `gltf` reader), names from `mesh.extras.targetNames`, default
//! weights from `mesh.weights`. Tangent displacements are dropped (the cook
//! keeps no tangents).
//!
//! Compressed files: `EXT_meshopt_compression` views are decoded with
//! `meshopt` (unfiltered streams only; a filter is refused with a clear error)
//! and integer accessors of `KHR_mesh_quantization` files are dequantised to
//! floats before validation (glTF-Transform / gltfpack output; Swash's rock
//! writer is `tools/assets/lib/glb.mjs:29-35`, commit `3ff9796`). Only those
//! two names are removed from `extensionsRequired`; any other unknown required
//! extension still fails validation.

use std::collections::HashMap;

use gltf::buffer::Source as BufferSource;
use gltf::image::Source as ImageSource;
use gltf::mesh::Mode;

use crate::{
    AlphaMode, ImportError, LodPolicy, Material, MeshData, MeshSkin, Model, ModelImporter, MorphTarget, Node, SkinJoint,
};

/// Imports `.glb` / `.gltf` into a [`Model`].
#[derive(Clone, Copy, Debug, Default)]
pub struct GltfImporter;

impl ModelImporter for GltfImporter {
    fn extensions(&self) -> &[&str] {
        &["glb", "gltf"]
    }

    fn version(&self) -> u32 {
        // 2: skins and morph targets. 3: meshopt and quantised glTF.
        3
    }

    fn import(&self, path: &str, bytes: &[u8]) -> Result<Model, ImportError> {
        let err = |message: String| ImportError { path: path.to_owned(), message };
        let gltf = parse_gltf(bytes).map_err(err)?;
        let mut buffers: Vec<&[u8]> = Vec::new();
        for buffer in gltf.document.buffers() {
            match buffer.source() {
                BufferSource::Bin => buffers.push(gltf.blob.as_deref().ok_or_else(|| err("missing BIN chunk".into()))?),
                BufferSource::Uri(uri) => return Err(err(format!("external buffer {uri:?}: ship a .glb instead"))),
            }
        }

        let mut model = Model {
            materials: gltf.document.materials().map(|m| material(path, &m)).collect(),
            ..Model::default()
        };
        // Primitives without a material use a trailing default material.
        let default_material = u32::try_from(model.materials.len()).map_err(|_| err("too many materials".into()))?;
        model.materials.push(Material { name: "default".into(), ..Material::default() });

        let animated: std::collections::HashSet<usize> = gltf
            .document
            .animations()
            .flat_map(|a| a.channels().map(|c| c.target().node().index()).collect::<Vec<_>>())
            .collect();
        let Some(scene) = sf_gltf::first_scene(&gltf) else { return Ok(model) };
        let mut stack: Vec<(gltf::Node<'_>, Option<u32>)> = scene.nodes().map(|n| (n, None)).collect::<Vec<_>>().into_iter().rev().collect();
        // glTF node index → model node index, and skinned meshes whose
        // palettes wait for every joint node to exist.
        let mut node_map: HashMap<usize, u32> = HashMap::new();
        let mut pending_skins: Vec<(usize, gltf::Skin<'_>)> = Vec::new();
        while let Some((node, parent)) = stack.pop() {
            let index = u32::try_from(model.nodes.len()).map_err(|_| err("too many nodes".into()))?;
            node_map.insert(node.index(), index);
            let (translation, rotation, scale) = node.transform().decomposed();
            model.nodes.push(Node {
                name: node.name().unwrap_or_default().to_owned(),
                parent,
                translation,
                rotation,
                scale,
                mesh: None,
                lod: LodPolicy::Simplify,
                animated: animated.contains(&node.index()),
            });
            if let Some(mesh) = node.mesh() {
                let skinned = node.skin().is_some();
                let names = target_names(&mesh);
                let default_weights = mesh.weights().unwrap_or_default();
                // One child node per primitive: a node carries one mesh.
                for (p, primitive) in mesh.primitives().enumerate() {
                    if primitive.mode() != Mode::Triangles {
                        continue;
                    }
                    let reader = primitive.reader(|b| buffers.get(b.index()).copied());
                    let Some(positions) = reader.read_positions() else { continue };
                    let positions: Vec<[f32; 3]> = positions.collect();
                    let count = u32::try_from(positions.len()).map_err(|_| err("too many vertices".into()))?;
                    let indices = reader.read_indices().map_or_else(|| (0..count).collect(), |i| i.into_u32().collect());
                    let material = primitive
                        .material()
                        .index()
                        .map_or(Ok(default_material), u32::try_from)
                        .map_err(|_| err("material index".into()))?;
                    let data = MeshData {
                        normals: reader.read_normals().map(Iterator::collect),
                        uvs: reader.read_tex_coords(0).map(|t| t.into_f32().collect()),
                        colors: reader.read_colors(0).map(|c| c.into_rgba_f32().collect()),
                        skinned,
                        skin: skinned.then(|| MeshSkin { joints: Vec::new(), influences: influences(&reader, positions.len()) }),
                        morph_targets: morph_targets(&reader, positions.len(), &names, default_weights),
                        indices,
                        material,
                        positions,
                    };
                    if let Some(skin) = node.skin() {
                        pending_skins.push((model.meshes.len(), skin));
                    }
                    let mesh_index = u32::try_from(model.meshes.len()).map_err(|_| err("too many meshes".into()))?;
                    model.meshes.push(data);
                    let mut child = Node::new(format!("{}#{p}", mesh.name().unwrap_or("mesh")));
                    child.parent = Some(index);
                    child.mesh = Some(mesh_index);
                    model.nodes.push(child);
                }
            }
            for child in node.children().collect::<Vec<_>>().into_iter().rev() {
                stack.push((child, Some(index)));
            }
        }

        for (mesh_index, skin) in pending_skins {
            let joints = skin_joints(&skin, &buffers, &node_map).map_err(err)?;
            if let Some(mesh_skin) = model.meshes[mesh_index].skin.as_mut() {
                mesh_skin.joints = joints;
            }
        }
        Ok(model)
    }
}

const MESHOPT: &str = "EXT_meshopt_compression";
/// Bytes one packed byte can become: a block of 256 elements says "all alike" with two bits for each of their bytes.
const MESHOPT_MOST: usize = 1024; // tunables: const (file layout)
const QUANTIZED: &str = "KHR_mesh_quantization";

/// Parses a glTF/GLB, decoding the two extensions this importer supports
/// itself (`EXT_meshopt_compression`, `KHR_mesh_quantization`) first.
fn parse_gltf(bytes: &[u8]) -> Result<gltf::Gltf, String> {
    if !mentions(bytes, MESHOPT.as_bytes()) && !mentions(bytes, QUANTIZED.as_bytes()) {
        return sf_gltf::open(bytes, sf_gltf::Part::Scene);
    }
    sf_gltf::check_header(bytes)?;
    let (json, bin) = if bytes.starts_with(b"glTF") {
        let glb = gltf::binary::Glb::from_slice(bytes).map_err(|e| e.to_string())?;
        (glb.json.into_owned(), glb.bin.map(std::borrow::Cow::into_owned))
    } else {
        (bytes.to_vec(), None)
    };
    let root: gltf::json::Value = gltf::json::deserialize::from_slice(&json).map_err(|e| e.to_string())?;
    let uses_meshopt = named_extension(&root, "extensionsUsed", MESHOPT) || named_extension(&root, "extensionsRequired", MESHOPT);
    let uses_quantised = named_extension(&root, "extensionsUsed", QUANTIZED) || named_extension(&root, "extensionsRequired", QUANTIZED);
    if !uses_meshopt && !uses_quantised {
        return sf_gltf::open(bytes, sf_gltf::Part::Scene);
    }
    let glb = rewrite_compressed(root, bin.as_deref())?;
    sf_gltf::open(&glb, sf_gltf::Part::Scene)
}

/// Naive byte substring search (the extension names only appear in JSON text).
fn mentions(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

fn named_extension(root: &gltf::json::Value, key: &str, name: &str) -> bool {
    root.get(key)
        .and_then(gltf::json::Value::as_array)
        .is_some_and(|list| list.iter().any(|v| v.as_str() == Some(name)))
}

/// A JSON integer field as `usize`, `None` when absent or out of range.
fn usize_field(value: &gltf::json::Value, key: &str) -> Option<usize> {
    usize::try_from(value.get(key)?.as_u64()?).ok()
}

/// An empty JSON object (`serde_json::Map` is not nameable from here).
#[allow(clippy::default_trait_access)]
fn empty_object() -> gltf::json::Value {
    gltf::json::Value::Object(Default::default())
}

/// Decodes the meshopt-compressed views and dequantises the integer accessors,
/// then packs everything into one plain GLB the `gltf` reader can validate.
fn rewrite_compressed(mut root: gltf::json::Value, bin: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let buffers = root.get("buffers").and_then(gltf::json::Value::as_array).cloned().unwrap_or_default();
    let original_views = root.get("bufferViews").and_then(gltf::json::Value::as_array).cloned().unwrap_or_default();
    let mut views: Vec<Vec<u8>> = Vec::with_capacity(original_views.len());
    let mut strides: Vec<Option<usize>> = Vec::with_capacity(original_views.len());
    for (index, view) in original_views.iter().enumerate() {
        let bytes = if let Some(ext) = view.pointer("/extensions/EXT_meshopt_compression") {
            let encoded = buffer_slice(&buffers, index, ext, bin)?;
            decode_meshopt_view(ext, view, encoded).map_err(|m| format!("bufferView {index}: {m}"))?
        } else {
            buffer_slice(&buffers, index, view, bin)?.to_vec()
        };
        views.push(bytes);
        strides.push(usize_field(view, "byteStride"));
    }
    let created = dequantise_accessors(&mut root, &mut views, &mut strides)?;
    let mut new_bin = Vec::new();
    let mut final_views = Vec::with_capacity(views.len());
    for (index, bytes) in views.iter().enumerate() {
        while new_bin.len() % 4 != 0 {
            new_bin.push(0);
        }
        let offset = new_bin.len();
        new_bin.extend_from_slice(bytes);
        let mut view = if index < original_views.len() {
            original_views[index].clone()
        } else {
            created[index - original_views.len()].clone()
        };
        if let Some(object) = view.as_object_mut() {
            let empty_extensions = if let Some(extensions) = object.get_mut("extensions").and_then(gltf::json::Value::as_object_mut) {
                extensions.remove(MESHOPT);
                extensions.is_empty()
            } else {
                false
            };
            if empty_extensions {
                object.remove("extensions");
            }
            object.insert("buffer".into(), gltf::json::Value::from(0u64));
            object.insert("byteOffset".into(), gltf::json::Value::from(offset as u64));
            object.insert("byteLength".into(), gltf::json::Value::from(bytes.len() as u64));
        }
        final_views.push(view);
    }
    root["bufferViews"] = gltf::json::Value::Array(final_views);
    let mut buffer = empty_object();
    buffer["byteLength"] = gltf::json::Value::from(new_bin.len() as u64);
    root["buffers"] = gltf::json::Value::Array(vec![buffer]);
    for key in ["extensionsUsed", "extensionsRequired"] {
        let empty = if let Some(list) = root.get_mut(key).and_then(gltf::json::Value::as_array_mut) {
            list.retain(|v| !matches!(v.as_str(), Some(s) if s == MESHOPT || s == QUANTIZED));
            list.is_empty()
        } else {
            false
        };
        if let (true, Some(object)) = (empty, root.as_object_mut()) {
            object.remove(key);
        }
    }
    let json = gltf::json::serialize::to_vec(&root).map_err(|e| e.to_string())?;
    let glb = gltf::binary::Glb {
        header: gltf::binary::Header { magic: *b"glTF", version: 2, length: 0 },
        json: json.into(),
        bin: Some(new_bin.into()),
    };
    glb.to_vec().map_err(|e| e.to_string())
}

/// The bytes of a buffer range (`buffer`/`byteOffset`/`byteLength` fields).
fn buffer_slice<'a>(
    buffers: &[gltf::json::Value],
    view: usize,
    range: &gltf::json::Value,
    bin: Option<&'a [u8]>,
) -> Result<&'a [u8], String> {
    let index = usize_field(range, "buffer").ok_or_else(|| format!("bufferView {view}: missing buffer"))?;
    let buffer = buffers.get(index).ok_or_else(|| format!("bufferView {view}: buffer {index} out of range"))?;
    if let Some(uri) = buffer.get("uri").and_then(gltf::json::Value::as_str) {
        return Err(format!("external buffer {uri:?}: ship a .glb instead"));
    }
    let data = match (index, bin) {
        (0, Some(bin)) => bin,
        (0, None) => return Err("missing BIN chunk".to_owned()),
        // The meshopt fallback buffer carries no data in a compressed GLB.
        _ => return Err(format!("bufferView {view}: buffer {index} carries no data")),
    };
    let offset = range.get("byteOffset").and_then(gltf::json::Value::as_u64).unwrap_or(0);
    let offset = usize::try_from(offset).map_err(|_| format!("bufferView {view}: byteOffset out of range"))?;
    let length = usize_field(range, "byteLength").ok_or_else(|| format!("bufferView {view}: missing byteLength"))?;
    let end = offset.checked_add(length).ok_or_else(|| format!("bufferView {view}: range overflow"))?;
    data.get(offset..end)
        .ok_or_else(|| format!("bufferView {view}: bytes {offset}..{end} outside buffer {index} ({} bytes)", data.len()))
}

/// Decodes one `EXT_meshopt_compression` view (`ATTRIBUTES` or `TRIANGLES`, no filter).
fn decode_meshopt_view(ext: &gltf::json::Value, view: &gltf::json::Value, encoded: &[u8]) -> Result<Vec<u8>, String> {
    if let Some(filter) = ext.get("filter").and_then(gltf::json::Value::as_str) {
        return Err(format!("{MESHOPT} filter {filter:?} is not supported (only unfiltered streams)"));
    }
    let count = usize_field(ext, "count").ok_or_else(|| format!("{MESHOPT}: missing count"))?;
    // The decoder makes room for all of them first.
    let stride = usize_field(ext, "byteStride").or_else(|| usize_field(view, "byteStride")).unwrap_or(0);
    if count.checked_mul(stride).is_none_or(|n| n / MESHOPT_MOST > encoded.len()) {
        return Err(format!("{MESHOPT}: it promises more elements than it has bytes for"));
    }
    match ext.get("mode").and_then(gltf::json::Value::as_str).unwrap_or("ATTRIBUTES") {
        "ATTRIBUTES" => {
            let stride = usize_field(ext, "byteStride").ok_or_else(|| format!("{MESHOPT}: ATTRIBUTES needs byteStride"))?;
            decode_vertex_stream(encoded, stride, count)
        }
        "TRIANGLES" => {
            let stride = usize_field(ext, "byteStride")
                .or_else(|| usize_field(view, "byteStride"))
                .ok_or_else(|| format!("{MESHOPT}: TRIANGLES needs byteStride"))?;
            decode_index_stream(encoded, stride, count)
        }
        mode => Err(format!("{MESHOPT} mode {mode:?} is not supported")),
    }
}

fn decode_vertex_stream(encoded: &[u8], stride: usize, count: usize) -> Result<Vec<u8>, String> {
    macro_rules! words {
        ($n:literal) => {{
            let vertices: Vec<[u32; $n]> = meshopt::decode_vertex_buffer(encoded, count).map_err(|e| format!("{MESHOPT}: {e}"))?;
            let mut out = Vec::with_capacity(count * stride);
            for vertex in &vertices {
                for word in vertex {
                    out.extend_from_slice(&word.to_le_bytes());
                }
            }
            out
        }};
    }
    if !stride.is_multiple_of(4) {
        return Err(format!("{MESHOPT}: vertex byteStride {stride} is not a multiple of 4"));
    }
    match stride / 4 {
        1 => Ok(words!(1)),
        2 => Ok(words!(2)),
        3 => Ok(words!(3)),
        4 => Ok(words!(4)),
        5 => Ok(words!(5)),
        6 => Ok(words!(6)),
        7 => Ok(words!(7)),
        8 => Ok(words!(8)),
        9 => Ok(words!(9)),
        10 => Ok(words!(10)),
        11 => Ok(words!(11)),
        12 => Ok(words!(12)),
        13 => Ok(words!(13)),
        14 => Ok(words!(14)),
        15 => Ok(words!(15)),
        16 => Ok(words!(16)),
        _ => Err(format!("{MESHOPT}: vertex byteStride {stride} is not supported (4..64 bytes)")),
    }
}

fn decode_index_stream(encoded: &[u8], stride: usize, count: usize) -> Result<Vec<u8>, String> {
    if !count.is_multiple_of(3) {
        return Err(format!("{MESHOPT}: {count} indices are no whole triangles"));
    }
    match stride {
        2 => {
            let indices: Vec<u16> = meshopt::decode_index_buffer(encoded, count).map_err(|e| format!("{MESHOPT}: {e}"))?;
            Ok(indices.iter().flat_map(|i| i.to_le_bytes()).collect())
        }
        4 => {
            let indices: Vec<u32> = meshopt::decode_index_buffer(encoded, count).map_err(|e| format!("{MESHOPT}: {e}"))?;
            Ok(indices.iter().flat_map(|i| i.to_le_bytes()).collect())
        }
        _ => Err(format!("{MESHOPT}: triangle byteStride {stride} must be 2 or 4")),
    }
}

/// Rewrites integer accessors (except indices and joint sets) to densely
/// packed `F32`, applying glTF normalisation when the flag is set.
fn dequantise_accessors(
    root: &mut gltf::json::Value,
    views: &mut Vec<Vec<u8>>,
    strides: &mut Vec<Option<usize>>,
) -> Result<Vec<gltf::json::Value>, String> {
    let mut keep_integer = std::collections::HashSet::new();
    if let Some(meshes) = root.get("meshes").and_then(gltf::json::Value::as_array) {
        for mesh in meshes {
            for primitive in mesh.get("primitives").and_then(gltf::json::Value::as_array).into_iter().flatten() {
                if let Some(index) = primitive.get("indices").and_then(gltf::json::Value::as_u64) {
                    keep_integer.insert(index);
                }
                if let Some(attributes) = primitive.get("attributes").and_then(gltf::json::Value::as_object) {
                    for (name, accessor) in attributes {
                        if name.starts_with("JOINTS_") && let Some(index) = accessor.as_u64() {
                            keep_integer.insert(index);
                        }
                    }
                }
            }
        }
    }
    let accessor_count = root.get("accessors").and_then(gltf::json::Value::as_array).map_or(0, Vec::len);
    let mut created = Vec::new();
    for index in 0..accessor_count {
        let accessor = root["accessors"][index].clone();
        let Some(component) = accessor.get("componentType").and_then(gltf::json::Value::as_u64) else { continue };
        if component == 5126 || !matches!(component, 5120 | 5121 | 5122 | 5123 | 5125) || keep_integer.contains(&(index as u64)) {
            continue;
        }
        if accessor.get("sparse").is_some() {
            return Err(format!("accessor {index}: sparse integer accessor is not supported with {QUANTIZED}"));
        }
        let view_index = usize_field(&accessor, "bufferView").ok_or_else(|| format!("accessor {index}: missing bufferView"))?;
        let count = usize_field(&accessor, "count").unwrap_or(0);
        let components = match accessor.get("type").and_then(gltf::json::Value::as_str).unwrap_or("SCALAR") {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" | "MAT2" => 4,
            "MAT3" => 9,
            "MAT4" => 16,
            other => return Err(format!("accessor {index}: unknown type {other:?}")),
        };
        let normalized = accessor.get("normalized").and_then(gltf::json::Value::as_bool).unwrap_or(false);
        let component_size = match component {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            _ => 4,
        };
        let source = views.get(view_index).ok_or_else(|| format!("accessor {index}: bufferView {view_index} out of range"))?;
        let stride = strides[view_index].unwrap_or(component_size * components);
        let offset = accessor.get("byteOffset").and_then(gltf::json::Value::as_u64).unwrap_or(0);
        let offset = usize::try_from(offset).map_err(|_| format!("accessor {index}: byteOffset out of range"))?;
        let bytes = dequantised_bytes(
            source,
            &index.to_string(),
            AccessorLayout { component, normalized, count, components, stride, offset },
        )?;
        let target = root
            .get("bufferViews")
            .and_then(gltf::json::Value::as_array)
            .and_then(|list| list.get(view_index))
            .and_then(|view| view.get("target"))
            .cloned();
        let min_max = converted_min_max(&accessor, component, normalized);
        let new_view_index = views.len();
        views.push(bytes);
        strides.push(None);
        let mut view = empty_object();
        view["buffer"] = gltf::json::Value::from(0u64);
        view["byteLength"] = gltf::json::Value::from(views[new_view_index].len() as u64);
        if let Some(target) = target {
            view["target"] = target;
        }
        created.push(view);
        let Some(object) = root["accessors"][index].as_object_mut() else { continue };
        object.insert("componentType".into(), gltf::json::Value::from(5126u64));
        object.remove("normalized");
        object.insert("bufferView".into(), gltf::json::Value::from(new_view_index as u64));
        object.remove("byteOffset");
        for (key, value) in min_max {
            object.insert(key, value);
        }
    }
    Ok(created)
}

/// Where an accessor's elements sit in its decoded buffer view.
struct AccessorLayout {
    component: u64,
    normalized: bool,
    count: usize,
    components: usize,
    stride: usize,
    offset: usize,
}

/// Reads `count` elements from a decoded view and writes them as packed
/// little-endian f32, applying glTF normalisation when the flag is set.
#[allow(clippy::cast_precision_loss)] // Quantised integer components fit f32's precision well enough.
fn dequantised_bytes(source: &[u8], accessor: &str, layout: AccessorLayout) -> Result<Vec<u8>, String> {
    let AccessorLayout { component, normalized, count, components, stride, offset } = layout;
    let component_size = match component {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        _ => 4,
    };
    let element = components * component_size;
    if stride < element {
        return Err(format!("accessor {accessor}: byteStride {stride} is less than one element"));
    }
    let required = count.checked_sub(1).map_or(Some(offset), |n| n.checked_mul(stride)?.checked_add(offset)?.checked_add(element));
    let required = required.unwrap_or(usize::MAX);
    if source.len() < required {
        return Err(format!(
            "accessor {accessor}: needs {required} bytes, bufferView has {}",
            source.len()
        ));
    }
    let mut bytes = Vec::with_capacity(count * components * 4);
    for element in 0..count {
        for c in 0..components {
            let at = offset + element * stride + c * component_size;
            let raw = match component {
                5120 => f32::from(i8::from_ne_bytes([source[at]])),
                5121 => f32::from(source[at]),
                5122 => f32::from(i16::from_le_bytes([source[at], source[at + 1]])),
                5123 => f32::from(u16::from_le_bytes([source[at], source[at + 1]])),
                _ => source[at..at + 4]
                    .try_into()
                    .map(u32::from_le_bytes)
                    .map_or(0.0, |v| v as f32),
            };
            bytes.extend_from_slice(&dequantise_component(raw, component, normalized).to_le_bytes());
        }
    }
    Ok(bytes)
}

/// `min`/`max` arrays rewritten in the dequantised float space.
#[allow(clippy::cast_possible_truncation)] // Component-sized numbers converted to f32.
fn converted_min_max(
    accessor: &gltf::json::Value,
    component: u64,
    normalized: bool,
) -> Vec<(String, gltf::json::Value)> {
    ["min", "max"]
        .iter()
        .filter_map(|key| {
            let gltf::json::Value::Array(values) = accessor.get(*key)? else { return None };
            let converted = values
                .iter()
                .map(|v| {
                    let raw = v.as_f64().unwrap_or_default() as f32;
                    gltf::json::Value::from(f64::from(dequantise_component(raw, component, normalized)))
                })
                .collect();
            Some(((*key).to_owned(), gltf::json::Value::Array(converted)))
        })
        .collect()
}

fn dequantise_component(raw: f32, component: u64, normalized: bool) -> f32 {
    if !normalized {
        return raw;
    }
    match component {
        5120 => (raw / 127.0).max(-1.0),
        5121 => raw / 255.0,
        5122 => (raw / 32767.0).max(-1.0),
        5123 => raw / 65535.0,
        5125 => raw / 4_294_967_295.0,
        _ => raw,
    }
}

/// A skin's palette: joint nodes (as model node indices) and inverse binds.
fn skin_joints(skin: &gltf::Skin<'_>, buffers: &[&[u8]], node_map: &HashMap<usize, u32>) -> Result<Vec<SkinJoint>, String> {
    let reader = skin.reader(|b| buffers.get(b.index()).copied());
    let inverse_binds: Vec<[[f32; 4]; 4]> = reader.read_inverse_bind_matrices().map(Iterator::collect).unwrap_or_default();
    let mut joints = Vec::new();
    for (i, joint) in skin.joints().enumerate() {
        let node = *node_map
            .get(&joint.index())
            .ok_or_else(|| format!("skin {} joint {} is not in the scene", skin.index(), joint.index()))?;
        // Absent inverse binds are identity (glTF 2.0, "Skins").
        let m = inverse_binds.get(i).copied().unwrap_or([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        let mut inverse_bind = [0.0; 16];
        inverse_bind.copy_from_slice(m.as_flattened());
        joints.push(SkinJoint { node, inverse_bind });
    }
    Ok(joints)
}

/// Every `JOINTS_n`/`WEIGHTS_n` pair as `(joint, weight)` lists; zero weights dropped.
fn influences<'a, 's, F>(reader: &gltf::mesh::Reader<'a, 's, F>, count: usize) -> Vec<Vec<(u16, f32)>>
where
    F: Clone + Fn(gltf::Buffer<'a>) -> Option<&'s [u8]>,
{
    let mut out = vec![Vec::new(); count];
    for set in 0.. {
        let (Some(joints), Some(weights)) = (reader.read_joints(set), reader.read_weights(set)) else { break };
        for ((v, j), w) in out.iter_mut().zip(joints.into_u16()).zip(weights.into_f32()) {
            v.extend(j.into_iter().zip(w).filter(|(_, w)| *w > 0.0));
        }
    }
    out
}

/// Position and normal displacements of every target, dense.
fn morph_targets<'a, 's, F>(reader: &gltf::mesh::Reader<'a, 's, F>, count: usize, names: &[String], defaults: &[f32]) -> Vec<MorphTarget>
where
    F: Clone + Fn(gltf::Buffer<'a>) -> Option<&'s [u8]>,
{
    reader
        .read_morph_targets()
        .enumerate()
        .map(|(i, (positions, normals, _tangents))| MorphTarget {
            name: names.get(i).cloned().unwrap_or_default(),
            positions: positions.map_or_else(|| vec![[0.0; 3]; count], Iterator::collect),
            normals: normals.map(Iterator::collect),
            default_weight: defaults.get(i).copied().unwrap_or(0.0),
            // glTF can't say whether a target animates: runtime by default.
            kind: crate::MorphKind::Expression,
        })
        .collect()
}

/// `mesh.extras.targetNames`, the de facto convention for morph target names.
fn target_names(mesh: &gltf::Mesh<'_>) -> Vec<String> {
    let Some(raw) = mesh.extras() else { return Vec::new() };
    let Ok(value) = gltf::json::deserialize::from_str::<gltf::json::Value>(raw.get()) else { return Vec::new() };
    value
        .get("targetNames")
        .and_then(|n| n.as_array())
        .map(|names| names.iter().map(|n| n.as_str().unwrap_or_default().to_owned()).collect())
        .unwrap_or_default()
}

fn material(model_path: &str, m: &gltf::Material<'_>) -> Material {
    let pbr = m.pbr_metallic_roughness();
    let base_color_texture = pbr.base_color_texture().and_then(|info| match info.texture().source().source() {
        ImageSource::Uri { uri, .. } if !uri.starts_with("data:") => Some(resolve_uri(model_path, uri)),
        // Embedded images would need decoding here; HD packs ship textures
        // as files the VFS (and texture overrides) can see.
        _ => None,
    });
    let mut extras = std::collections::BTreeMap::new();
    extras.insert("metallic".to_owned(), pbr.metallic_factor().to_string());
    extras.insert("roughness".to_owned(), pbr.roughness_factor().to_string());
    Material {
        name: m.name().unwrap_or_default().to_owned(),
        base_color_texture,
        base_color: pbr.base_color_factor(),
        emissive: m.emissive_factor(),
        alpha: match m.alpha_mode() {
            gltf::material::AlphaMode::Opaque => AlphaMode::Opaque,
            gltf::material::AlphaMode::Mask => AlphaMode::Mask(m.alpha_cutoff().unwrap_or(0.5)),
            gltf::material::AlphaMode::Blend => AlphaMode::Blend,
        },
        double_sided: m.double_sided(),
        unlit: m.unlit(),
        extras,
    }
}

/// A texture URI relative to the model file, as a normalized VFS path.
fn resolve_uri(model_path: &str, uri: &str) -> String {
    let uri = uri.replace("%20", " ");
    let dir = model_path.rsplit_once('/').map_or("", |(d, _)| d);
    let mut parts: Vec<&str> = if dir.is_empty() { Vec::new() } else { dir.split('/').collect() };
    for segment in uri.split('/') {
        match segment {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/").to_ascii_lowercase()
}

#[cfg(test)]
#[path = "tests_damage.rs"]
mod tests_damage;

#[cfg(test)]
#[allow(clippy::float_cmp)] // Imported values must match the file exactly.
mod tests {
    use super::*;

    /// A minimal GLB: one node with a triangle and one material.
    pub(super) fn triangle_glb() -> Vec<u8> {
        let mut bin = Vec::new();
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend(v.to_le_bytes());
        }
        for i in [0u16, 1, 2, 0] {
            // Last index pads the view to 4-byte alignment.
            bin.extend(i.to_le_bytes());
        }
        let json = r#"{
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "root", "translation": [1, 2, 3], "mesh": 0}],
            "meshes": [{"name": "tri", "primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]}],
            "materials": [{"name": "stone", "alphaMode": "MASK", "alphaCutoff": 0.3, "doubleSided": true,
                "pbrMetallicRoughness": {"baseColorFactor": [1, 0.5, 0.5, 1], "baseColorTexture": {"index": 0}}}],
            "textures": [{"source": 0}],
            "images": [{"uri": "../textures/Stone%20Wall.png"}],
            "buffers": [{"byteLength": 44}],
            "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 36}, {"buffer": 0, "byteOffset": 36, "byteLength": 6}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0]},
                {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}
            ]
        }"#;
        glb(json, bin)
    }

    /// Packs a JSON chunk and a BIN chunk into a GLB.
    pub(super) fn glb(json: &str, bin: Vec<u8>) -> Vec<u8> {
        let mut json = json.as_bytes().to_vec();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut out = Vec::new();
        out.extend(b"glTF");
        out.extend(2u32.to_le_bytes());
        out.extend(u32::try_from(total).unwrap().to_le_bytes());
        out.extend(u32::try_from(json.len()).unwrap().to_le_bytes());
        out.extend(b"JSON");
        out.extend(json);
        out.extend(u32::try_from(bin.len()).unwrap().to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(bin);
        out
    }

    #[test]
    fn imports_nodes_meshes_and_materials() {
        let model = GltfImporter.import("meshes/props/tri.glb", &triangle_glb()).unwrap();
        assert_eq!(model.nodes.len(), 2, "root + one primitive child");
        assert_eq!(model.nodes[0].translation, [1.0, 2.0, 3.0]);
        assert_eq!(model.nodes[1].parent, Some(0));
        let mesh = &model.meshes[0];
        assert_eq!(mesh.indices, [0, 1, 2]);
        assert_eq!(mesh.positions[1], [1.0, 0.0, 0.0]);
        let mat = &model.materials[0];
        assert_eq!(mat.name, "stone");
        assert_eq!(mat.alpha, AlphaMode::Mask(0.3));
        assert!(mat.double_sided);
        assert_eq!(mat.base_color_texture.as_deref(), Some("meshes/textures/stone wall.png"));
        // The imported model cooks.
        assert!(matches!(crate::cook(&model, &crate::CookSettings::default()).unwrap(), crate::Cooked::Static(_)));
    }

    /// A two-joint skinned triangle with a sparse morph target.
    pub(super) fn skinned_glb() -> Vec<u8> {
        let mut bin = Vec::new();
        let f32s = |bin: &mut Vec<u8>, values: &[f32]| bin.extend(values.iter().flat_map(|v| v.to_le_bytes()));
        f32s(&mut bin, &[0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 2.0, 0.0]); // 0: positions
        bin.extend([0u8, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0]); // 36: JOINTS_0 (u8)
        f32s(&mut bin, &[1.0, 0.0, 0.0, 0.0, 0.25, 0.75, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]); // 48: WEIGHTS_0
        bin.extend([0u16, 1, 2, 0].iter().flat_map(|i| i.to_le_bytes())); // 96: indices (+ pad)
        for y in [-1.0, -2.0] {
            // 104: inverse binds, column-major: translation (0, y, 0).
            f32s(&mut bin, &[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, y, 0.0, 1.0]);
        }
        bin.extend([2u16, 0].iter().flat_map(|i| i.to_le_bytes())); // 232: sparse index (+ pad)
        f32s(&mut bin, &[0.0, 0.0, 0.5]); // 236: sparse value
        let json = r#"{
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [
                {"name": "Armature", "children": [1, 3]},
                {"name": "Bone", "translation": [0, 1, 0], "children": [2]},
                {"name": "Tip", "translation": [0, 1, 0]},
                {"name": "Body", "mesh": 0, "skin": 0}
            ],
            "skins": [{"joints": [1, 2], "inverseBindMatrices": 4}],
            "meshes": [{"name": "body", "weights": [0.5], "extras": {"targetNames": ["Smile"]},
                "primitives": [{"attributes": {"POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2}, "indices": 3,
                    "targets": [{"POSITION": 5}]}]}],
            "buffers": [{"byteLength": 248}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 36},
                {"buffer": 0, "byteOffset": 36, "byteLength": 12},
                {"buffer": 0, "byteOffset": 48, "byteLength": 48},
                {"buffer": 0, "byteOffset": 96, "byteLength": 6},
                {"buffer": 0, "byteOffset": 104, "byteLength": 128},
                {"buffer": 0, "byteOffset": 232, "byteLength": 2},
                {"buffer": 0, "byteOffset": 236, "byteLength": 12}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 2, 0]},
                {"bufferView": 1, "componentType": 5121, "count": 3, "type": "VEC4"},
                {"bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC4"},
                {"bufferView": 3, "componentType": 5123, "count": 3, "type": "SCALAR"},
                {"bufferView": 4, "componentType": 5126, "count": 2, "type": "MAT4"},
                {"componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [0, 0, 0.5],
                    "sparse": {"count": 1, "indices": {"bufferView": 5, "componentType": 5123}, "values": {"bufferView": 6}}}
            ]
        }"#;
        glb(json, bin)
    }

    #[test]
    fn imports_skins_and_sparse_morph_targets() {
        let model = GltfImporter.import("meshes/actors/body.glb", &skinned_glb()).unwrap();
        let names: Vec<&str> = model.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["Armature", "Bone", "Tip", "Body", "body#0"]);
        let mesh = &model.meshes[0];
        assert!(mesh.skinned);
        let skin = mesh.skin.as_ref().unwrap();
        assert_eq!(skin.joints.iter().map(|j| j.node).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(skin.joints[1].inverse_bind[13], -2.0, "column-major translation");
        assert_eq!(skin.influences, [vec![(0, 1.0)], vec![(0, 0.25), (1, 0.75)], vec![(1, 1.0)]]);
        let target = &mesh.morph_targets[0];
        assert_eq!((target.name.as_str(), target.default_weight), ("Smile", 0.5));
        assert_eq!(target.positions, [[0.0; 3], [0.0; 3], [0.0, 0.0, 0.5]], "sparse expands to dense");

        // It cooks to a skinned model whose joints are the skin's nodes.
        let crate::Cooked::Skinned(cooked) = crate::cook(&model, &crate::CookSettings::default()).unwrap() else {
            panic!("expected a skinned cook");
        };
        assert_eq!(cooked.joints.iter().map(|j| j.name.as_str()).collect::<Vec<_>>(), ["Bone", "Tip"]);
        assert_eq!(cooked.morph_targets[0].name, "Smile");
        let (vertices, _) = cooked.model.lods[0].submeshes[0].decode().unwrap();
        let (skin, morphs) = cooked.decode_streams(0, 0).unwrap();
        let tip = vertices.iter().position(|v| v.position == [0.0, 2.0, 0.0]).unwrap();
        assert_eq!((skin[tip].joints[0], skin[tip].weights), (1, [1.0, 0.0, 0.0, 0.0]));
        assert_eq!(morphs[tip].position, [0.0, 0.0, 0.5]);
        let mid = vertices.iter().position(|v| v.position == [1.0, 1.0, 0.0]).unwrap();
        assert_eq!((skin[mid].joints, skin[mid].weights), ([1, 0, 0, 0], [0.75, 0.25, 0.0, 0.0]));
    }

    #[test]
    fn rejects_external_buffers() {
        let json = br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4,"uri":"data.bin"}]}"#;
        let err = GltfImporter.import("a.gltf", json).unwrap_err();
        assert!(err.message.contains("external buffer"), "{err}");
    }

    #[test]
    fn resolves_relative_uris() {
        assert_eq!(resolve_uri("a/b/c.glb", "./t.png"), "a/b/t.png");
        assert_eq!(resolve_uri("a/b/c.glb", "../../T.png"), "t.png");
        assert_eq!(resolve_uri("c.glb", "x/y.png"), "x/y.png");
    }

    /// A normalised `i16`, glTF's `KHR_mesh_quantization` convention.
    fn q16(value: f32) -> i16 {
        #[allow(clippy::cast_possible_truncation)]
        let q = (value.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        q
    }

    /// Appends `bytes` to `buffer` at a 4-byte-aligned offset.
    fn append(buffer: &mut Vec<u8>, bytes: &[u8]) -> (usize, usize) {
        while !buffer.len().is_multiple_of(4) {
            buffer.push(0);
        }
        let offset = buffer.len();
        buffer.extend_from_slice(bytes);
        (offset, bytes.len())
    }

    /// The eight corners of the cube `[-0.5, 0.5]^3`, in index order
    /// `x + 2y + 4z`.
    fn cube_corners() -> Vec<[f32; 3]> {
        let mut corners = Vec::new();
        for z in [-0.5f32, 0.5] {
            for y in [-0.5f32, 0.5] {
                for x in [-0.5f32, 0.5] {
                    corners.push([x, y, z]);
                }
            }
        }
        corners
    }

    /// A cube quantised to normalised `i16` and meshopt-compressed, the way
    /// gltfpack / glTF-Transform write a `KHR_mesh_quantization` GLB (Swash
    /// `tools/assets/lib/glb.mjs:29-35`).
    pub(super) fn quantised_cube_glb(filter: Option<&str>, extra_required: Option<&str>) -> Vec<u8> {
        let corners = cube_corners();
        let mut positions = [[0u8; 8]; 8];
        let mut normals = [[0u8; 8]; 8];
        let mut uvs = [[0u8; 4]; 8];
        let inv = 1.0 / 3.0f32.sqrt();
        for (i, corner) in corners.iter().enumerate() {
            for c in 0..3 {
                positions[i][c * 2..c * 2 + 2].copy_from_slice(&q16(corner[c]).to_le_bytes());
                normals[i][c * 2..c * 2 + 2].copy_from_slice(&q16(corner[c] * 2.0 * inv).to_le_bytes());
            }
            let uv = [corner[0] + 0.5, corner[2] + 0.5];
            for c in 0..2 {
                uvs[i][c * 2..c * 2 + 2].copy_from_slice(&q16(uv[c]).to_le_bytes());
            }
        }
        let indices: [u32; 36] = [
            0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 5, 7, 1, 7, 3,
        ];
        let position_stream = meshopt::encode_vertex_buffer(&positions).unwrap();
        let normal_stream = meshopt::encode_vertex_buffer(&normals).unwrap();
        let uv_stream = meshopt::encode_vertex_buffer(&uvs).unwrap();
        let index_stream = meshopt::encode_index_buffer(&indices, corners.len()).unwrap();
        let mut compressed = Vec::new();
        let (position_at, position_len) = append(&mut compressed, &position_stream);
        let (normal_at, normal_len) = append(&mut compressed, &normal_stream);
        let (uv_at, uv_len) = append(&mut compressed, &uv_stream);
        let (index_at, index_len) = append(&mut compressed, &index_stream);
        let filter = filter.map_or_else(String::new, |f| format!(", \"filter\": \"{f}\""));
        let extra = extra_required.map_or_else(String::new, |e| format!(", \"{e}\""));
        let json = format!(
            r#"{{
  "asset": {{"version": "2.0"}},
  "extensionsUsed": ["EXT_meshopt_compression", "KHR_mesh_quantization"],
  "extensionsRequired": ["EXT_meshopt_compression", "KHR_mesh_quantization"{extra}],
  "scene": 0,
  "scenes": [{{"nodes": [0]}}],
  "nodes": [{{"name": "cube", "mesh": 0}}],
  "meshes": [{{"name": "cube", "primitives": [{{"attributes": {{"POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2}}, "indices": 3}}]}}],
  "buffers": [{{"byteLength": {compressed_len}}}, {{"byteLength": 232, "extensions": {{"EXT_meshopt_compression": {{"fallback": true}}}}}}],
  "bufferViews": [
    {{"buffer": 1, "byteOffset": 0, "byteLength": 64, "byteStride": 8, "target": 34962,
      "extensions": {{"EXT_meshopt_compression": {{"buffer": 0, "byteOffset": {position_at}, "byteLength": {position_len}, "byteStride": 8, "count": 8, "mode": "ATTRIBUTES"{filter}}}}}}},
    {{"buffer": 1, "byteOffset": 64, "byteLength": 64, "byteStride": 8, "target": 34962,
      "extensions": {{"EXT_meshopt_compression": {{"buffer": 0, "byteOffset": {normal_at}, "byteLength": {normal_len}, "byteStride": 8, "count": 8, "mode": "ATTRIBUTES"}}}}}},
    {{"buffer": 1, "byteOffset": 128, "byteLength": 32, "byteStride": 4, "target": 34962,
      "extensions": {{"EXT_meshopt_compression": {{"buffer": 0, "byteOffset": {uv_at}, "byteLength": {uv_len}, "byteStride": 4, "count": 8, "mode": "ATTRIBUTES"}}}}}},
    {{"buffer": 1, "byteOffset": 160, "byteLength": 72, "target": 34963,
      "extensions": {{"EXT_meshopt_compression": {{"buffer": 0, "byteOffset": {index_at}, "byteLength": {index_len}, "byteStride": 2, "count": 36, "mode": "TRIANGLES"}}}}}}
  ],
  "accessors": [
    {{"bufferView": 0, "componentType": 5122, "count": 8, "type": "VEC3", "normalized": true,
      "min": [-16384, -16384, -16384], "max": [16384, 16384, 16384]}},
    {{"bufferView": 1, "componentType": 5122, "count": 8, "type": "VEC3", "normalized": true}},
    {{"bufferView": 2, "componentType": 5122, "count": 8, "type": "VEC2", "normalized": true}},
    {{"bufferView": 3, "componentType": 5123, "count": 36, "type": "SCALAR"}}
  ]
}}"#,
            compressed_len = compressed.len()
        );
        glb(&json, compressed)
    }

    #[test]
    fn imports_quantised_meshopt_cube() {
        let bytes = quantised_cube_glb(None, None);
        let model = GltfImporter.import("meshes/cube.glb", &bytes).unwrap();
        assert_eq!(model.meshes.len(), 1);
        let mesh = &model.meshes[0];
        let tolerance = 1.0 / 32767.0 + 1e-6;
        for corner in cube_corners() {
            let found = mesh
                .positions
                .iter()
                .any(|p| (0..3).all(|c| (p[c] - corner[c]).abs() <= tolerance));
            assert!(found, "corner {corner:?} missing after dequantising: {:?}", mesh.positions);
        }
        let normals = mesh.normals.as_ref().unwrap();
        assert_eq!(normals.len(), 8);
        let inv = 1.0 / 3.0f32.sqrt();
        for normal in normals {
            let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            assert!((length - 1.0).abs() < 0.01, "normal {normal:?} length {length}");
            assert!(normal.iter().all(|c| (c.abs() - inv).abs() < 0.01));
        }
        let uvs = mesh.uvs.as_ref().unwrap();
        assert_eq!(uvs.len(), 8);
        assert!(uvs.iter().all(|uv| (0..2).all(|c| uv[c] - uv[c].round() == 0.0 || (uv[c] - uv[c].round()).abs() <= tolerance)));
        assert_eq!(mesh.indices.len(), 36);
        // The index codec may rotate a triangle's three indices; the cycle and
        // winding stay the same.
        let canonical = |indices: &[u32]| -> Vec<[u32; 3]> {
            indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|tri| {
                    let mut tri = *tri;
                    let first = (0..3).min_by_key(|&i| tri[i]).unwrap();
                    tri.rotate_left(first);
                    tri
                })
                .collect()
        };
        let expected: [u32; 36] = [
            0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 5, 7, 1, 7, 3,
        ];
        assert_eq!(canonical(&mesh.indices), canonical(&expected));
        assert!(matches!(crate::cook(&model, &crate::CookSettings::default()).unwrap(), crate::Cooked::Static(_)));
    }

    #[test]
    fn refuses_filtered_meshopt_streams() {
        let bytes = quantised_cube_glb(Some("OCTAHEDRAL"), None);
        let err = GltfImporter.import("meshes/cube.glb", &bytes).unwrap_err();
        assert!(err.message.contains("filter") && err.message.contains("OCTAHEDRAL"), "{}", err.message);
    }

    #[test]
    fn other_required_extensions_still_fail_validation() {
        let bytes = quantised_cube_glb(None, Some("KHR_unknown_test"));
        let err = GltfImporter.import("meshes/cube.glb", &bytes).unwrap_err();
        assert!(err.message.contains("invalid glTF") || err.message.contains("Unsupported"), "{}", err.message);
    }

    #[test]
    fn imports_swash_pebbles_glb_when_present() {
        let path = "D:/Gamedev/swash/public/assets/rocks/pebbles.glb";
        let Ok(bytes) = std::fs::read(path) else { return };
        let model = GltfImporter.import("rocks/pebbles.glb", &bytes).unwrap();
        assert_eq!(model.meshes.len(), 48, "16 pebbles x (lod0, lod1, hull)");
        assert!(model.meshes.iter().flat_map(|m| m.positions.iter()).all(|p| p.iter().all(|c| c.is_finite())));
        let max = model
            .meshes
            .iter()
            .flat_map(|m| m.positions.iter())
            .flat_map(|p| p.iter())
            .fold(0.0f32, |m, c| m.max(c.abs()));
        assert!(max > 0.9 && max <= 1.001, "positions stay normalised, max coordinate {max}");
        let normals = model.meshes[0].normals.as_ref().unwrap();
        assert!(normals.iter().all(|n| ((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.0).abs() < 0.01));
        assert!(
            model
                .meshes
                .iter()
                .all(|m| m.indices.iter().all(|&i| usize::try_from(i).is_ok_and(|i| i < m.positions.len())))
        );
    }
}
