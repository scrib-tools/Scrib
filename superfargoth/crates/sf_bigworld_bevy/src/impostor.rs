//! [`TreeImpostorsPlugin`]: pictures of the forest's trees and the material that draws them (big-world-rendering.md
//! "Tiers", T1), from the same [`CanopyForest`] as the near trees and the far forest.
//!
//! Each species is pictured from [`ImpostorSettings::frames`]² directions on a worker thread ([`capture_species`]), from the
//! very shape the near trees draw. A tree is then one card that faces the camera and blends the three nearest pictures. Cards
//! are drawn in clusters of [`CLUSTER_CARDS`]: a cluster is one slot of a GPU instance batch, its trees are 16-byte instances
//! in a storage buffer (`crate::blocks`), and the vertex shader leaves out the trees that are still meshes or already the far
//! forest's. The cut-out is decided once, in the camera prepass ("Fill rules" 1 and 5).
//!
//! A species with a [`TreeModel`] is pictured from that, its textures and cut-outs included.
//!
//! This module keeps the pictures and the material ([`TreeImpostors`]); `crate::far_trees` fills the clusters.

use std::sync::Arc;

use bevy_app::{App, Last, Plugin, PostUpdate};
use bevy_asset::{Asset, Assets, Handle, RenderAssetUsages, embedded_asset};
use bevy_camera::Projection;
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_material::{AlphaMode, OpaqueRendererMethod};
use bevy_math::{UVec4, Vec3, Vec4};
use bevy_mesh::{Indices, Mesh, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy_pbr::gpu_instance_batch::GpuInstanceBatchPlugin;
use bevy_pbr::{MATERIAL_BIND_GROUP_INDEX, Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin, StandardMaterial};
use bevy_reflect::TypePath;
use bevy_render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy_render::storage::ShaderBuffer;
use bevy_shader::{ShaderRef, load_shader_library};
use bevy_tasks::{AsyncComputeTaskPool, Task, block_on};
use bevy_transform::TransformSystems;
use sf_bigworld::{CanopySpecies, StandInMesh, StandInShape, ViewScale, stand_in, tunables};
use sf_lod::{CaptureMesh, ImpostorAtlas, ImpostorSettings, OctaMode, ShadeAtlas, Skin, capture_lit, capture_shade};
use sf_lod_bevy::{OctaShaderPlugin, atlas_arrays, depth_equal_main_pass, shade_array};
use sf_diag_bevy::DiagCounters;
use sf_terrain_bevy::{TerrainCamera, TerrainOrigin, TerrainSystems};
use sf_tunables_bevy::TunablesAppExt;
use sf_wind_bevy::{WindBuffer, wind_shader_defs};

use crate::canopy::CanopyMathPlugin;
use crate::far_trees::{self, TreeImpostorsStats};
use crate::models::{self, TreeModel};
use crate::near::{self, NearTreesReach};
use crate::upload::{self, SlotUploads};
use crate::view::{self, MainPassHeights, ViewData};
use crate::wind::{self, TreeWindLook, TreeWindSettings};
use crate::{CanopyForest, CanopySettings, NearTreesSettings};

const SHADER: &str = "embedded://sf_bigworld_bevy/shaders/tree_impostor.wesl";
const PREPASS_SHADER: &str = "embedded://sf_bigworld_bevy/shaders/tree_impostor_prepass.wesl";

/// Cards of one cluster.
// tunables: const (layout of the cluster mesh and of a place of the pool)
pub(crate) const CLUSTER_CARDS: u32 = 128;

/// The impostors' settings, each field one tunable of `sf_bigworld::tunables`. The size at which a mesh ends and the colours
/// of a tree without a model are the near trees' ([`NearTreesSettings`]), the sizes at which trees leave the far forest's
/// ([`CanopySettings`]).
#[allow(clippy::struct_excessive_bools, reason = "one switch each")]
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct TreeImpostorsSettings {
    pub enabled: bool,
    pub frames: u32,
    pub frame_px: u32,
    pub alpha_cutoff: f32,
    pub depth_equal: bool,
    pub mesh_light: bool,
    pub crown_shade: bool,
    pub wet: bool,
    pub fade_band: f32,
    pub max_clusters: u32,
    pub clusters_per_frame: u32,
    pub update_m: f32,
}

impl Default for TreeImpostorsSettings {
    fn default() -> Self {
        Self {
            enabled: tunables::IMPOSTOR_ENABLED.default_value(),
            frames: tunables::IMPOSTOR_FRAMES.default_value(),
            frame_px: tunables::IMPOSTOR_FRAME_PX.default_value(),
            alpha_cutoff: tunables::IMPOSTOR_ALPHA_CUTOFF.default_value(),
            depth_equal: tunables::IMPOSTOR_DEPTH_EQUAL.default_value(),
            mesh_light: tunables::IMPOSTOR_MESH_LIGHT.default_value(),
            crown_shade: tunables::IMPOSTOR_CROWN_SHADE.default_value(),
            wet: tunables::IMPOSTOR_WET.default_value(),
            fade_band: tunables::FADE_BAND.default_value(),
            max_clusters: tunables::IMPOSTOR_MAX_CLUSTERS.default_value(),
            clusters_per_frame: tunables::IMPOSTOR_CLUSTERS_PER_FRAME.default_value(),
            update_m: tunables::IMPOSTOR_UPDATE_M.default_value(),
        }
    }
}

impl TreeImpostorsSettings {
    pub(crate) fn capture(&self) -> ImpostorSettings {
        ImpostorSettings { frames: self.frames, frame_px: self.frame_px.next_power_of_two(), ..ImpostorSettings::default() }
    }
}

/// `tree_impostor_common.wesl`'s `TreeImpostorParams`, field for field.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct TreeImpostorParams {
    /// Frames per side, mode (0 hemi, 1 full), frame texels, 1 = the pictures' own colour without light (tests).
    pub atlas: UVec4,
    /// Entries of `trees` per cluster (its header and its trees), yzw unused.
    pub pool: UVec4,
    /// Edge of a tile (m), alpha cutoff, 1 = lit as the meshes are (`mesh_light`), unused.
    pub look: Vec4,
    /// Metres: the trees leave between x and y; z a mesh's reach per metre of its tree's height (0: no meshes), w how far the
    /// meshes may lag the camera.
    pub reach: Vec4,
    /// x: share of the mesh's reach over which a card comes in under it; y metres within which no mesh is missing.
    pub fade: Vec4,
    /// Read while [`TreeImpostorMaterial::windy`].
    pub wind: TreeWindLook,
}

