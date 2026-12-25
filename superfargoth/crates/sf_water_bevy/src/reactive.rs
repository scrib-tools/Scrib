//! Water that reacts (water-river-flow.md RF-5, RF-6.3): a window of simulated disturbance over the resting water, round the point
//! the host names. The host says which bodies touch water ([`WaterBodies`], every frame); [`follow`] drops the ones at rest, decides
//! the ticks and when the window sleeps; `reactive_pass.rs` runs them (`water_reactive.wesl`); every water surface adds the
//! disturbance's slope to its normal, the sea's clipmap its height too. Presentation only: nothing here is read back.

use std::collections::HashMap;

use bevy_asset::AssetId;
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::{DVec2, DVec3, IVec4, Vec2, Vec3, Vec4};
use bevy_render::render_resource::binding_types::{sampler, storage_buffer_read_only_sized, texture_2d, texture_2d_array, texture_storage_2d, uniform_buffer};
use bevy_render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntries, Extent3d, SamplerBindingType, ShaderStages, ShaderType, StorageTextureAccess, TextureDimension, TextureFormat, TextureSampleType, TextureUsages,
};
use sf_water::Window;

use crate::foam_field::{origin_of, FoamSource, WaterFoamSources};
pub use crate::reactive_tunables::*;
use crate::water_map::{Laid, WaterCoverInput, WaterMaps};
use crate::{WaterFrame, WaterQuality};

/// Texels along a side of the drawn texture: the most a window has.
pub const REACTIVE_PX: u32 = 256; // tunables: const (format: the texture's size; the window's is a tunable)
/// Seconds of a tick.
pub(crate) const TICK_S: f64 = 1.0 / 60.0; // tunables: const (maths: the step the grid's speed limit is measured by)
/// Share of a texel a wave may cross in a tick (the scheme is stable up to 0.707).
const COURANT: f32 = 0.5; // tunables: const (maths: stability)
/// Gravity, m/s².
const G: f32 = 9.81; // tunables: const (physics)
/// Ripple lifetimes after which nothing is left to see (e^-5 of the height).
const CALM: f64 = 5.0; // tunables: const (maths)
/// Fastest fall that still splashes harder, m/s: a pressure grows with its square.
const FASTEST_FALL: f32 = 10.0; // tunables: const (maths: keeps the step bounded)

impl WaterQuality {
    /// (Texels along a side, metres of one) of the reacting window on this tier: none on Low, the same reach at half the grain on
    /// Medium.
    #[must_use]
    pub fn reactive(self, s: &WaterReactiveSettings) -> Option<(u32, f64)> {
        let across = s.across.clamp(32, REACTIVE_PX);
        let texel = f64::from(s.texel_m.max(0.02));
        match self {
            Self::Low => None,
            Self::Medium => Some((across / 2, 2.0 * texel)),
            Self::High | Self::Ultra => Some((across, texel)),
        }
    }
}

/// A body that touches water now: someone who wades or swims, a floating or sinking thing, a hull. Whoever fills [`WaterBodies`]
/// leaves out what is clear of the water or deep under its surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterBody {
    /// The same one next frame.
    pub key: u64,
    /// World place of its middle at the water's surface.
    pub at: DVec3,
    /// Its long axis on the water (XZ; zero: round).
    pub axis: Vec2,
    /// Half its length along the axis, half its width, metres.
    pub half: Vec2,
    /// How far below the surface it reaches, metres.
    pub draft: f32,
    /// World, m/s.
    pub velocity: Vec3,
}

/// What disturbs the water this frame, and where the window stays. The host fills it every frame before
/// [`crate::WaterSystems::Drive`]; the water takes the list and leaves it empty.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct WaterBodies {
    /// World place the window is kept round (the player). `None`: no window.
    pub focus: Option<DVec3>,
    pub bodies: Vec<WaterBody>,
}

/// One body as the ticks take it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pushing {
    pub body: WaterBody,
    /// Resting level of the water it is in, world Y.
    pub level: f64,
}

