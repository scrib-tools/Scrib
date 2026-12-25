//! A forest's trees as real models ([`TreeModel`], big-world-rendering.md "Species and assets"): cooked LOD levels of several
//! parts for the near trees, and the same geometry with its textures in main memory for the impostors' pictures and for the
//! numbers the far forest needs ([`TreeShape::measure`]). The host finds and reads the files; nothing here knows a path.

use std::sync::Arc;

use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_ecs::prelude::Resource;
use bevy_math::{Vec2, Vec3, Vec4};
use bevy_mesh::Mesh;
use bevy_pbr::StandardMaterial;
use sf_bigworld::{CanopySpecies, SpeciesDims, TreeFrame};
use sf_lod::{CaptureMesh, ImpostorAtlas, ImpostorSettings, OctaMode, ShadeAtlas, Skin, capture, capture_lit, capture_shade};
use sf_lod::{TextureImage, bake::capture_mesh, texture::srgb_to_linear};
use sf_model::{AlphaMode, CookedModel, CookedSubmesh, LodScreen, Material};

/// How errors of LOD levels become distances: the rule of the game's other models ([`sf_model::lod_ranges`]). The host keeps
/// it equal to theirs.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct TreeLodScreen(pub LodScreen);

/// How a model stands at scale 1: raised by `lift_m` metres of its own size, then `scale` times that size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TreeStand {
    pub lift_m: f32,
    pub scale: f32,
}

/// One LOD level.
#[derive(Clone, Debug)]
pub struct TreeLod {
    /// Metres off the finest level, at the model's own size.
    pub error_m: f32,
    pub triangles: u32,
    pub parts: Vec<(Handle<Mesh>, Handle<StandardMaterial>)>,
}

/// A model the near trees draw and the impostors picture, by kind in [`crate::CanopyForest::models`].
#[derive(Clone, Debug)]
pub struct TreeModel {
    pub name: String,
    pub stand: TreeStand,
    /// Finest first, at least one.
    pub lods: Vec<TreeLod>,
    /// Those of its materials that let light through. The host's materials say how much.
    pub leaves: Vec<Handle<StandardMaterial>>,
    pub shape: Arc<TreeShape>,
}

pub(crate) type Models = [Option<Arc<TreeModel>>];

/// Whether both lists hold the very same models.
pub(crate) fn same(a: &Models, b: &Models) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.as_ref().map(Arc::as_ptr) == b.as_ref().map(Arc::as_ptr))
}

/// A material of a [`TreeShape`].
#[derive(Clone, Debug, Default)]
pub struct TreeSkin {
    pub texture: Option<TextureImage>,
    /// The alpha below which nothing is there.
    pub cutoff: f32,
    /// Its leaf share is known once the host has made its material ([`TreeParts::into_model`]).
    pub skin: Skin,
}

/// The finest level in main memory, standing as at scale 1 (its foot at the origin), with a texture per material.
#[derive(Clone, Debug, Default)]
pub struct TreeShape {
    pub mesh: CaptureMesh,
    /// By [`CaptureMesh::triangle_material`].
    pub skins: Vec<TreeSkin>,
}

impl TreeShape {
    /// The pictures of it, around a point of its trunk line, with that sphere's height and radius. `lit`: as the near trees'
    /// renderer shows its faces ([`capture_lit`]); else all there is, from both sides.
    pub(crate) fn capture(&self, settings: &ImpostorSettings, lit: bool) -> (ImpostorAtlas, f32, f32) {
        let (middle, radius) = self.sphere();
        let shade = |m, uv, color| self.texel(m, uv, color);
        let atlas = if lit {
            capture_lit(&self.mesh, middle, radius, settings, &shade, &|m| self.skin(m))
        } else {
            capture(&self.mesh, middle, radius, settings, &shade)
        };
        (atlas, middle.y, radius)
    }