/// The cards of a forest, all species in one material: their pictures are the layers of two texture arrays.
#[allow(clippy::struct_excessive_bools, reason = "one switch each")]
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(TreeImpostorKey)]
pub struct TreeImpostorMaterial {
    #[uniform(0)]
    pub params: TreeImpostorParams,
    /// Per species `[middle_m, radius_m, height_m, 0]` ([`SpeciesCard`]), then its leaf and its bark ([`SurfaceLook`]).
    #[storage(1, read_only)]
    pub species: Handle<ShaderBuffer>,
    /// sRGB albedo + coverage.
    #[texture(2, dimension = "2d_array")]
    #[sampler(3)]
    pub albedo: Handle<Image>,
    /// Mean model-space normal + share of leaves ([`capture_lit`]).
    #[texture(4, dimension = "2d_array")]
    pub normal_depth: Handle<Image>,
    /// Clusters of trees (`crate::blocks`).
    #[storage(5, read_only)]
    pub trees: Handle<ShaderBuffer>,
    /// The shade of a tree on itself ([`capture_shade`]), once it is pictured.
    #[texture(6, dimension = "2d_array")]
    #[sampler(7)]
    pub shade: Option<Handle<Image>>,
    /// `sf_wind_bevy::WindBuffer`, or anything while not `windy`.
    #[storage(8, read_only)]
    pub wind: Handle<ShaderBuffer>,
    /// The main pass tests depth-equal and never discards ([`depth_equal_main_pass`]). Not a binding: the pipeline key.
    pub depth_equal: bool,
    /// Light goes through some of the leaves. Not a binding either.
    pub transmits: bool,
    /// `shade` is read. Not a binding either.
    pub shaded: bool,
    /// The wind moves the cards. Not a binding either.
    pub windy: bool,
    /// The rain wets the cards, in views with surface weather. Not a binding either.
    pub wet: bool,
}