/// What the render world is asked for this frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReactiveFrame {
    pub window: Window,
    pub map: Laid,
    pub map_image: AssetId<Image>,
    pub origin: DVec3,
    pub ticks: u32,
    /// Another number: nothing held is kept.
    pub life: u64,
    pub pushing: Vec<Pushing>,
    pub settings: WaterReactiveSettings,
    pub drawn: AssetId<Image>,
}

/// Whether the same bodies stand in the same place: since when, as a number that stands for all of it; `kept`: long enough that the
/// picture is steady and stays without ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Same {
    since: f64,
    of: u64,
    kept: bool,
}

/// The reacting window in the main world.
#[derive(Resource, Debug, Default)]
pub struct ReactiveWater {
    pub(crate) frame: Option<ReactiveFrame>,
    /// Where the window lies and what its levels count from; `None`: calm, nothing is drawn or ticked.
    pub(crate) shown: Option<Laid>,
    /// The bodies that push the water now.
    pub pushing: Vec<Pushing>,
    /// Per body: when it last moved against the water.
    moved: HashMap<u64, f64>,
    place: u64,
    life: u64,
    last: Option<f64>,
    owed: f64,
    /// When something last pushed.
    pushed_at: f64,
    same: Option<Same>,
}

impl ReactiveWater {
    /// Nothing is ticked: calm, or a steady picture that is kept.
    #[must_use]
    pub fn asleep(&self) -> bool {
        self.shown.is_none() || self.same.is_some_and(|s| s.kept)
    }

    /// `WaterParams::reactive` and `reactive2`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    pub(crate) fn slots(&self, origin: DVec3, s: &WaterReactiveSettings) -> [Vec4; 2] {
        self.shown.map_or([Vec4::ZERO; 2], |l| {
            let low = (l.window.low() - DVec2::new(origin.x, origin.z)).as_vec2();
            let side = f64::from(REACTIVE_PX) * l.window.texel;
            [low.extend((1.0 / side) as f32).extend((l.base - origin.y) as f32), Vec4::new(l.window.size as f32 / REACTIVE_PX as f32, 1.0 + s.held_lift.clamp(0.0, 1.0), s.clear_m.max(0.1), l.window.texel as f32)]
        })
    }

    fn clear(&mut self) {
        if self.shown.take().is_some() {
            self.life += 1;
        }
        self.same = None;
        self.owed = 0.0;
    }
}

