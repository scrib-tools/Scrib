//! Cloud density v2 knobs (slices CL-2a/2b, `weather/clouds.md` Design 2 "Shape"): the cloudscape
//! shape, detail, curl, sharpness, extinction and shadow tunables ([`sf_atmos::Shape2`]), and
//! whether the v2 path runs this frame ([`v2_bound`]). Defaults are cloudscape's (3bd765e1 SCHEMA
//! :83-102, km x 1000; tiles snap to 16 384 / n m at use).

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_atmos::Shape2;
use sf_tunables::{def, Def, Group, Scope, Source, Unit};
use sf_tunables_bevy::TunablesAppExt;

use crate::noise2::{CloudNoise2, Noise2State};
use crate::CloudImages;

const SRC: Source = Source::Industry("cloudscape 3bd765e1");

/// `sky.clouds.noise.shape_tile_m`: the v2 shape texture's tile.
pub const SHAPE_TILE: Def<f32> = def!(float "sky.clouds.noise.shape_tile_m" = 2_048.0)
    .range(1_024.0, 16_384.0)
    .unit(Unit::Meters)
    .help("Cloud size: the v2 shape noise's tile (snapped to 16384/n m)")
    .source(SRC)
    .group(Group::Sky)
    .scope(Scope::Player);

/// `sky.clouds.noise.mid_tile_m`: the mid detail octave's tile.
pub const MID_TILE: Def<f32> = def!(float "sky.clouds.noise.mid_tile_m" = 1_820.0)
    .range(512.0, 8_192.0)
    .unit(Unit::Meters)
    .help("Tile of the mid erosion octave of the v2 cloud detail (snapped to 16384/n m)")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.noise.mid_amount`: the mid octave's erosion.
pub const MID_AMOUNT: Def<f32> = def!(float "sky.clouds.noise.mid_amount" = 0.11)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Erosion amount of the mid detail octave (billows carved out of the base shape)")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.noise.fine_tile_m`: the fine detail octave's tile.
pub const FINE_TILE: Def<f32> = def!(float "sky.clouds.noise.fine_tile_m" = 420.0)
    .range(128.0, 3_000.0)
    .unit(Unit::Meters)
    .help("Tile of the fine erosion octave of the v2 cloud detail (snapped to 16384/n m)")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.noise.fine_amount`: the fine octave's erosion.
pub const FINE_AMOUNT: Def<f32> = def!(float "sky.clouds.noise.fine_amount" = 0.78)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Erosion amount of the fine detail octave (puffs carved into the billows)")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.noise.erosion`: global erosion (cloudscape "Detail").
pub const EROSION: Def<f32> = def!(float "sky.clouds.noise.erosion" = 0.45)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Cloud detail: how much the detail octaves erode the v2 cloud shape")
    .source(Source::Industry("cloudscape 3bd765e1 \"Detail\""))
    .group(Group::Sky)
    .scope(Scope::Player);