/// The pipeline key of [`TreeImpostorMaterial`].
#[allow(clippy::struct_excessive_bools, reason = "one switch each")]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TreeImpostorKey {
    depth_equal: bool,
    transmits: bool,
    shaded: bool,
    windy: bool,
    wet: bool,
}

impl From<&TreeImpostorMaterial> for TreeImpostorKey {
    fn from(m: &TreeImpostorMaterial) -> Self {
        Self { depth_equal: m.depth_equal, transmits: m.transmits, shaded: m.shaded, windy: m.windy, wet: m.wet }
    }
}

impl Material for TreeImpostorMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(self.params.look.y)
    }
    fn opaque_render_method(&self) -> OpaqueRendererMethod {
        // No G-buffer writer: shaded in the forward pass on every render path.
        OpaqueRendererMethod::Forward
    }
    fn enable_shadows() -> bool {
        // Fill rule 1: cards cast into no cascade.
        false
    }
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // For the prepass too.
        descriptor.vertex.buffers =
            vec![layout.0.get_layout(&[Mesh::ATTRIBUTE_UV_0.at_shader_location(0), Mesh::ATTRIBUTE_UV_1.at_shader_location(1)])?];
        if key.bind_group_data.transmits && let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.push("STANDARD_MATERIAL_DIFFUSE_TRANSMISSION".into());
        }
        if key.bind_group_data.shaded && let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.push("CROWN_SHADE".into());
        }
        if key.bind_group_data.wet && let Some(fragment) = &mut descriptor.fragment {
            fragment.shader_defs.push("TREE_WET".into());
        }
        if key.bind_group_data.windy {
            // tunables: const (binding of `TreeImpostorMaterial::wind`)
            const WIND_BINDING: u32 = 8;
            #[allow(clippy::cast_possible_truncation, reason = "3")]
            let mut defs = wind_shader_defs(MATERIAL_BIND_GROUP_INDEX as u32, WIND_BINDING).to_vec();
            defs.push("TREE_WIND".into());
            if let Some(fragment) = &mut descriptor.fragment {
                fragment.shader_defs.extend_from_slice(&defs);
            }
            descriptor.vertex.shader_defs.append(&mut defs);
        }
        if key.bind_group_data.depth_equal {
            depth_equal_main_pass(descriptor, key.mesh_key);
        }
        Ok(())
    }
}

/// The mesh of a cluster: [`CLUSTER_CARDS`] cards of four corners (UV 0, in [-1, 1]²) that know their number (UV 1, x). The
/// positions only give the bounds, the cube of ±1: a slot's matrix makes that the box its trees are in.
#[must_use]
pub(crate) fn cluster_mesh() -> Mesh {
    const CORNERS: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let (mut positions, mut corners, mut cards, mut indices) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for card in 0..CLUSTER_CARDS {
        for [x, y] in CORNERS {
            // Four opposite-most corners of the cube.
            positions.push([x, y, x * y]);
            corners.push([x, y]);
            #[allow(clippy::cast_precision_loss, reason = "below 128")]
            cards.push([card as f32, 0.0]);
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| 4 * card + i));
    }
    // Kept in the main world: the batch reads the bounds there.
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, corners)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, cards)
        .with_inserted_indices(Indices::U32(indices))
}

