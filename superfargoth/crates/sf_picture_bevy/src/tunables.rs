//! The studio's values (`picture.*`). All `Guess` until the owner has looked at the pictures. The ones that change
//! how a picture looks are part of its cache key: changing one draws every picture again ([`Look`](crate::view::Look)).

use sf_tunables::{AnyDef, Def, Source, Unit, def};

pub const YAW: Def<f32> = def!(float "picture.view.yaw_deg" = 30.0)
    .range(-180.0, 180.0)
    .unit(Unit::Degrees)
    .help("Turn of the model about its up axis, where a picture's view names none")
    .source(Source::Guess);

pub const PITCH: Def<f32> = def!(float "picture.view.pitch_deg" = 20.0)
    .range(-90.0, 90.0)
    .unit(Unit::Degrees)
    .help("How far the model is seen from above, where a picture's view names none")
    .source(Source::Guess);

pub const ROLL: Def<f32> = def!(float "picture.view.roll_deg" = 0.0)
    .range(-180.0, 180.0)
    .unit(Unit::Degrees)
    .help("Turn of the model in the picture's plane, counter-clockwise, where a picture's view names none")
    .source(Source::Guess);

pub const MARGIN: Def<f32> = def!(float "picture.view.margin" = 0.06)
    .range(0.0, 0.4)
    .unit(Unit::Ratio)
    .help("Share of the picture left free at each edge, where a picture's view names none")
    .source(Source::Guess);

pub const FOV: Def<f32> = def!(float "picture.view.fov_deg" = 20.0)
    .range(2.0, 90.0)
    .unit(Unit::Degrees)
    .help("Vertical field of view of the studio camera; small = flat, like a product photo")
    .source(Source::Guess);

pub const EV100: Def<f32> = def!(float "picture.light.ev100" = 9.7)
    .range(-4.0, 20.0)
    .help("Fixed exposure (EV100) of the studio camera")
    .source(Source::Guess);

pub const AMBIENT: Def<f32> = def!(float "picture.light.ambient_nits" = 150.0)
    .range(0.0, 20_000.0)
    .help("Flat light from all sides (cd/m²), so no side of a model is black")
    .source(Source::Guess);

pub const KEY_YAW: Def<f32> = def!(float "picture.light.key.yaw_deg" = -40.0)
    .range(-180.0, 180.0)
    .unit(Unit::Degrees)
    .help("Where the key light stands: 0 = at the camera, 90 = right of the model, 180 = behind it")
    .source(Source::Guess);

pub const KEY_PITCH: Def<f32> = def!(float "picture.light.key.pitch_deg" = 40.0)
    .range(-90.0, 90.0)
    .unit(Unit::Degrees)
    .help("How high the key light stands")
    .source(Source::Guess);

pub const KEY_LUX: Def<f32> = def!(float "picture.light.key.lux" = 3500.0)
    .range(0.0, 200_000.0)
    .unit(Unit::Lux)
    .help("Strength of the key light")
    .source(Source::Guess);

pub const FILL_YAW: Def<f32> = def!(float "picture.light.fill.yaw_deg" = 55.0)
    .range(-180.0, 180.0)
    .unit(Unit::Degrees)
    .help("Where the fill light stands (see picture.light.key.yaw_deg)")
    .source(Source::Guess);

pub const FILL_PITCH: Def<f32> = def!(float "picture.light.fill.pitch_deg" = 10.0)
    .range(-90.0, 90.0)
    .unit(Unit::Degrees)
    .help("How high the fill light stands")
    .source(Source::Guess);

pub const FILL_LUX: Def<f32> = def!(float "picture.light.fill.lux" = 1000.0)
    .range(0.0, 200_000.0)
    .unit(Unit::Lux)
    .help("Strength of the fill light, which opens the key light's shadow side")
    .source(Source::Guess);

pub const RIM_YAW: Def<f32> = def!(float "picture.light.rim.yaw_deg" = 150.0)
    .range(-180.0, 180.0)
    .unit(Unit::Degrees)
    .help("Where the rim light stands (see picture.light.key.yaw_deg); behind the model it draws a bright edge")
    .source(Source::Guess);

pub const RIM_PITCH: Def<f32> = def!(float "picture.light.rim.pitch_deg" = 45.0)
    .range(-90.0, 90.0)
    .unit(Unit::Degrees)
    .help("How high the rim light stands")
    .source(Source::Guess);

pub const RIM_LUX: Def<f32> = def!(float "picture.light.rim.lux" = 6000.0)
    .range(0.0, 200_000.0)
    .unit(Unit::Lux)
    .help("Strength of the rim light, which keeps a dark model readable on a near-black background")
    .source(Source::Guess);

pub const SUPERSAMPLE: Def<u32> = def!(count "picture.supersample" = 3)
    .range(1, 8)
    .help("The studio draws this many times larger per side, then averages: smooth edges")
    .source(Source::Guess);

pub const SETTLE_FRAMES: Def<u32> = def!(count "picture.settle_frames" = 2)
    .range(1, 60)
    .unit(Unit::Count)
    .help("Frames in a row a model must be drawable, with its textures sharp, before the picture is taken")
    .source(Source::Guess);

pub const TEXTURE_WAIT: Def<f32> = def!(float "picture.texture_wait_s" = 1.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("Longest wait for sharper textures to stream in; then the picture is taken with what is there")
    .source(Source::Guess);

pub const TIME_LIMIT: Def<f32> = def!(float "picture.time_limit_s" = 10.0)
    .range(0.1, 120.0)
    .unit(Unit::Seconds)
    .help("A model that has not loaded, or not given a picture in the studio, after this long has none")
    .source(Source::Guess);

pub const AT_ONCE: Def<u32> = def!(count "picture.at_once" = 4)
    .range(1, 64)
    .unit(Unit::Count)
    .help("Pictures read from disk or models loaded at the same time; the studio itself draws one at a time")
    .source(Source::Guess);

pub const KEPT: Def<u32> = def!(count "picture.kept" = 256)
    .range(1, 8192)
    .unit(Unit::Count)
    .help("Finished pictures kept in memory; past it the one asked for longest ago is let go (its file stays)")
    .source(Source::Guess);

pub const FOLDER: Def<u32> = def!(count "picture.folder_mb" = 512)
    .range(1, 65_536)
    .help("Size of the folder of drawn pictures, in MiB; past it the ones used longest ago are deleted")
    .source(Source::Guess);

/// Every tunable of this crate, registered by [`PicturePlugin`](crate::PicturePlugin).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &YAW,
    &PITCH,
    &ROLL,
    &MARGIN,
    &FOV,
    &EV100,
    &AMBIENT,
    &KEY_YAW,
    &KEY_PITCH,
    &KEY_LUX,
    &FILL_YAW,
    &FILL_PITCH,
    &FILL_LUX,
    &RIM_YAW,
    &RIM_PITCH,
    &RIM_LUX,
    &SUPERSAMPLE,
    &SETTLE_FRAMES,
    &TEXTURE_WAIT,
    &TIME_LIMIT,
    &AT_ONCE,
    &KEPT,
    &FOLDER,
];
