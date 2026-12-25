//! What a model gives to make cloth of: its cooked file read once more for its vertices ([`ClothModel`]), and its cloths ([`fitted`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bevy_asset::io::Reader;
use bevy_asset::{Asset, AssetLoader, LoadContext, RenderAssetUsages};
use bevy_math::Vec3;
use bevy_mesh::{Indices, Mesh, PrimitiveTopology};
use bevy_reflect::TypePath;
use sf_cloth_bevy::ATTRIBUTE_CLOTH;
use sf_cloth_bevy::sf_cloth::{BendSettings, ClothFit, ClothKind, ClothParts, Geometry, Sheet, sheets};
use sf_model::{Cooked, Material};
use sf_model_bevy::SfMeshLoadError;
use sf_records::RecordId;

/// A cooked model as cloth is made of it. The drawn one keeps no vertices in main memory.
#[derive(Asset, TypePath, Clone, Debug, Default)]
pub(crate) struct ClothModel(Arc<Parts>);

#[derive(Debug, Default)]
struct Parts {
    materials: Vec<Material>,
    /// The material of each submesh, level by level.
    levels: Vec<Vec<u32>>,
    /// The finest level, by material.
    geometry: BTreeMap<u32, Geometry>,
}

/// Reads a cooked model as a [`ClothModel`]. Bevy picks it over `sf_model_bevy`'s loader of the same ending by the type asked for.
#[derive(Default, TypePath)]
pub(crate) struct ClothModelLoader;

impl AssetLoader for ClothModelLoader {
    type Asset = ClothModel;
    type Settings = ();
    type Error = SfMeshLoadError;

    async fn load(&self, reader: &mut dyn Reader, _settings: &(), _cx: &mut LoadContext<'_>) -> Result<ClothModel, SfMeshLoadError> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        // What moves by itself is not drawn as a static: nothing to take the place of.
        let Cooked::Static(model) = Cooked::from_bytes(&bytes)? else { return Ok(ClothModel::default()) };
        let mut geometry: BTreeMap<u32, Geometry> = BTreeMap::new();
        for sub in model.lods.first().into_iter().flat_map(|level| &level.submeshes) {
            let (vertices, indices) = sub.decode()?;
            let part = geometry.entry(sub.material).or_default();
            let first = u32::try_from(part.positions.len()).unwrap_or(u32::MAX);
            part.positions.extend(vertices.iter().map(|v| v.position));
            if model.has_normals {
                part.normals.extend(vertices.iter().map(|v| v.normal));
            }
            if model.has_uvs {
                part.uvs.extend(vertices.iter().map(|v| v.uv));
            }
            if model.has_colors {
                part.colors.extend(vertices.iter().map(|v| v.color.map(|c| f32::from(c) / 255.0)));
            }
            part.indices.extend(indices.iter().map(|i| first + i));
        }
        let levels = model.lods.iter().map(|level| level.submeshes.iter().map(|s| s.material).collect()).collect();
        Ok(ClothModel(Arc::new(Parts { materials: model.materials, levels, geometry })))
    }

    fn extensions(&self) -> &[&str] {
        &["sfmesh"]
    }
}

/// The cloths of a model, and which of its parts they take the place of.
#[derive(Debug, Default)]
pub(crate) struct Fitted {
    /// The material of each submesh, level by level: the order of a template's parts.
    pub levels: Vec<Vec<u32>>,
    pub cloths: Vec<FittedPart>,
    /// Parts a rule names that stay the model's own, and why.
    pub refused: Vec<String>,
}

/// The cloths of everything drawn with one material.
#[derive(Debug)]
pub(crate) struct FittedPart {
    pub material: u32,
    pub kind: RecordId,
    pub pieces: Vec<(Mesh, ClothFit)>,
}

/// Makes the cloths `rule` names in `model`. Takes long for a large one: off the main thread.
pub(crate) fn fitted(model: &ClothModel, rule: &ClothParts, kinds: &HashMap<RecordId, Arc<ClothKind>>, smallest: f32, bend: &BendSettings) -> Fitted {
    let Parts { materials, levels, geometry } = &*model.0;
    let named = |material: u32| {
        let m = materials.get(material as usize)?;
        rule.part(&m.name, m.base_color_texture.as_deref())
    };
    let (sum, area) = geometry
        .iter()
        .filter(|(material, _)| named(**material).is_none())
        .filter_map(|(_, part)| part.middle())
        .fold((Vec3::ZERO, 0.0), |(sum, all), (middle, area)| (sum + middle * area, all + area));
    let rest = (area > 0.0).then(|| sum / area);
    let mut out = Fitted { levels: levels.clone(), ..Fitted::default() };
    for (material, part) in geometry {
        let Some(named) = named(*material) else { continue };
        let made = kinds
            .get(&named.cloth)
            .ok_or_else(|| "there is no such kind of cloth".to_owned())
            .and_then(|kind| sheets(part, named, kind, rest, smallest, bend));
        match made {
            Ok(sheets) => out.cloths.push(FittedPart {
                material: *material,
                kind: named.cloth.clone(),
                pieces: sheets.into_iter().map(|sheet| (sheet.fit, mesh(sheet))).map(|(fit, mesh)| (mesh, fit)).collect(),
            }),
            Err(why) => {
                let name = materials.get(*material as usize).map_or("", |m| m.name.as_str());
                out.refused.push(format!("{name:?} as {}: {why}", named.cloth.as_str()));
            }
        }
    }
    out
}

fn mesh(Sheet { fit, mesh, cloth }: Sheet) -> Mesh {
    let count = mesh.positions.len();
    let or = |given: Vec<_>, else_: [f32; 3]| if given.len() == count { given } else { vec![else_; count] };
    let uvs = if mesh.uvs.len() == count { mesh.uvs } else { vec![[0.0_f32; 2]; count] };
    let mut made = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, or(mesh.normals, fit.normal.to_array()))
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, mesh.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(ATTRIBUTE_CLOTH, cloth)
        .with_inserted_indices(Indices::U32(mesh.indices));
    if mesh.colors.len() == count {
        made.insert_attribute(Mesh::ATTRIBUTE_COLOR, mesh.colors);
    }
    made
}