/// Where a species' card is, at scale 1.
#[allow(clippy::struct_field_names, reason = "metres")]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SpeciesCard {
    /// Height of the pictured sphere's centre over the foot.
    pub middle_m: f32,
    /// Its radius; 0 for a species that is not drawn.
    pub radius_m: f32,
    pub height_m: f32,
}

/// What of a near tree's material its card is lit with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SurfaceLook {
    pub roughness: f32,
    pub reflectance: f32,
    pub transmission: f32,
    pub thickness_m: f32,
}

impl SurfaceLook {
    /// A stand-in's, whose material is [`StandardMaterial`]'s own but for the roughness.
    fn plain(roughness: f32) -> Self {
        let of = StandardMaterial::default();
        Self { roughness, reflectance: of.reflectance, transmission: 0.0, thickness_m: 0.0 }
    }

    /// The mean of `of`, or none of none.
    fn mean<'a>(of: impl Iterator<Item = &'a StandardMaterial>) -> Option<Self> {
        let (mut sum, mut n) = ([0.0_f32; 4], 0.0_f32);
        for m in of {
            n += 1.0;
            for (s, v) in sum.iter_mut().zip([m.perceptual_roughness, m.reflectance, m.diffuse_transmission, m.thickness]) {
                *s += v;
            }
        }
        let [roughness, reflectance, transmission, thickness_m] = sum.map(|s| s / n);
        (n > 0.0).then_some(Self { roughness, reflectance, transmission, thickness_m })
    }

    const fn values(self) -> [f32; 4] {
        [self.roughness, self.reflectance, self.transmission, self.thickness_m]
    }
}

/// Leaf and bark of every species, from the very materials its near trees are drawn with; all alike without `mesh_light`.
fn surfaces(forest: &CanopyForest, mesh_light: bool, roughness: f32, materials: Option<&Assets<StandardMaterial>>) -> Vec<[SurfaceLook; 2]> {
    let plain = SurfaceLook::plain(roughness);
    let of = |i: usize| {
        let (Some(model), Some(materials), true) = (forest.models.get(i).and_then(Option::as_ref), materials, mesh_light) else { return [plain; 2] };
        let mean = |leaf: bool| {
            let parts = model.lods.iter().take(1).flat_map(|l| &l.parts);
            SurfaceLook::mean(parts.filter(|(_, m)| model.leaves.contains(m) == leaf).filter_map(|(_, m)| materials.get(m)))
        };
        let (leaf, bark) = (mean(true), mean(false));
        [leaf.or(bark).unwrap_or(plain), bark.or(leaf).unwrap_or(plain)]
    };
    (0..forest.species.len()).map(of).collect()
}

/// The stand-in of `species` as it is pictured: its mesh and the sphere around it.
fn stand_in_mesh(species: &CanopySpecies, shape: &StandInShape) -> (CaptureMesh, Vec3, f32) {
    let drawn = species.dims.crown_m > 0.0;
    let mesh = if drawn { stand_in(species, shape) } else { StandInMesh::default() };
    let positions: Vec<Vec3> = mesh.positions.into_iter().map(Vec3::from).collect();
    let (low, high) = positions.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.y), h.max(p.y)));
    let middle = if drawn { Vec3::Y * 0.5 * (low + high) } else { Vec3::ZERO };
    let radius = positions.iter().map(|p| p.distance(middle)).fold(0.0, f32::max);
    let model = CaptureMesh {
        positions,
        normals: mesh.normals.into_iter().map(Vec3::from).collect(),
        colors: mesh.colors.into_iter().map(Vec4::from).collect(),
        indices: mesh.indices,
        ..CaptureMesh::default()
    };
    (model, middle, radius)
}

