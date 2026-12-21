//! The foam field (water-river-flow.md RF-4, FO-2): foam carried by the water under it. Two tiers, each a [`Window`] that follows
//! the camera; a layer of one texture holds all foam, the fresh part of it, the water's level and its depth. The water under a tier
//! is a map of [`crate::water_map`]; [`follow`] decides the ticks in the main world, `foam_field_pass.rs` runs them
//! (`water_foam_field.wesl`), the water material reads the texture through `WaterParams::foam_field`. Outside the tiers, where a
//! tier knows no water, and with the switch off, the material keeps the amount it makes in place.

use bevy_asset::AssetId;
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_math::{DVec2, DVec3, IVec4, Vec2, Vec4};
use bevy_render::render_resource::binding_types::{sampler, storage_buffer_read_only_sized, texture_2d, texture_2d_array, texture_storage_2d_array, uniform_buffer};
use bevy_render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntries, Extent3d, SamplerBindingType, ShaderStages, ShaderType, StorageTextureAccess, TextureDimension, TextureFormat, TextureSampleType, TextureUsages,
};
use bevy_transform::components::GlobalTransform;
use sf_tunables::{def, Def, Group, Source, Unit};
use sf_water::Window;

use crate::foam::WaterFoamSettings;
use crate::water_map::{Laid, WaterMaps, WATER_MAP_REFRESH_S};
use crate::{WaterCamera, WaterFrame, WaterGate, WaterParams};

/// Texels along a side of each tier.
pub const FIELD_PX: u32 = 512; // tunables: const (format: the texture's size; its reach is the texel's, a tunable)

/// Most extra sources a tick reads: past it the nearest to the camera stay.
pub const MAX_SOURCES: usize = 64; // tunables: const (capacity)

/// Depth written where no water is known: nothing is kept from there and the material does not read it.
pub(crate) const UNKNOWN: f32 = -1000.0; // tunables: const (format: the stand-in of `water_foam_field.wesl`)

/// `water.foam.field`: the carried foam, or the amounts made in place.
pub const WATER_FOAM_FIELD: Def<bool> = def!(bool "water.foam.field" = true)
    .help("Foam carried by the water: born where it breaks and churns, drifts with the current, dies; off = foam made in place")
    .source(Source::Industry("Crest (MIT) foam simulation; water-river-flow.md RF-4"))
    .group(Group::Water);