/// `sky.clouds.noise.roughness`: the detail octave weights.
pub const ROUGHNESS: Def<f32> = def!(float "sky.clouds.noise.roughness" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Weight of the detail noise's higher octaves (0 smooth, 1 equal weights)")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.noise.curl_tile_m`: the curl texture's tile (CL-2b).
pub const CURL_TILE: Def<f32> = def!(float "sky.clouds.noise.curl_tile_m" = 2_341.0)
    .range(512.0, 8_192.0)
    .unit(Unit::Meters)
    .help("Tile of the curl noise that swirls the v2 cloud detail (snapped to 16384/n m)")
    .source(Source::Industry("cloudscape 3bd765e1 (2.5 km)"))
    .group(Group::Sky);

/// `sky.clouds.noise.curl_m`: the curl displacement at the cloud base (CL-2b).
pub const CURL_M: Def<f32> = def!(float "sky.clouds.noise.curl_m" = 180.0)
    .range(0.0, 400.0)
    .unit(Unit::Meters)
    .help("Wispiness: how far the curl noise swirls the cloud detail at the base (30 % at the top)")
    .source(Source::Industry("cloudscape 3bd765e1 (0.18 km x turbulence 1)"))
    .group(Group::Sky)
    .scope(Scope::Player);

/// `sky.clouds.shape.lean_m`: how far the tops lean downwind.
pub const LEAN: Def<f32> = def!(float "sky.clouds.shape.lean_m" = 600.0)
    .range(0.0, 1_500.0)
    .unit(Unit::Meters)
    .help("How far the cloud tops lean downwind of their base over the layer")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.shape.top_narrow`: the coverage factor at the profile's top (domes).
pub const TOP_NARROW: Def<f32> = def!(float "sky.clouds.shape.top_narrow" = 0.5)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Coverage left at the top of the cloud profile (1: extruded slabs, lower: domes)")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.shape.sharpness`: the primary samples' edge sharpness.
pub const SHARPNESS: Def<f32> = def!(float "sky.clouds.shape.sharpness" = 1.0)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Edge sharpness: cuts the faint cloud fringe and reaches full opacity sooner (0 soft)")
    .source(SRC)
    .group(Group::Sky)
    .scope(Scope::Player);

/// `sky.clouds.noise.field_tile_m`: the v2 weather field's tile (where clouds form; cloudscape
/// `WEATHER_SCALE`).
pub const FIELD_TILE: Def<f32> = def!(float "sky.clouds.noise.field_tile_m" = 45_000.0)
    .range(4_096.0, 200_000.0)
    .unit(Unit::Meters)
    .help("Tile of the v2 weather field that decides where clouds form (broad areas a few km wide), metres")
    .source(Source::Industry("cloudscape 3bd765e1 (WEATHER_SCALE 45 km)"))
    .group(Group::Sky);

/// `sky.clouds.extinction_per_m`: the v2 extinction at density 1 (x the look's ratio to the default look).
pub const EXTINCTION: Def<f32> = def!(float "sky.clouds.extinction_per_m" = 0.008_55)
    .range(0.001, 0.135)
    .unit(Unit::Ratio)
    .help("Extinction per metre of v2 cloud at density 1 (scaled by each weather look's ratio to the default)")
    .source(Source::Industry("cloudscape 3bd765e1 (45 x 0.19 /km)"))
    .group(Group::Sky);

/// `sky.clouds.shadow_softness`: the v2 cloud shadow map's optical depth factor (CL-2b).
pub const SHADOW_SOFTNESS: Def<f32> = def!(float "sky.clouds.shadow_softness" = 0.35)
    .range(0.1, 1.0)
    .unit(Unit::Ratio)
    .help("Optical depth factor of the v2 cloud shadows on the ground (lower: lighter, softer shadows)")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.shadow_steps`: the v2 cloud shadow map's samples through the layer (CL-2b).
pub const SHADOW_STEPS: Def<u32> = def!(count "sky.clouds.shadow_steps" = 20)
    .range(4, 32)
    .unit(Unit::Count)
    .help("Density samples per cloud shadow texel through the layer on the v2 path (base shape only)")
    .source(Source::Industry("cloudscape 3bd765e1 FS_CLOUDSHADOW"))
    .group(Group::Sky);

/// `sky.clouds.lod.noise_mip_bias`: levels added to the v2 noise's footprint mips (CL-3).
pub const MIP_BIAS: Def<f32> = def!(float "sky.clouds.lod.noise_mip_bias" = 0.0)
    .range(-1.0, 3.0)
    .unit(Unit::Ratio)
    .help("Mip levels added to the cloud noise's distance LOD (negative: crisper far clouds, more shimmer and cost)")
    .source(Source::Guess)
    .group(Group::Sky);

/// The v2 knobs as the tunables set them.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CloudShape2(pub Shape2);

impl Default for CloudShape2 {
    fn default() -> Self {
        Self(Shape2 {
            shape_tile_m: SHAPE_TILE.default_value(),
            mid_tile_m: MID_TILE.default_value(),
            mid_amount: MID_AMOUNT.default_value(),
            fine_tile_m: FINE_TILE.default_value(),
            fine_amount: FINE_AMOUNT.default_value(),
            erosion: EROSION.default_value(),
            roughness: ROUGHNESS.default_value(),
            lean_m: LEAN.default_value(),
            top_narrow: TOP_NARROW.default_value(),
            sharpness: SHARPNESS.default_value(),
            extinction_per_m: EXTINCTION.default_value(),
            field_tile_m: FIELD_TILE.default_value(),
            curl_tile_m: CURL_TILE.default_value(),
            curl_m: CURL_M.default_value(),
            shadow_softness: SHADOW_SOFTNESS.default_value(),
            shadow_steps: SHADOW_STEPS.default_value(),
            mip_bias: MIP_BIAS.default_value(),
            genus: sf_atmos::GenusTable::default(),
        })
    }
}

type Setter = fn(&mut Shape2, f32);

pub(crate) fn build(app: &mut App) {
    app.init_resource::<CloudShape2>();
    let f32s: [(&Def<f32>, Setter); 16] = [
        (&MIP_BIAS, |s, v| s.mip_bias = v),
        (&SHAPE_TILE, |s, v| s.shape_tile_m = v),
        (&MID_TILE, |s, v| s.mid_tile_m = v),
        (&MID_AMOUNT, |s, v| s.mid_amount = v),
        (&FINE_TILE, |s, v| s.fine_tile_m = v),
        (&FINE_AMOUNT, |s, v| s.fine_amount = v),
        (&EROSION, |s, v| s.erosion = v),
        (&ROUGHNESS, |s, v| s.roughness = v),
        (&CURL_TILE, |s, v| s.curl_tile_m = v),
        (&CURL_M, |s, v| s.curl_m = v),
        (&LEAN, |s, v| s.lean_m = v),
        (&TOP_NARROW, |s, v| s.top_narrow = v),
        (&SHARPNESS, |s, v| s.sharpness = v),
        (&EXTINCTION, |s, v| s.extinction_per_m = v),
        (&FIELD_TILE, |s, v| s.field_tile_m = v),
        (&SHADOW_SOFTNESS, |s, v| s.shadow_softness = v),
    ];
    for (def, set) in f32s {
        let _bound = app.add_tunable(def).bind_resource(move |c: &mut CloudShape2, v| set(&mut c.0, v));
    }
    let _bound = app.add_tunable(&SHADOW_STEPS).bind_resource(|c: &mut CloudShape2, v| c.0.shadow_steps = v);
}

/// The v2 density runs this frame: `sky.clouds.noise.v2` is on and the v2 shape and detail are
/// the images bound (generation is off-thread; until it lands v1 draws on v1 textures).
pub fn v2_bound(want: CloudNoise2, state: &Noise2State, images: &CloudImages) -> bool {
    want.enabled
        && state
            .images()
            .zip(images.noise.as_ref())
            .is_some_and(|(v2, bound)| bound.shape == v2.shape && bound.detail == v2.detail)
}