    /// The shade of what [`Self::capture`] pictures.
    pub(crate) fn shade(&self, settings: &ImpostorSettings) -> ShadeAtlas {
        let (middle, radius) = self.sphere();
        capture_shade(&self.mesh, middle, radius, settings, &|m, uv, color| self.texel(m, uv, color), &|m| self.skin(m))
    }

    fn sphere(&self) -> (Vec3, f32) {
        let at = &self.mesh.positions;
        let (low, high) = at.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
        let middle = if at.is_empty() { Vec3::ZERO } else { Vec3::Y * f32::midpoint(low, high) };
        (middle, at.iter().map(|p| p.distance(middle)).fold(0.0, f32::max))
    }

    fn skin(&self, material: u32) -> Skin {
        self.skins.get(material as usize).map_or_else(Skin::default, |s| s.skin)
    }

    fn texel(&self, material: u32, uv: Vec2, color: Vec4) -> Option<Vec4> {
        let (texture, cutoff) = self.skins.get(material as usize).map_or((None, 0.0), |s| (s.texture.as_ref(), s.cutoff));
        let color = color * texture.map_or(Vec4::ONE, |t| t.sample(uv));
        (color.w >= cutoff).then_some(color)
    }

    /// What the far forest needs, from what is seen of it (cut-outs open): the top over the foot, the width of a round crown
    /// that covers as much ground, how much more it covers from the side (mean of eight), and its mean colour from above and
    /// the sides. Leaves on upright cards are hardly there from above: a tree counts as covering at least a quarter of its side
    /// there. `None` when nothing of it is to be seen from the side.
    #[must_use]
    #[allow(clippy::cast_precision_loss, reason = "a few texels")]
    pub fn measure(&self) -> Option<CanopySpecies> {
        // tunables: const (how it is measured: 3 x 3 pictures of a half sphere are straight down and eight level ones)
        const LOOK: ImpostorSettings = ImpostorSettings { mode: OctaMode::Hemi, frames: 3, frame_px: 128, supersample: 2 };
        // tunables: const (how it is measured: slimmer than any crown but a column's, `rho` 1 is a ball and 3 a tall narrow one)
        const SLIMMEST: f32 = 4.0;
        let (atlas, middle, radius) = self.capture(&LOOK, false);
        let (px, side) = (LOOK.frame_px, LOOK.atlas_px());
        let texel_m = 2.0 * radius / px as f32;
        let (mut top, mut level, mut height, mut color) = (0.0_f32, 0.0_f32, f32::MIN, Vec3::ZERO);
        let texels = atlas.albedo.as_chunks::<4>().0;
        for (i, [r, g, b, a]) in (0..side * side).zip(texels).filter(|(_, t)| t[3] > 0) {
            let (x, y, share) = (i % side, i / side, f32::from(*a) / 255.0);
            color += share * Vec3::from([*r, *g, *b].map(srgb_to_linear));
            if (x / px, y / px) == (1, 1) {
                top += share;
            } else {
                level += share / 8.0;
                height = height.max(middle + radius - (y % px) as f32 * texel_m);
            }
        }
        let color = color / (top + 8.0 * level);
        let top = top.max(level / SLIMMEST);
        let crown_m = 2.0 * (top * texel_m * texel_m / std::f32::consts::PI).sqrt();
        let species = CanopySpecies {
            dims: SpeciesDims { height_m: height, crown_m },
            albedo: color.to_array(),
            rho: level / top,
        };
        (level > 0.0 && height > 0.0).then_some(species)
    }
}

/// Error, triangles, and per part its mesh and material.
type PartsLod = (f32, u32, Vec<(Mesh, Material)>);

/// A [`TreeModel`] off the main thread, before its meshes and materials are assets.
pub struct TreeParts {
    pub name: String,
    pub stand: TreeStand,
    lods: Vec<PartsLod>,
    pub shape: TreeShape,
    pub measured: CanopySpecies,
}