/// `species` pictured from every direction, as the near trees draw it, and where its card goes.
pub(crate) fn capture_species(species: &CanopySpecies, shape: &StandInShape, settings: &ImpostorSettings) -> (ImpostorAtlas, SpeciesCard) {
    let (model, middle, radius) = stand_in_mesh(species, shape);
    let atlas = capture_lit(&model, middle, radius, settings, &|_, _, color| Some(color), &|_| Skin::default());
    (atlas, SpeciesCard { middle_m: middle.y, radius_m: radius, height_m: species.dims.height_m })
}

/// [`capture_species`] of a species with a model.
fn capture_model(model: &TreeModel, species: &CanopySpecies, settings: &ImpostorSettings) -> (ImpostorAtlas, SpeciesCard) {
    let (atlas, middle_m, radius_m) = model.shape.capture(settings, true);
    (atlas, SpeciesCard { middle_m, radius_m, height_m: species.dims.height_m })
}

/// The shade of a species on itself, for the same pictures.
fn shade_of(model: Option<&TreeModel>, species: &CanopySpecies, shape: &StandInShape, settings: &ImpostorSettings) -> ShadeAtlas {
    if let Some(model) = model.filter(|_| species.dims.crown_m > 0.0) {
        return model.shape.shade(settings);
    }
    let (mesh, middle, radius) = stand_in_mesh(species, shape);
    capture_shade(&mesh, middle, radius, settings, &|_, _, color| Some(color), &|_| Skin::default())
}

/// What the pictures show.
#[derive(Clone)]
struct Pictured {
    species: Vec<CanopySpecies>,
    models: Vec<Option<Arc<TreeModel>>>,
    shape: StandInShape,
    settings: ImpostorSettings,
}

/// The pictures of the forest there is, or on their way.
#[derive(Resource, Default)]
pub(crate) struct TreeImpostors {
    of: Option<Pictured>,
    tasks: Vec<Task<(ImpostorAtlas, SpeciesCard)>>,
    /// The shade of the same pictures, begun when it is first asked for.
    shades: Vec<Task<ShadeAtlas>>,
    /// There once every species is pictured; another one after a change of the species or of their look.
    pub cards: Option<TreeCards>,
}

/// What a batch of clusters is drawn with.
pub(crate) struct TreeCards {
    pub mesh: Handle<Mesh>,
    pub material: Handle<TreeImpostorMaterial>,
    pub species: Vec<SpeciesCard>,
    /// As the material has them, by species: leaf and bark.
    pub surfaces: Vec<[SurfaceLook; 2]>,
    /// The shade is in the material.
    pub shade: bool,
    /// As the material has them.
    pub params: TreeImpostorParams,
    /// Bound in the wind's place while it does not blow.
    calm: Handle<ShaderBuffer>,
}

/// Absent in an app that draws nothing.
type DrawAssets<'w> =
    (ResMut<'w, Assets<Mesh>>, ResMut<'w, Assets<Image>>, ResMut<'w, Assets<ShaderBuffer>>, ResMut<'w, Assets<TreeImpostorMaterial>>);

impl TreeCards {
    fn new(taken: Vec<(ImpostorAtlas, SpeciesCard)>, settings: &ImpostorSettings, (meshes, images, buffers, materials): &mut DrawAssets) -> Self {
        let (atlases, species): (Vec<ImpostorAtlas>, Vec<SpeciesCard>) = taken.into_iter().unzip();
        // In the last mip whose texels hold one frame only a frame is one texel; the one before keeps its shape.
        #[allow(clippy::cast_precision_loss, reason = "below 32")]
        let last_mip = settings.frame_px.ilog2().saturating_sub(1) as f32;
        let [albedo, normal_depth] = atlas_arrays(&atlases.iter().collect::<Vec<_>>(), Some(last_mip)).map(|i| images.add(i));
        let params = TreeImpostorParams {
            atlas: UVec4::new(settings.frames, u32::from(settings.mode == OctaMode::Full), settings.frame_px, 0),
            pool: UVec4::new(1 + CLUSTER_CARDS, 0, 0, 0),
            ..TreeImpostorParams::default()
        };
        let calm = buffers.add(ShaderBuffer::new(vec![[0.0_f32; 4]; sf_wind_bevy::DATA_VEC4S], RenderAssetUsages::default()));
        let material = TreeImpostorMaterial {
            params,
            // Until `TreeCards::light`.
            species: Handle::default(),
            albedo,
            normal_depth,
            // One cluster without trees, until `TreeCards::pool`.
            trees: buffers.add(ShaderBuffer::new(vec![[0_u32; 4]], RenderAssetUsages::default())),
            depth_equal: tunables::IMPOSTOR_DEPTH_EQUAL.default_value(),
            transmits: false,
            shade: None,
            shaded: false,
            wind: calm.clone(),
            windy: false,
            wet: false,
        };
        Self { mesh: meshes.add(cluster_mesh()), material: materials.add(material), species, surfaces: Vec::new(), shade: false, params, calm }
    }