/// `water.foam.texel_m`: grain of the near tier (512 across).
pub const WATER_FOAM_TEXEL_M: Def<f32> = def!(float "water.foam.texel_m" = 0.25)
    .range(0.1, 1.0)
    .unit(Unit::Meters)
    .help("Carried foam: grain of the fine grid round the camera; it reaches 256 times as far (0.25 = 64 m)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.far_texel_m`: grain of the far tier (512 across).
pub const WATER_FOAM_FAR_TEXEL_M: Def<f32> = def!(float "water.foam.far_texel_m" = 2.0)
    .range(0.5, 8.0)
    .unit(Unit::Meters)
    .help("Carried foam: grain of the coarse grid round the fine one; it reaches 256 times as far (2 = 512 m)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.far_every_s`: the far tier's period.
pub const WATER_FOAM_FAR_EVERY_S: Def<f32> = def!(float "water.foam.far_every_s" = 0.06)
    .range(0.0, 0.5)
    .unit(Unit::Seconds)
    .help("Carried foam: how often the coarse grid moves on (0 = every frame)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.settled_s`: how long foam lasts.
pub const WATER_FOAM_SETTLED_S: Def<f32> = def!(float "water.foam.settled_s" = 4.0)
    .range(0.2, 60.0)
    .unit(Unit::Seconds)
    .help("Carried foam: seconds until about two thirds of it are gone (longer = longer trails down the river)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.fresh_s`: how long it stays fresh.
pub const WATER_FOAM_FRESH_S: Def<f32> = def!(float "water.foam.fresh_s" = 0.8)
    .range(0.05, 20.0)
    .unit(Unit::Seconds)
    .help("Carried foam: seconds until it looks old (thin, blurred, tinted by the water)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.crests`: births at the sea's folding crests.
pub const WATER_FOAM_CRESTS: Def<f32> = def!(float "water.foam.crests" = 0.0)
    .range(0.0, 10.0)
    .unit(Unit::None)
    .help("Carried foam: how fast the sea's breaking crests make it (per second); 0: whitecaps are drawn by water.whitecaps alone")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.shore`: births at breakers and the beach's edge.
pub const WATER_FOAM_SHORE: Def<f32> = def!(float "water.foam.shore" = 1.5)
    .range(0.0, 10.0)
    .unit(Unit::None)
    .help("Carried foam: how fast breakers and the water running up a beach make it (per second)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.churn`: births where the water is turbulent.
pub const WATER_FOAM_CHURN: Def<f32> = def!(float "water.foam.churn" = 2.0)
    .range(0.0, 20.0)
    .unit(Unit::None)
    .help("Carried foam: how fast churning water makes it, at steps, falls, narrows and rocks (per second)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.churn_start_mps`: turbulence foam starts at.
pub const WATER_FOAM_CHURN_START_MPS: Def<f32> = def!(float "water.foam.churn_start_mps" = 0.7)
    .range(0.0, 5.0)
    .unit(Unit::None)
    .help("Carried foam: how hard water must churn before it foams, m/s (lower = quieter rivers foam too)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.churn_full_mps`: turbulence of full births.
pub const WATER_FOAM_CHURN_FULL_MPS: Def<f32> = def!(float "water.foam.churn_full_mps" = 1.8)
    .range(0.0, 10.0)
    .unit(Unit::None)
    .help("Carried foam: churning that makes it at the full rate, m/s")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.wash_m`: the sheet that foams at a beach's edge.
pub const WATER_FOAM_WASH_M: Def<f32> = def!(float "water.foam.wash_m" = 0.15)
    .range(0.0, 2.0)
    .unit(Unit::Meters)
    .help("Carried foam: depth of the thin water that foams as it runs up a beach")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.contact`: foam against things that stand in moving water.
pub const WATER_FOAM_CONTACT: Def<f32> = def!(float "water.foam.contact" = 0.7)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Foam against rocks, posts and walls that stand in the water (0 = none)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.contact_full_mps`: the current that gives all of it.
pub const WATER_FOAM_CONTACT_FULL_MPS: Def<f32> = def!(float "water.foam.contact_full_mps" = 1.5)
    .range(0.1, 10.0)
    .unit(Unit::None)
    .help("Current at which things standing in it have their full foam, m/s")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.contact_still`: the share of it that still water has.
pub const WATER_FOAM_CONTACT_STILL: Def<f32> = def!(float "water.foam.contact_still" = 0.35)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Foam against things in still water, as a share of what a strong current or swell gives (0 = only moving water foams)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.contact_rate`: births against things.
pub const WATER_FOAM_CONTACT_RATE: Def<f32> = def!(float "water.foam.contact_rate" = 4.0)
    .range(0.0, 30.0)
    .unit(Unit::None)
    .help("Carried foam: how fast water makes it against things that stand in it (per second; higher = a thicker trail behind them)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.contact_cover`: the most foam a thing makes round itself.
pub const WATER_FOAM_CONTACT_COVER: Def<f32> = def!(float "water.foam.contact_cover" = 0.45)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Foam against things and bodies: the share of the water it covers at most (low = torn into holes and threads, 1 = a solid white line)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.foam.contact_slope`: steeper ground is a thing, not a beach.
pub const WATER_FOAM_CONTACT_SLOPE: Def<f32> = def!(float "water.foam.contact_slope" = 1.0)
    .range(0.1, 10.0)
    .unit(Unit::Ratio)
    .help("Ground that goes through the waterline steeper than this foams like a wall, metres up per metre (1 = 45 degrees; gentler ground is a beach)")
    .source(Source::Guess)
    .group(Group::Water);

/// The field's settings (bound from [`crate::TUNABLES`] by the host; live both ways).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct FoamFieldSettings {
    pub on: bool,
    /// Near, far.
    pub texel_m: [f32; 2],
    pub far_every_s: f32,
    /// [`WATER_MAP_REFRESH_S`].
    pub map_refresh_s: f32,
    pub rates: FoamRates,
    /// [`WATER_FOAM_CONTACT_SLOPE`].
    pub contact_slope: f32,
}

impl Default for FoamFieldSettings {
    fn default() -> Self {
        Self {
            on: WATER_FOAM_FIELD.default_value(),
            texel_m: [WATER_FOAM_TEXEL_M.default_value(), WATER_FOAM_FAR_TEXEL_M.default_value()],
            far_every_s: WATER_FOAM_FAR_EVERY_S.default_value(),
            map_refresh_s: WATER_MAP_REFRESH_S.default_value(),
            rates: FoamRates::default(),
            contact_slope: WATER_FOAM_CONTACT_SLOPE.default_value(),
        }
    }
}

/// Foam made this frame besides what the water makes itself: whoever makes it (a wake, a fall's foot) pushes it here every frame,
/// before [`crate::WaterSystems::Drive`]; the field takes the list and leaves it empty.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct WaterFoamSources(pub Vec<FoamSource>);

/// One tier's tick this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TierTick {
    pub window: Window,
    pub map: Laid,
    pub map_image: AssetId<Image>,
    pub dt: f32,
}

/// What the render world is asked for this frame.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FieldFrame {
    /// Near, far.
    pub tiers: [Option<TierTick>; 2],
    pub rates: FoamRates,
    pub sources: Vec<FoamSource>,
    /// World position of the floating origin.
    pub origin: DVec3,
    /// Seconds.
    pub time: f64,
    /// [`WaterMaps::place`]: foam of another place is not kept.
    pub place: u64,
    /// The texture both tiers are kept in.
    pub held: AssetId<Image>,
    /// The sea is drawn (set by `drive`).
    pub sea: bool,
}

/// The field in the main world: what each tier's layer holds, and this frame's ticks.
#[derive(Resource, Debug, Default)]
pub(crate) struct FoamField {
    pub frame: Option<FieldFrame>,
    /// Per tier: its window, and what its levels count from.
    pub shown: [Option<Laid>; 2],
    place: u64,
    last: Option<f64>,
    far_dt: f64,
}

impl FoamField {
    /// `WaterParams::foam_field` to `foam_field4`.
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn slots(&self, origin: DVec3, s: &FoamFieldSettings) -> [Vec4; 4] {
        // (The line against things made in place has the same most, where nothing is carried.)
        let contact = Vec4::new(s.rates.contact_still.clamp(0.0, 1.0), s.rates.contact_cover.clamp(0.0, 1.0), 0.0, 0.0);
        if self.shown.iter().all(Option::is_none) {
            return [Vec4::ZERO, Vec4::ZERO, Vec4::ZERO, contact];
        }
        let tier = |k: usize| {
            self.shown[k].map_or(Vec4::ZERO, |l| {
                let low = (l.window.low() - DVec2::new(origin.x, origin.z)).as_vec2();
                low.extend((1.0 / l.window.side()) as f32).extend((l.base - origin.y) as f32)
            })
        };
        let on = |k: usize| f32::from(u8::from(self.shown[k].is_some()));
        [tier(0), tier(1), Vec4::new(on(0), on(1), s.rates.contact.clamp(0.0, 1.0), 1.0 / s.rates.contact_full_mps.max(1e-2)), contact]
    }
}

/// World position of the floating origin.
pub(crate) fn origin_of(frame: &WaterFrame) -> DVec3 {
    frame.origin_cell.as_dvec3() * f64::from(sf_coords::GRID_CELL)
}

/// Longest step of a tick: past it (a hitch, a closed gate) foam moves less than the water did.
const LONGEST_S: f64 = 0.2; // tunables: const (maths: the step the trace back stays sound for, as the FFT's)

/// This frame's ticks: the windows round the camera over the water maps, the sources, and what the material will read. No camera
/// that can see water: no tick (the list of sources is emptied all the same).
#[allow(clippy::cast_possible_truncation, clippy::type_complexity, clippy::needless_pass_by_value)] // system parameters
pub(crate) fn follow(
    (settings, look, frame): (Res<FoamFieldSettings>, Res<WaterFoamSettings>, Res<WaterFrame>),
    maps: Res<WaterMaps>,
    images: Option<Res<crate::WaterImages>>,
    cameras: Query<(&GlobalTransform, Option<&WaterGate>), With<WaterCamera>>,
    drawn: Option<Res<crate::render::WaterRender>>,
    mut sources: ResMut<WaterFoamSources>,
    mut field: ResMut<FoamField>,
) {
    let mut list = if sources.0.is_empty() { Vec::new() } else { std::mem::take(&mut sources.0) };
    let field = &mut *field;
    field.frame = None;
    let on = settings.on && look.look;
    if !on || field.place != maps.place {
        field.shown = [None; 2];
        field.last = None;
        field.place = maps.place;
    }
    let (Some(images), true) = (images, on) else { return };
    let Some((camera, _)) = cameras.iter().next() else { return };
    // (Last frame's: where no pass ran the windows must not move on without their texture.)
    if drawn.is_some_and(|d| !d.active) || !cameras.iter().any(|(_, g)| g.is_none_or(WaterGate::in_frustum)) {
        return;
    }
    let origin = origin_of(&frame);
    let eye = camera.translation().as_dvec3() + origin;
    let dt = (frame.time - field.last.replace(frame.time).unwrap_or(frame.time)).clamp(0.0, LONGEST_S);
    field.far_dt = (field.far_dt + dt).min(LONGEST_S);
    let mut tiers = [None; 2];
    for (k, slot) in tiers.iter_mut().enumerate() {
        let Some((map, map_image)) = maps.tier(k) else { continue };
        let far = k == 1;
        if far && field.shown[1].is_some() && field.far_dt < f64::from(settings.far_every_s) {
            continue;
        }
        let window = Window::around(DVec2::new(eye.x, eye.z), f64::from(settings.texel_m[k].max(0.05)), FIELD_PX);
        let step = if far { std::mem::take(&mut field.far_dt) } else { dt };
        *slot = Some(TierTick { window, map, map_image, dt: step as f32 });
        field.shown[k] = Some(Laid { window, base: map.base });
    }
    if tiers.iter().all(Option::is_none) {
        return;
    }
    if list.len() > MAX_SOURCES {
        list.sort_by(|a, b| a.from.distance_squared(eye).total_cmp(&b.from.distance_squared(eye)));
        list.truncate(MAX_SOURCES);
    }
    field.frame = Some(FieldFrame { tiers, rates: settings.rates, sources: list, origin, time: frame.time, place: maps.place, held: images.foam_field.id(), sea: false });
}

/// The texture both tiers are kept in, holding no water yet.
pub(crate) fn field_image() -> Image {
    let texel: Vec<u8> = [0.0, 0.0, 0.0, UNKNOWN].iter().flat_map(|v| crate::f16_bits(*v).to_le_bytes()).collect();
    let data = texel.repeat((FIELD_PX * FIELD_PX * 2) as usize);
    let size = Extent3d { width: FIELD_PX, height: FIELD_PX, depth_or_array_layers: 2 };
    crate::image(size, TextureDimension::D2, TextureFormat::Rgba16Float, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC, Some(data))
}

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
    /// Share of it that is fresh (1 = white water, 0 = foam already old).
    pub freshness: f32,
}

/// [`FoamSource`] as the shader reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct FoamSourceGpu {
    pub ends: Vec4,
    pub shape: Vec4,
    pub age: Vec4,
}

impl FoamSource {
    /// Under the floating origin at world `origin`.
    #[must_use]
    pub fn gpu(&self, origin: DVec3) -> FoamSourceGpu {
        let (a, b) = ((self.from - origin).as_vec3(), (self.to - origin).as_vec3());
        FoamSourceGpu { ends: Vec4::new(a.x, a.z, b.x, b.z), shape: Vec4::new(self.radius_m, self.rate, f32::midpoint(a.y, b.y), self.reach_m), age: Vec4::new(self.freshness.clamp(0.0, 1.0), 0.0, 0.0, 0.0) }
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
    /// Foam against things that stand in the water: how much of it at all (0 to 1), its births per second, the share of it still
    /// water has, and the current that gives all of it, m/s.
    pub contact: f32,
    pub contact_rate: f32,
    pub contact_still: f32,
    pub contact_full_mps: f32,
    /// The most foam it comes to, 0 to 1: thin foam is torn, never a solid line.
    pub contact_cover: f32,
}

impl Default for FoamRates {
    fn default() -> Self {
        Self {
            settled_s: WATER_FOAM_SETTLED_S.default_value(),
            fresh_s: WATER_FOAM_FRESH_S.default_value(),
            crests: WATER_FOAM_CRESTS.default_value(),
            shore: WATER_FOAM_SHORE.default_value(),
            agitation: WATER_FOAM_CHURN.default_value(),
            agitation_start: WATER_FOAM_CHURN_START_MPS.default_value(),
            agitation_full: WATER_FOAM_CHURN_FULL_MPS.default_value(),
            wash_m: WATER_FOAM_WASH_M.default_value(),
            contact: WATER_FOAM_CONTACT.default_value(),
            contact_rate: WATER_FOAM_CONTACT_RATE.default_value(),
            contact_still: WATER_FOAM_CONTACT_STILL.default_value(),
            contact_full_mps: WATER_FOAM_CONTACT_FULL_MPS.default_value(),
            contact_cover: WATER_FOAM_CONTACT_COVER.default_value(),
        }
    }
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
    pub coarse_base: Vec4,
}

/// What a tick stands on besides its rates.
#[derive(Clone, Copy, Debug)]
pub struct TickPlace {
    /// World position of the floating origin.
    pub origin: DVec3,
    /// 0 = near, 1 = far.
    pub tier: u8,
    pub window: Window,
    /// What the near and the far tier's layers hold now (`None`: nothing, or not to be kept).
    pub held: [Option<Laid>; 2],
    /// The map of the water under it.
    pub map: Laid,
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
        let old = at.held[usize::from(at.tier.min(1))];
        let shift = old.and_then(|old| at.window.shift_from(&old.window));
        let [x, z] = shift.unwrap_or_default();
        let coarse = at.held[1].filter(|_| at.tier == 0);
        Self {
            place: local(&at.window).extend(at.window.texel as f32).extend(dt),
            back: IVec4::new(x, z, i32::from(shift.is_some()), i32::from(at.tier)),
            rates: Vec4::new(1.0 / r.settled_s.max(1e-2), 1.0 / r.fresh_s.max(1e-2), r.crests, r.shore),
            rates2: Vec4::new(r.agitation, r.agitation_start, r.agitation_full, r.wash_m),
            cover: local(&at.map.window).extend(side(&at.map.window)).extend(f32::from(u8::from(at.sea))),
            coarse: coarse.map_or(Vec4::ZERO, |l| local(&l.window).extend(side(&l.window)).extend(1.0)),
            base: Vec4::new((at.map.base - at.origin.y) as f32, at.sources as f32, old.map_or(0.0, |o| (o.base - at.map.base) as f32), r.contact_cover.clamp(0.0, 1.0)),
            coarse_base: Vec4::new(coarse.map_or(0.0, |o| (o.base - at.map.base) as f32), r.contact * r.contact_rate, r.contact_still.clamp(0.0, 1.0), 1.0 / r.contact_full_mps.max(1e-2)),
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