/// This frame's ticks (see [`ReactiveWater`]).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::needless_pass_by_value)] // system parameters
pub(crate) fn follow(
    (settings, quality, frame): (Res<WaterReactiveSettings>, Res<WaterQuality>, Res<WaterFrame>),
    (input, maps): (Res<WaterCoverInput>, Res<WaterMaps>),
    images: Option<Res<crate::WaterImages>>,
    mut bodies: ResMut<WaterBodies>,
    mut foam: ResMut<WaterFoamSources>,
    mut water: ResMut<ReactiveWater>,
) {
    let mut list = if bodies.bodies.is_empty() { Vec::new() } else { std::mem::take(&mut bodies.bodies) };
    let water = &mut *water;
    water.frame = None;
    let now = frame.time;
    let dt = (now - water.last.replace(now).unwrap_or(now)).max(0.0);
    if water.place != maps.place {
        water.clear();
        water.place = maps.place;
    }
    let grid = quality.reactive(&settings).filter(|_| settings.on);
    let (Some((size, texel)), Some(images), Some(cover), Some(focus), Some((map, map_image))) = (grid, images, input.cover.as_ref(), bodies.focus, maps.tier(0)) else {
        water.clear();
        water.pushing.clear();
        return;
    };
    let eye = DVec2::new(focus.x, focus.z);
    // -- Who pushes: the nearest bodies that move against their water, and for a moment after.
    let reach = 0.5 * f64::from(size) * texel;
    list.retain(|b| b.at.is_finite() && b.velocity.is_finite() && b.at.distance(focus) < reach);
    list.sort_by(|a, b| a.at.distance_squared(focus).total_cmp(&b.at.distance_squared(focus)));
    list.truncate(settings.bodies);
    water.moved.retain(|key, _| list.iter().any(|b| b.key == *key));
    water.pushing.clear();
    for body in list {
        let Some(c) = cover.at(DVec2::new(body.at.x, body.at.z)).filter(|c| c.depth > 0.0) else { continue };
        let against = (Vec2::new(body.velocity.x, body.velocity.z) - c.current).length();
        if against > settings.rest_mps || body.velocity.y.abs() > settings.rest_mps {
            water.moved.insert(body.key, now);
        }
        if water.moved.get(&body.key).is_some_and(|t| now - t <= f64::from(settings.settle_s)) {
            water.pushing.push(Pushing { body, level: c.level });
            let full = settings.foam_full_mps.max(settings.foam_start_mps + 1e-3);
            let rate = settings.foam * ((against.max(-body.velocity.y) - settings.foam_start_mps) / (full - settings.foam_start_mps)).clamp(0.0, 1.0);
            if rate > 0.0 {
                let at = DVec3::new(body.at.x, c.level, body.at.z);
                foam.0.push(FoamSource { from: at, to: at, radius_m: body.half.max_element(), rate, reach_m: 1.0, freshness: 1.0 });
            }
        }
    }
    // -- Asleep or not.
    let calm = CALM * f64::from(settings.lasts_s.max(0.05));
    if !water.pushing.is_empty() {
        water.pushed_at = now;
    } else if water.shown.is_none() || !(0.0..=calm).contains(&(now - water.pushed_at)) {
        water.clear();
        return;
    }
    let kept = water.shown.filter(|l| l.window.size == size && (l.window.texel - texel).abs() < 1e-9 && l.window.holds(eye, 0.375 * l.window.side()));
    let window = kept.map_or_else(|| Window::around(eye, texel, size), |l| l.window);
    // Bodies that stand where they stood, in a window and over a map that did not move: the picture ends up steady and is kept.
    let standing = !water.pushing.is_empty() && water.pushing.iter().all(|p| p.body.velocity.abs().max_element() <= settings.rest_mps);
    let of = {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        (window.corner, map_image).hash(&mut h);
        water.pushing.iter().for_each(|p| p.body.key.hash(&mut h));
        h.finish()
    };
    let before = water.same.filter(|s| standing && s.of == of);
    water.same = standing.then(|| before.map_or(Same { since: now, of, kept: false }, |s| Same { kept: s.kept || now - s.since > calm, ..s }));
    if water.asleep() && water.shown.is_some() {
        water.owed = 0.0;
        return;
    }
    water.owed += dt;
    let due = (water.owed / TICK_S).floor();
    let ticks = due.min(f64::from(settings.max_ticks.max(1)));
    water.owed = if due > ticks { 0.0 } else { water.owed - ticks * TICK_S };
    if ticks < 1.0 {
        return;
    }
    water.shown = Some(Laid { window, base: map.base });
    water.frame = Some(ReactiveFrame {
        window,
        map,
        map_image,
        origin: origin_of(&frame),
        ticks: ticks as u32,
        life: water.life,
        pushing: water.pushing.clone(),
        settings: *settings,
        drawn: images.reactive.id(),
    });
}

/// The texture the water's surfaces read, knowing no water yet.
pub(crate) fn drawn_image() -> Image {
    let texel: Vec<u8> = [0.0, 0.0, 0.0, crate::foam_field::UNKNOWN].iter().flat_map(|v| crate::f16_bits(*v).to_le_bytes()).collect();
    let size = Extent3d { width: REACTIVE_PX, height: REACTIVE_PX, depth_or_array_layers: 1 };
    let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC;
    crate::image(size, TextureDimension::D2, TextureFormat::Rgba16Float, usage, Some(texel.repeat((REACTIVE_PX * REACTIVE_PX) as usize)))
}

/// `water_reactive.wesl` `ReactiveTick`.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct ReactiveTick {
    pub place: Vec4,
    pub back: IVec4,
    pub cover: Vec4,
    pub water: Vec4,
    pub rim: Vec4,
    pub shown: Vec4,
}