    /// `surfaces` into the material, if they are not there.
    fn light(&mut self, surfaces: Vec<[SurfaceLook; 2]>, buffers: &mut Assets<ShaderBuffer>, materials: &mut Assets<TreeImpostorMaterial>) {
        if self.surfaces == surfaces {
            return;
        }
        if let Some(mut m) = materials.get_mut(&self.material) {
            // `tree_impostor_common.wesl`'s `Species`, field for field.
            let entry = |(s, [leaf, bark]): (&SpeciesCard, &[SurfaceLook; 2])| [[s.middle_m, s.radius_m, s.height_m, 0.0], leaf.values(), bark.values()];
            let entries: Vec<[[f32; 4]; 3]> = self.species.iter().zip(&surfaces).map(entry).collect();
            // A new buffer, not new contents: a bind group holds the buffer it was made with.
            m.species = buffers.add(ShaderBuffer::new(entries, RenderAssetUsages::default()));
            m.transmits = surfaces.iter().flatten().any(|s| s.transmission > 0.0);
        }
        self.surfaces = surfaces;
    }

    /// `params` and the switches into the material, if they are not there.
    fn show(&mut self, params: TreeImpostorParams, (depth_equal, crown_shade, wet): (bool, bool, bool), wind: Option<&WindBuffer>, materials: &mut Assets<TreeImpostorMaterial>) {
        let shaded = crown_shade && self.shade;
        let now = (depth_equal, shaded, wind.is_some(), wet);
        let same = materials.get(&self.material).is_some_and(|m| m.params == params && (m.depth_equal, m.shaded, m.windy, m.wet) == now);
        if !same && let Some(mut m) = materials.get_mut(&self.material) {
            m.params = params;
            (m.depth_equal, m.shaded, m.windy, m.wet) = now;
            m.wind = wind.map_or_else(|| self.calm.clone(), |w| w.0.clone());
        }
        self.params = params;
    }
}

/// See the module docs. Pictures nothing until a [`CanopyForest`] exists and `bigworld.impostor.enabled` is on. Add it after
/// `CanopyPlugin`, `NearTreesPlugin` and whoever else adds `GpuInstanceBatchPlugin`.
#[derive(Default)]
pub struct TreeImpostorsPlugin;

