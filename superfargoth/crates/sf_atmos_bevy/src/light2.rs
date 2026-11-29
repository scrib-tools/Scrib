//! Cloud lighting v2 knobs (slices CL-4/CL-5, `weather/clouds.md` Design 4-5): cloudscape's light
//! march, in-scatter, ambient irradiance, powder and phase tunables ([`sf_atmos::Light2`]). They
//! act only while the v2 density runs (`sky.clouds.noise.v2`). Defaults are cloudscape's
//! (3bd765e1, km x 1000).

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_atmos::Light2;
use sf_tunables::{def, Def, Group, Scope, Source, Unit};
use sf_tunables_bevy::TunablesAppExt;

const SRC: Source = Source::Industry("cloudscape 3bd765e1");

/// `sky.clouds.light.steps`: the v2 light march's samples.
pub const LIGHT_STEPS: Def<u32> = def!(count "sky.clouds.light.steps" = 6)
    .range(2, 8)
    .unit(Unit::Count)
    .help("Samples of the v2 cloud light march toward the sun (cloudscape presets: Low 4, Medium 5, High 6, Ultra 6)")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.light.step0_m`: the first light step (each next x1.8).
pub const LIGHT_STEP0: Def<f32> = def!(float "sky.clouds.light.step0_m" = 80.0)
    .range(20.0, 300.0)
    .unit(Unit::Meters)
    .help("First step of the v2 cloud light march (each next one is 1.8 times longer)")
    .source(Source::Industry("cloudscape 3bd765e1 (0.08 km)"))
    .group(Group::Sky);

/// `sky.clouds.light.eroded_samples`: light samples that read the mid erosion octave.
pub const LIGHT_ERODED: Def<u32> = def!(count "sky.clouds.light.eroded_samples" = 2)
    .range(0, 3)
    .unit(Unit::Count)
    .help("First light-march samples that read the mid erosion octave (the rest read the base shape x 0.8)")
    .source(Source::Industry("cloudscape 3bd765e1, HDRP"))
    .group(Group::Sky);

/// `sky.clouds.crease`: the Nubis in-scatter probability's strength.
pub const CREASE: Def<f32> = def!(float "sky.clouds.crease" = 0.8)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Underside darkness: dark creases between billows and bright rims (Nubis in-scatter probability)")
    .source(Source::Industry("cloudscape 3bd765e1, Nubis 2017"))
    .group(Group::Sky)
    .scope(Scope::Player);

/// `sky.clouds.ambient.scale`: the v2 ambient, x hemisphere irradiance / π.
pub const SUN_SCALE: Def<f32> = def!(float "sky.clouds.sun_scale" = 2.0)
    .range(0.0, 4.0)
    .unit(Unit::Ratio)
    .help("Direct sunlight on the v2 clouds, x (cloudscape 'Sunlight' 2.0, the pair of the ambient's x2)")
    .source(SRC)
    .group(Group::Sky);

pub const MARCH_STEPS: Def<u32> = def!(count "sky.clouds.march.steps" = 120)
    .range(16, 256)
    .unit(Unit::Count)
    .help("Samples per v2 cloud ray (cloudscape: mix(0.4N, N, segment / 12 km); presets Low 48, Medium 80, High 120, Ultra 150)")
    .source(SRC)
    .group(Group::Sky);

pub const LIGHT_LOD: Def<bool> = def!(bool "sky.clouds.light.lod" = false)
    .help("Cheap v2 cloud lighting deep in the cloud and far away (2 light samples); off = cloudscape, the full light march everywhere")
    .source(SRC)
    .group(Group::Sky);

pub const AMBIENT_SCALE: Def<f32> = def!(float "sky.clouds.ambient.scale" = 2.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Cloud brightness: the sky light on the v2 clouds, x the sky's hemisphere irradiance / pi")
    .source(SRC)
    .group(Group::Sky)
    .scope(Scope::Player);

/// `sky.clouds.ambient.bottom`: the ambient at the layer's base, x the 200 m irradiance.
pub const AMBIENT_BOTTOM: Def<f32> = def!(float "sky.clouds.ambient.bottom" = 0.55)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Sky light at the cloud base relative to the 200 m irradiance (the top takes the 3 km one)")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.powder.depth_m`: the v2 powder depth.
pub const POWDER_DEPTH: Def<f32> = def!(float "sky.clouds.powder.depth_m" = 150.0)
    .range(0.0, 500.0)
    .unit(Unit::Meters)
    .help("Depth of the powder darkening at the sunlit cloud edges (v2 clouds)")
    .source(Source::Industry("cloudscape 3bd765e1 (0.15 km)"))
    .group(Group::Sky);