/// `water_reactive.wesl` `Body`.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct BodyGpu {
    pub place: Vec4,
    pub shape: Vec4,
    pub speed: Vec4,
}

impl ReactiveTick {
    /// `held`: where what the state holds lies (`None`: nothing).
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_possible_wrap)]
    pub fn new(window: Window, held: Option<Window>, map: Laid, origin: DVec3, bodies: usize, s: &WaterReactiveSettings) -> Self {
        let local = |w: &Window| -> Vec2 { (w.low() - DVec2::new(origin.x, origin.z)).as_vec2() };
        let shift = held.and_then(|h| window.shift_from(&h));
        let [x, z] = shift.unwrap_or_default();
        let (texel, dt) = (window.texel as f32, TICK_S as f32);
        let fastest = COURANT * texel / dt;
        Self {
            place: local(&window).extend(texel).extend(dt),
            back: IVec4::new(x, z, i32::from(shift.is_some()), window.size as i32),
            cover: local(&map.window).extend((1.0 / map.window.side()) as f32).extend((map.base - origin.y) as f32),
            // (Friction acts on the flow, half of a wave's energy: at twice the rate the height lasts as long as asked.)
            water: Vec4::new(G, 2.0 / s.lasts_s.max(0.05), std::f32::consts::TAU / s.wave_m.max(0.05), fastest * fastest / G),
            rim: Vec4::new(s.rim_m / texel, s.smooth.clamp(0.0, 0.1), bodies as f32, fastest),
            shown: Vec4::new(s.strength.max(0.0), s.max_height_m.max(1e-3), 0.0, 0.0),
        }
    }
}

impl Pushing {
    /// As the shader reads it, `ago` seconds before now.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn gpu(&self, origin: DVec3, ago: f32, s: &WaterReactiveSettings) -> BodyGpu {
        let b = &self.body;
        let at = (b.at - origin).as_vec3() - b.velocity * ago;
        let axis = b.axis.normalize_or(Vec2::X);
        let fall = b.velocity.y.clamp(-FASTEST_FALL, FASTEST_FALL);
        let pressed = if fall.abs() > s.rest_mps { -fall * fall.abs() / (2.0 * G) * s.splash } else { 0.0 };
        BodyGpu {
            place: Vec4::new(at.x, at.z, axis.x, axis.y),
            shape: Vec4::new(b.half.x, b.half.y, b.draft.max(0.0), pressed),
            speed: Vec4::new(b.velocity.x, b.velocity.z, (self.level - origin.y) as f32, 1.0 + b.half.max_element()),
        }
    }
}

/// The bind groups of `carry`, `settle` and `show` (`water_reactive.wesl` group 0): each names only what it uses, a texture is never
/// read and written in one pass.
#[must_use]
pub fn reactive_layouts() -> [BindGroupLayoutDescriptor; 3] {
    let raw = || texture_2d(TextureSampleType::Float { filterable: false });
    let out = || texture_storage_2d(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly);
    let cover = || texture_2d_array(TextureSampleType::Float { filterable: true });
    let tick = || uniform_buffer::<ReactiveTick>(false);
    let linear = || sampler(SamplerBindingType::Filtering);
    let drawn = texture_storage_2d(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly);
    let bodies = storage_buffer_read_only_sized(false, None);
    let c = ShaderStages::COMPUTE;
    [
        BindGroupLayoutDescriptor::new("water_reactive_carry", &BindGroupLayoutEntries::with_indices(c, ((0, tick()), (1, cover()), (2, linear()), (3, bodies), (4, raw()), (6, out()), (7, out())))),
        BindGroupLayoutDescriptor::new("water_reactive_settle", &BindGroupLayoutEntries::with_indices(c, ((0, tick()), (4, raw()), (5, raw()), (6, out())))),
        BindGroupLayoutDescriptor::new("water_reactive_show", &BindGroupLayoutEntries::with_indices(c, ((0, tick()), (1, cover()), (2, linear()), (4, raw()), (8, drawn)))),
    ]
}
