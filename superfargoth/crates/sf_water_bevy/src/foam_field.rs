//! The foam field's Rust side (water-river-flow.md RF-4, FO-2): what one tick of `water_foam_field.wesl` is given. A tier is a
//! [`Window`] that follows the camera; its texture holds all foam, the fresh part of it, the water's level and its depth.
//!
//! Not in the game yet: the pass, the settings and the material's read come with the next step of FO-2 (RF-4 "left").

use bevy_math::{DVec2, DVec3, IVec4, Vec2, Vec4};
use bevy_render::render_resource::binding_types::{sampler, storage_buffer_read_only_sized, texture_2d, texture_2d_array, texture_storage_2d_array, uniform_buffer};
use bevy_render::render_resource::{BindGroupLayoutDescriptor, BindGroupLayoutEntries, SamplerBindingType, ShaderStages, ShaderType, StorageTextureAccess, TextureFormat, TextureSampleType};
use sf_water::{CoverMap, Window};

use crate::WaterParams;

/// A thing that makes foam on the water: a disc (`from` = `to`) or a band along a segment (a fall's foot, a wake).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoamSource {
    /// World places on the water; their height says which water, where waters lie over each other.
    pub from: DVec3,
    pub to: DVec3,
    pub radius_m: f32,
    /// Births per second: 1 covers 63 % of the water in a second.
    pub rate: f32,
    /// How far from the water's level it still counts, metres.
    pub reach_m: f32,
}

/// [`FoamSource`] as the shader reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct FoamSourceGpu {
    pub ends: Vec4,
    pub shape: Vec4,
}

impl FoamSource {
    /// Under the floating origin at world `origin`.
    #[must_use]
    pub fn gpu(&self, origin: DVec3) -> FoamSourceGpu {
        let (a, b) = ((self.from - origin).as_vec3(), (self.to - origin).as_vec3());
        FoamSourceGpu { ends: Vec4::new(a.x, a.z, b.x, b.z), shape: Vec4::new(self.radius_m, self.rate, f32::midpoint(a.y, b.y), self.reach_m) }
    }
}

/// Births and losses per second, and what they are measured by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoamRates {
    /// Seconds until 63 % of all foam, and of its fresh part, is gone.
    pub settled_s: f32,
    pub fresh_s: f32,
    /// Births per second of a full crest, a full breaker, full turbulence.
    pub crests: f32,
    pub shore: f32,
    pub agitation: f32,
    /// Turbulence (`sf_water::CoverSample::agitation`) foam starts at, and is full from, m/s.
    pub agitation_start: f32,
    pub agitation_full: f32,
    /// Depth of the sheet that foams at a beach's moving edge, metres.
    pub wash_m: f32,
}

/// `water_foam_field.wesl` `FoamTick`.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct FoamTick {
    pub place: Vec4,
    pub back: IVec4,
    pub rates: Vec4,
    pub rates2: Vec4,
    pub cover: Vec4,
    pub coarse: Vec4,
    pub base: Vec4,
}

/// What a tick stands on besides its rates.
#[derive(Clone, Copy, Debug)]
pub struct TickPlace<'a> {
    /// World position of the floating origin.
    pub origin: DVec3,
    /// 0 = near, 1 = far.
    pub tier: u8,
    pub window: Window,
    /// The windows the near and the far tier's textures hold now (`None`: nothing, or not to be kept).
    pub held: [Option<Window>; 2],
    pub map: &'a CoverMap,
    /// The sea is drawn and its waves are this frame's.
    pub sea: bool,
    pub sources: u32,
}

impl FoamTick {
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    pub fn new(at: &TickPlace, dt: f32, r: &FoamRates) -> Self {
        let local = |w: &Window| -> Vec2 { (w.low() - DVec2::new(at.origin.x, at.origin.z)).as_vec2() };
        let side = |w: &Window| (1.0 / w.side()) as f32;
        let shift = at.held[usize::from(at.tier.min(1))].and_then(|old| at.window.shift_from(&old));
        let [x, z] = shift.unwrap_or_default();
        let coarse = at.held[1].filter(|_| at.tier == 0);
        Self {
            place: local(&at.window).extend(at.window.texel as f32).extend(dt),
            back: IVec4::new(x, z, i32::from(shift.is_some()), i32::from(at.tier)),
            rates: Vec4::new(1.0 / r.settled_s.max(1e-2), 1.0 / r.fresh_s.max(1e-2), r.crests, r.shore),
            rates2: Vec4::new(r.agitation, r.agitation_start, r.agitation_full, r.wash_m),
            cover: local(&at.map.window).extend(side(&at.map.window)).extend(f32::from(u8::from(at.sea))),
            coarse: coarse.map_or(Vec4::ZERO, |w| local(&w).extend(side(&w)).extend(1.0)),
            base: Vec4::new((at.map.base - at.origin.y) as f32, at.sources as f32, 0.0, 0.0),
        }
    }
}

/// The tick's bind group (`water_foam_field.wesl` group 0).
#[must_use]
pub fn foam_tick_layout() -> BindGroupLayoutDescriptor {
    let filtered = TextureSampleType::Float { filterable: true };
    BindGroupLayoutDescriptor::new(
        "water_foam_tick",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<FoamTick>(false),
                uniform_buffer::<WaterParams>(false),
                texture_2d_array(filtered),
                texture_storage_2d_array(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly),
                texture_2d_array(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d_array(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d(filtered),
                texture_2d(filtered),
                storage_buffer_read_only_sized(false, None),
            ),
        ),
    )
}