/// `sky.clouds.silver_lining`: the v2 phase, cloudscape's strong forward lobe or today's subtle one.
pub const SILVER_LINING: Def<&'static str> = def!(choice "sky.clouds.silver_lining" = "strong")
    .choices(&["strong", "subtle"])
    .help("Silver lining: strong (cloudscape's forward lobe and 3-term Beer) or subtle (the v1 two-lobe phase)")
    .source(Source::Owner("2026-11-26"))
    .group(Group::Sky)
    .scope(Scope::Player);

/// `sky.clouds.phase.g_fwd`: the strong phase's forward lobe.
pub const G_FWD: Def<f32> = def!(float "sky.clouds.phase.g_fwd" = 0.82)
    .range(0.5, 0.9)
    .unit(Unit::Ratio)
    .help("Forward Henyey-Greenstein g of the strong silver lining")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.phase.g_back`: the strong phase's back lobe.
pub const G_BACK: Def<f32> = def!(float "sky.clouds.phase.g_back" = -0.25)
    .range(-0.8, 0.0)
    .unit(Unit::Ratio)
    .help("Backward Henyey-Greenstein g of the strong silver lining")
    .source(SRC)
    .group(Group::Sky);

/// `sky.clouds.phase.fwd_weight`: the strong phase's forward share.
pub const FWD_WEIGHT: Def<f32> = def!(float "sky.clouds.phase.fwd_weight" = 0.72)
    .range(0.5, 1.0)
    .unit(Unit::Ratio)
    .help("Share of the forward lobe in the strong silver lining")
    .source(SRC)
    .group(Group::Sky);

/// The v2 lighting knobs as the tunables set them.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CloudLight2(pub Light2);

impl Default for CloudLight2 {
    fn default() -> Self {
        Self(Light2 {
            steps: LIGHT_STEPS.default_value(),
            step0_m: LIGHT_STEP0.default_value(),
            eroded_samples: LIGHT_ERODED.default_value(),
            crease: CREASE.default_value(),
            ambient_scale: AMBIENT_SCALE.default_value(),
            ambient_bottom: AMBIENT_BOTTOM.default_value(),
            powder_depth_m: POWDER_DEPTH.default_value(),
            strong_silver: SILVER_LINING.default_value() == "strong",
            g_fwd: G_FWD.default_value(),
            g_back: G_BACK.default_value(),
            fwd_weight: FWD_WEIGHT.default_value(),
            sun_scale: SUN_SCALE.default_value(),
            march_steps: MARCH_STEPS.default_value(),
            light_lod: LIGHT_LOD.default_value(),
        })
    }
}

type Setter = fn(&mut Light2, f32);

pub(crate) fn build(app: &mut App) {
    app.init_resource::<CloudLight2>();
    let f32s: [(&Def<f32>, Setter); 9] = [
        (&SUN_SCALE, |l, v| l.sun_scale = v),
        (&LIGHT_STEP0, |l, v| l.step0_m = v),
        (&CREASE, |l, v| l.crease = v),
        (&AMBIENT_SCALE, |l, v| l.ambient_scale = v),
        (&AMBIENT_BOTTOM, |l, v| l.ambient_bottom = v),
        (&POWDER_DEPTH, |l, v| l.powder_depth_m = v),
        (&G_FWD, |l, v| l.g_fwd = v),
        (&G_BACK, |l, v| l.g_back = v),
        (&FWD_WEIGHT, |l, v| l.fwd_weight = v),
    ];
    for (def, set) in f32s {
        let _bound = app.add_tunable(def).bind_resource(move |c: &mut CloudLight2, v| set(&mut c.0, v));
    }
    let _bound = app.add_tunable(&LIGHT_STEPS).bind_resource(|c: &mut CloudLight2, v| c.0.steps = v);
    let _bound = app.add_tunable(&MARCH_STEPS).bind_resource(|c: &mut CloudLight2, v| c.0.march_steps = v);
    let _bound = app.add_tunable(&LIGHT_LOD).bind_resource(|c: &mut CloudLight2, on| c.0.light_lod = on);
    let _bound = app.add_tunable(&LIGHT_ERODED).bind_resource(|c: &mut CloudLight2, v| c.0.eroded_samples = v);
    let _bound = app.add_tunable(&SILVER_LINING).bind_resource(|c: &mut CloudLight2, v| c.0.strong_silver = v == "strong");
}
