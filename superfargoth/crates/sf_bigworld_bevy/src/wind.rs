//! The wind in the trees (big-world-rendering.md "Wind"): `bigworld.wind.*`, the near trees' material while it blows
//! ([`WindyTreeMaterial`]) and what a mesh knows of it per vertex ([`ATTRIBUTE_TREE_WIND`]). The field is the shared one of
//! `sf_wind_bevy`; the rule is `shaders/tree_wind.wesl`, the same for meshes and cards. Off, the near trees keep their plain
//! `StandardMaterial`s.

use bevy_app::{App, Plugin};
use bevy_asset::{Asset, AssetServer, Handle, embedded_asset};
use bevy_ecs::prelude::Resource;
use bevy_math::Vec4;
use bevy_mesh::{Mesh, MeshVertexAttribute, MeshVertexBufferLayoutRef, VertexAttributeValues, VertexFormat};
use bevy_pbr::{
    ExtendedMaterial, MATERIAL_BIND_GROUP_INDEX, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MaterialPlugin, StandardMaterial,
};
use bevy_reflect::TypePath;
use bevy_render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy_render::storage::ShaderBuffer;
use bevy_shader::{ShaderRef, load_shader_library};
use sf_bigworld::{TreeFrame, ViewScale, tunables, wind_paint};
use sf_tunables_bevy::TunablesAppExt;
use sf_wind_bevy::{WindShadersPlugin, wind_shader_defs};

const SHADER: &str = "embedded://sf_bigworld_bevy/shaders/near_tree.wesl";
const PREPASS_SHADER: &str = "embedded://sf_bigworld_bevy/shaders/near_tree_prepass.wesl";

/// Material binding of [`TreeWind::wind`].
const WIND_BINDING: u32 = 101;

/// Where the vertex stages read [`ATTRIBUTE_TREE_WIND`], past all of Bevy's.
// tunables: const (layout: `near_tree.wesl`)
const PAINT_LOCATION: u32 = 10;

/// [`wind_paint`] of a tree's mesh. Without it only the trunk's sway moves the mesh.
pub const ATTRIBUTE_TREE_WIND: MeshVertexAttribute = MeshVertexAttribute::new("Vertex_TreeWind", 0x7472_6565_7769_6e64, VertexFormat::Unorm16x4);

/// `positions` and `indices` are those of `mesh`, before it was compressed.
pub(crate) fn paint(mesh: &mut Mesh, positions: &[[f32; 3]], indices: &[u32], frame: TreeFrame, leaves: bool) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "shares of 1 in 16 bits")]
    let packed = wind_paint(positions, indices, frame, leaves).into_iter().map(|p| p.map(|v| (v * 65_535.0).round() as u16)).collect();
    mesh.insert_attribute(ATTRIBUTE_TREE_WIND, VertexAttributeValues::Unorm16x4(packed));
}

/// `bigworld.wind.*`, for near trees and cards.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct TreeWindSettings {
    pub enabled: bool,
    pub lean: f32,
    pub sway: f32,
    pub sway_hz: f32,
    pub branch: f32,
    pub branch_hz: f32,
    pub leaf: f32,
    pub leaf_hz: f32,
    pub full_mps: f32,
    pub min_px: f32,
    /// `bigworld.fade_band`.
    pub fade_band: f32,
}

impl Default for TreeWindSettings {
    fn default() -> Self {
        Self {
            enabled: tunables::WIND_ENABLED.default_value(),
            lean: tunables::WIND_LEAN.default_value(),
            sway: tunables::WIND_SWAY.default_value(),
            sway_hz: tunables::WIND_SWAY_HZ.default_value(),
            branch: tunables::WIND_BRANCH.default_value(),
            branch_hz: tunables::WIND_BRANCH_HZ.default_value(),
            leaf: tunables::WIND_LEAF.default_value(),
            leaf_hz: tunables::WIND_LEAF_HZ.default_value(),
            full_mps: tunables::WIND_FULL_MPS.default_value(),
            min_px: tunables::WIND_MIN_PX.default_value(),
            fade_band: tunables::FADE_BAND.default_value(),
        }
    }
}

/// `tree_wind.wesl`'s `TreeWindLook`, field for field.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct TreeWindLook {
    /// Lean per m/s, swing of it, Hz along the wind, Hz across it.
    pub trunk: Vec4,
    /// A branch's swing per m/s and Hz, a leaf card's per m/s and Hz.
    pub fine: Vec4,
    /// Most m/s, metres per metre of height at which a tree stands still, share of them over which it comes to rest, unused.
    pub limit: Vec4,
}