impl Plugin for TreeImpostorsPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<GpuInstanceBatchPlugin>() {
            app.add_plugins(GpuInstanceBatchPlugin);
        }
        if !app.is_plugin_added::<CanopyMathPlugin>() {
            app.add_plugins(CanopyMathPlugin);
        }
        if !app.is_plugin_added::<OctaShaderPlugin>() {
            app.add_plugins(OctaShaderPlugin);
        }
        load_shader_library!(app, "shaders/packed_instance.wesl");
        load_shader_library!(app, "shaders/tree_impostor_common.wesl");
        embedded_asset!(app, "shaders/tree_impostor.wesl");
        embedded_asset!(app, "shaders/tree_impostor_prepass.wesl");
        register(app);
        view::add(app);
        wind::add(app);
        app.add_plugins(MaterialPlugin::<TreeImpostorMaterial>::default())
            .init_resource::<TreeImpostorsSettings>()
            .init_resource::<NearTreesSettings>()
            .init_resource::<CanopySettings>()
            .init_resource::<TreeImpostors>()
            .init_resource::<TreeImpostorsStats>()
            .init_resource::<NearTreesReach>()
            .init_resource::<TerrainOrigin>()
            .init_resource::<SlotUploads>()
            .add_systems(
                PostUpdate,
                (update, far_trees::update).chain().after(near::update).after(TransformSystems::Propagate).after(TerrainSystems::Origin),
            )
            .add_systems(Last, far_trees::publish_counters.run_if(resource_exists::<DiagCounters>));
    }

    fn finish(&self, app: &mut App) {
        upload::finish(app);
    }
}