impl TreeParts {
    /// `texture` reads a material's texture. `height_m`: the model is scaled to stand that tall; without, it keeps its size.
    ///
    /// # Errors
    /// When the model does not decode or shows nothing.
    pub fn from_cooked(
        name: &str,
        model: &CookedModel,
        (lift_m, height_m): (f32, Option<f32>),
        mut texture: impl FnMut(&str) -> Option<TextureImage>,
    ) -> Result<Self, String> {
        let first = model.lods.first().ok_or("it has no levels")?;
        let (mut mesh, cutoffs) = capture_mesh(model).map_err(|e| e.to_string())?;
        for p in &mut mesh.positions {
            p.y += lift_m;
        }
        let material = |m: u32| model.materials.get(m as usize).cloned().unwrap_or_default();
        let cut_out = |m: &Material| !matches!(m.alpha, AlphaMode::Opaque);
        let skins = first.submeshes.iter().zip(cutoffs).map(|(s, cutoff)| {
            let m = material(s.material);
            let skin = Skin { double_sided: m.double_sided, leaf: 0.0 };
            TreeSkin { texture: m.base_color_texture.and_then(|p| texture(&p)), cutoff, skin }
        });
        let skins = skins.collect();
        let mut shape = TreeShape { mesh, skins };
        let mut measured = shape.measure().ok_or("nothing of it is over the ground")?;
        let scale = height_m.map_or(1.0, |h| h / measured.dims.height_m);
        for p in &mut shape.mesh.positions {
            *p *= scale;
        }
        measured.dims.height_m *= scale;
        measured.dims.crown_m *= scale;
        let frame = TreeFrame { lift_m, height_m: measured.dims.height_m / scale };
        let mut lods = Vec::new();
        for lod in &model.lods {
            let mesh = |s: &CookedSubmesh| {
                let mut mesh = sf_model_bevy::submesh_to_mesh(model, s, RenderAssetUsages::RENDER_WORLD, true)?;
                let (vertices, indices) = s.decode()?;
                let at: Vec<[f32; 3]> = vertices.iter().map(|v| v.position).collect();
                let of = material(s.material);
                crate::wind::paint(&mut mesh, &at, &indices, frame, cut_out(&of) || of.double_sided);
                Ok(mesh)
            };
            let parts = lod.submeshes.iter().map(|s| Ok((mesh(s)?, material(s.material)))).collect::<Result<_, sf_model::FormatError>>();
            lods.push((lod.error, lod.triangle_count(), parts.map_err(|e| e.to_string())?));
        }
        Ok(Self { name: name.to_owned(), stand: TreeStand { lift_m, scale }, lods, shape, measured })
    }

    /// Its meshes and materials as assets; `material` maps a material as the host's other models do and says whether it lets
    /// light through.
    pub fn into_model(mut self, meshes: &mut Assets<Mesh>, mut material: impl FnMut(&Material) -> (Handle<StandardMaterial>, bool)) -> TreeModel {
        let mut leaves = Vec::new();
        let mut material = |m: &Material| {
            let (made, leaf) = material(m);
            if leaf && !leaves.contains(&made) {
                leaves.push(made.clone());
            }
            made
        };
        let lods = self.lods.into_iter().map(|(error_m, triangles, parts)| {
            let parts = parts.into_iter().map(|(mesh, m)| (meshes.add(mesh), material(&m))).collect();
            TreeLod { error_m, triangles, parts }
        });
        let lods: Vec<TreeLod> = lods.collect();
        // The shape's materials are the finest level's parts, in order.
        for (skin, (_, made)) in self.shape.skins.iter_mut().zip(lods.iter().take(1).flat_map(|l| &l.parts)) {
            skin.skin.leaf = f32::from(u8::from(leaves.contains(made)));
        }
        TreeModel { name: self.name, stand: self.stand, lods, leaves, shape: Arc::new(self.shape) }
    }
}