impl TreeWindLook {
    pub(crate) fn of(set: &TreeWindSettings, view: ViewScale) -> Self {
        // tunables: const (the swing across the wind never falls in step with the one along it)
        const ACROSS: f32 = 0.63;
        // `globals.time` starts again after an hour: whole cycles an hour, or everything would jump then.
        let hz = |hz: f32| (hz * 3600.0).round() / 3600.0;
        // Without a limit the distance is endless, and the shader's sums with it would be no numbers.
        // tunables: const (farther than any tree is drawn, metres per metre of height)
        let still = view.distance(1.0, set.min_px).min(1e6);
        Self {
            trunk: Vec4::new(set.lean, set.sway, hz(set.sway_hz), hz(ACROSS * set.sway_hz)),
            fine: Vec4::new(set.branch, hz(set.branch_hz), set.leaf, hz(set.leaf_hz)),
            limit: Vec4::new(set.full_mps, still, set.fade_band, 0.0),
        }
    }
}

/// `near_tree_common.wesl`'s `TreeWindParams`, field for field.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct TreeWindParams {
    pub look: TreeWindLook,
    /// At the model's own size: metres its foot is under its origin, its height, unused.
    pub tree: Vec4,
}

impl TreeWindParams {
    pub(crate) const fn new(look: TreeWindLook, frame: TreeFrame) -> Self {
        Self { look, tree: Vec4::new(frame.lift_m, frame.height_m, 0.0, 0.0) }
    }
}

/// What the wind adds to a near tree's material.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct TreeWind {
    #[uniform(100)]
    pub params: TreeWindParams,
    /// `sf_wind_bevy::WindBuffer`.
    #[storage(101, read_only)]
    pub wind: Handle<ShaderBuffer>,
}

/// A near tree's material while the wind moves it. Not bindless: a forest has a handful.
pub type WindyTreeMaterial = ExtendedMaterial<StandardMaterial, TreeWind>;

impl MaterialExtension for TreeWind {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }
    fn deferred_vertex_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }
    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        #[allow(clippy::cast_possible_truncation, reason = "3")]
        descriptor.vertex.shader_defs.extend(wind_shader_defs(MATERIAL_BIND_GROUP_INDEX as u32, WIND_BINDING));
        if layout.0.contains(ATTRIBUTE_TREE_WIND) {
            let paint = layout.0.get_layout(&[ATTRIBUTE_TREE_WIND.at_shader_location(PAINT_LOCATION)])?;
            if let Some(buffer) = descriptor.vertex.buffers.first_mut() {
                buffer.attributes.extend(paint.attributes);
                descriptor.vertex.shader_defs.push("TREE_WIND_PAINT".into());
            }
        }
        Ok(())
    }
}

/// The settings, the shaders and the material, for whichever of the tree plugins comes first.
pub(crate) struct TreeWindPlugin;

pub(crate) fn add(app: &mut App) {
    if !app.is_plugin_added::<TreeWindPlugin>() {
        app.add_plugins(TreeWindPlugin);
    }
}

impl Plugin for TreeWindPlugin {
    fn build(&self, app: &mut App) {
        use TreeWindSettings as S;
        app.init_resource::<S>().register_tunables(tunables::TUNABLES);
        let _ = app.add_tunable(&tunables::WIND_ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
        let _ = app.add_tunable(&tunables::WIND_LEAN).bind_resource(|s: &mut S, v| s.lean = v);
        let _ = app.add_tunable(&tunables::WIND_SWAY).bind_resource(|s: &mut S, v| s.sway = v);
        let _ = app.add_tunable(&tunables::WIND_SWAY_HZ).bind_resource(|s: &mut S, v| s.sway_hz = v);
        let _ = app.add_tunable(&tunables::WIND_BRANCH).bind_resource(|s: &mut S, v| s.branch = v);
        let _ = app.add_tunable(&tunables::WIND_BRANCH_HZ).bind_resource(|s: &mut S, v| s.branch_hz = v);
        let _ = app.add_tunable(&tunables::WIND_LEAF).bind_resource(|s: &mut S, v| s.leaf = v);
        let _ = app.add_tunable(&tunables::WIND_LEAF_HZ).bind_resource(|s: &mut S, v| s.leaf_hz = v);
        let _ = app.add_tunable(&tunables::WIND_FULL_MPS).bind_resource(|s: &mut S, v| s.full_mps = v);
        let _ = app.add_tunable(&tunables::WIND_MIN_PX).bind_resource(|s: &mut S, v| s.min_px = v);
        let _ = app.add_tunable(&tunables::FADE_BAND).bind_resource(|s: &mut S, v| s.fade_band = v);
        if !app.world().contains_resource::<AssetServer>() {
            return;
        }
        if !app.is_plugin_added::<WindShadersPlugin>() {
            app.add_plugins(WindShadersPlugin);
        }
        load_shader_library!(app, "shaders/tree_wind.wesl");
        load_shader_library!(app, "shaders/near_tree_common.wesl");
        embedded_asset!(app, "shaders/near_tree.wesl");
        embedded_asset!(app, "shaders/near_tree_prepass.wesl");
        app.add_plugins(MaterialPlugin::<WindyTreeMaterial>::default());
    }
}
