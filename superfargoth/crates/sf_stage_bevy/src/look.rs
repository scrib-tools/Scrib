//! What the stage's node shows: the body's picture averaged down, over a soft glow.

use bevy_asset::{Asset, AssetPath, Handle, embedded_path};
use bevy_image::Image;
use bevy_math::Vec4;
use bevy_reflect::TypePath;
use bevy_render::render_resource::{AsBindGroup, ShaderType};
use bevy_shader::ShaderRef;
use bevy_ui_render::ui_material::UiMaterial;

/// The material of a [`StageView`](crate::StageView)'s node. The stage writes it.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
pub struct StageMaterial {
    #[uniform(0)]
    pub(crate) look: Look,
    /// Premultiplied with its coverage: a body over clear black.
    #[texture(1)]
    #[sampler(2)]
    pub(crate) picture: Option<Handle<Image>>,
}

/// `stage_picture.wesl` `Look`; field order is the layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct Look {
    /// (a quarter of a screen pixel in the picture's uv, x and y; how far it has come in; where the right edge starts to
    /// fade, 1 = it does not).
    pub picture: Vec4,
    /// (the glow's middle in the node's uv; 1 / its reach in the node's uv).
    pub glow_at: Vec4,
    /// (the glow's linear colour, its strength).
    pub glow: Vec4,
}

impl UiMaterial for StageMaterial {
    fn fragment_shader() -> ShaderRef {
        AssetPath::from_path_buf(embedded_path!("shaders/stage_picture.wesl")).with_source("embedded").into()
    }
}