fn register(app: &mut App) {
    use TreeImpostorsSettings as S;
    app.register_tunables(tunables::TUNABLES);
    let _ = app.add_tunable(&tunables::IMPOSTOR_ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
    let _ = app.add_tunable(&tunables::IMPOSTOR_FRAMES).bind_resource(|s: &mut S, v| s.frames = v);
    let _ = app.add_tunable(&tunables::IMPOSTOR_FRAME_PX).bind_resource(|s: &mut S, v| s.frame_px = v);
    let _ = app.add_tunable(&tunables::IMPOSTOR_ALPHA_CUTOFF).bind_resource(|s: &mut S, v| s.alpha_cutoff = v);
    let _ = app.add_tunable(&tunables::IMPOSTOR_DEPTH_EQUAL).bind_resource(|s: &mut S, v| s.depth_equal = v);
    let _ = app.add_tunable(&tunables::IMPOSTOR_MESH_LIGHT).bind_resource(|s: &mut S, v| s.mesh_light = v);
    let _ = app.add_tunable(&tunables::IMPOSTOR_CROWN_SHADE).bind_resource(|s: &mut S, v| s.crown_shade = v);
    let _ = app.add_tunable(&tunables::IMPOSTOR_WET).bind_resource(|s: &mut S, v| s.wet = v);
    let _ = app.add_tunable(&tunables::FADE_BAND).bind_resource(|s: &mut S, v| s.fade_band = v);
    let _ = app.add_tunable(&tunables::IMPOSTOR_MAX_CLUSTERS).bind_resource(|s: &mut S, v| s.max_clusters = v);
    let _ = app.add_tunable(&tunables::IMPOSTOR_CLUSTERS_PER_FRAME).bind_resource(|s: &mut S, v| s.clusters_per_frame = v);
    let _ = app.add_tunable(&tunables::IMPOSTOR_UPDATE_M).bind_resource(|s: &mut S, v| s.update_m = v);
}

/// Where a view changes from meshes to cards to the far forest.
fn reach(view: ViewScale, crown_m: f32, near: &NearTreesSettings, canopy: &CanopySettings) -> Vec4 {
    // The two numbers the far forest takes over between.
    let (start, end) = canopy.change_over_m(crown_m, view);
    let mesh = if near.enabled { view.distance(1.0, near.switch_px) } else { 0.0 };
    Vec4::new(start, end, mesh, near.update_m)
}

/// See the module docs.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn update(
    (set, near, canopy): (Res<TreeImpostorsSettings>, Res<NearTreesSettings>, Res<CanopySettings>),
    meshes: Res<NearTreesReach>,
    forest: Option<Res<CanopyForest>>,
    cameras: Query<ViewData, With<TerrainCamera>>,
    heights: Res<MainPassHeights>,
    (assets, near_materials): (Option<DrawAssets>, Option<Res<Assets<StandardMaterial>>>),
    mut trees: ResMut<TreeImpostors>,
    (blowing, field): (Res<TreeWindSettings>, Option<Res<WindBuffer>>),
) {
    let (Some(forest), Some(mut assets)) = (forest.filter(|_| set.enabled), assets) else {
        if trees.of.is_some() {
            *trees = TreeImpostors::default();
        }
        return;
    };
    let Some(crown_m) = forest.crown_m() else { return };

    let of = (&forest.species, near.shape(), set.capture());
    if !trees.of.as_ref().is_some_and(|p| (&p.species, p.shape, p.settings) == of && models::same(&p.models, &forest.models)) {
        let of = Pictured { species: of.0.clone(), models: forest.models.clone(), shape: of.1, settings: of.2 };
        let picture = |(i, s): (usize, &CanopySpecies)| {
            let (species, shape, settings) = (*s, of.shape, of.settings);
            let model = of.models.get(i).cloned().flatten();
            AsyncComputeTaskPool::get().spawn(async move {
                match model.filter(|_| species.dims.crown_m > 0.0) {
                    Some(model) => capture_model(&model, &species, &settings),
                    None => capture_species(&species, &shape, &settings),
                }
            })
        };
        *trees = TreeImpostors { tasks: of.species.iter().enumerate().map(picture).collect(), of: Some(of), ..TreeImpostors::default() };
    }
    if !trees.tasks.is_empty() && trees.tasks.iter().all(Task::is_finished) {
        let taken = std::mem::take(&mut trees.tasks).into_iter().map(block_on).collect();
        trees.cards = Some(TreeCards::new(taken, &set.capture(), &mut assets));
    }

    let TreeImpostors { of: Some(of), shades, cards: Some(cards), .. } = &mut *trees else { return };
    if set.crown_shade && !cards.shade {
        if shades.is_empty() {
            let of = Arc::new(of.clone());
            *shades = (0..of.species.len())
                .map(|i| {
                    let of = of.clone();
                    AsyncComputeTaskPool::get().spawn(async move {
                        shade_of(of.models.get(i).and_then(Option::as_deref), &of.species[i], &of.shape, &of.settings)
                    })
                })
                .collect();
        } else if shades.iter().all(Task::is_finished) {
            let taken: Vec<ShadeAtlas> = std::mem::take(shades).into_iter().map(block_on).collect();
            // The last mip whose texels hold one frame only.
            #[allow(clippy::cast_precision_loss, reason = "below 32")]
            let last_mip = (of.settings.frame_px / sf_lod::shade::TEXEL_PX).max(1).ilog2() as f32;
            let image = assets.1.add(shade_array(&taken, last_mip));
            if let Some(mut m) = assets.3.get_mut(&cards.material) {
                m.shade = Some(image);
                cards.shade = true;
            }
        }
    }
    let changed = set.is_changed() || near.is_changed() || forest.is_changed() || near_materials.as_ref().is_some_and(DetectChanges::is_changed);
    if changed || cards.surfaces.is_empty() {
        let surfaces = surfaces(&forest, set.mesh_light, near.roughness, near_materials.as_deref());
        cards.light(surfaces, &mut assets.2, &mut assets.3);
    }
    let Some((entity, camera, Projection::Perspective(lens), _)) = cameras.iter().next() else { return };
    let Some(view) = heights.scale(entity, camera, lens) else { return };
    let field = field.filter(|_| blowing.enabled);
    let params = TreeImpostorParams {
        look: Vec4::new(cards.params.look.x, set.alpha_cutoff, f32::from(u8::from(set.mesh_light)), 0.0),
        reach: reach(view, crown_m, &near, &canopy),
        fade: Vec4::new(set.fade_band, meshes.all_within_m, 0.0, 0.0),
        wind: if field.is_some() { TreeWindLook::of(&blowing, view) } else { TreeWindLook::default() },
        ..cards.params
    };
    cards.show(params, (set.depth_equal, set.crown_shade, set.wet), field.as_deref(), &mut assets.3);
}
