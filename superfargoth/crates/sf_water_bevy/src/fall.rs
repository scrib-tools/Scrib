//! The look of falling water (RF-6 Falls, `water-river-flow.md`): a [`crate::WaterMeshSurface::falling`] sheet drawn by the water's
//! own material (shader def `WATER_FALL`, `water_fall.wesl`), so the river and its fall are one water: the river's look at the lip,
//! the fall's as the sheet turns down.
//!
//! The mesh tells each point how far and how long its water has fallen, how much flows there and how fast
//! ([`crate::mesh::ATTRIBUTE_WATER_FALL`], [`crate::mesh::ATTRIBUTE_WATER_SHEET`]). White water follows the measured air of falling
//! nappes, holes their measured break-up length; both patterns are laid out by the time since the lip, so they fall exactly as
//! fast as the water and stretch as it speeds up.

use bevy_asset::RenderAssetUsages;
use bevy_ecs::prelude::*;
use bevy_math::Vec4;
use bevy_mesh::{Indices, Mesh, PrimitiveTopology};
use sf_tunables::{Def, Group, Source, Unit, def};

/// `water.falls`: falling water is drawn. The host hides its sheets by [`WaterFallSettings::shown`].
pub const WATER_FALLS: Def<bool> = def!(bool "water.falls" = true)
    .help("Waterfalls: draw the falling water (off = the rivers stop at the edge and go on below)")
    .source(Source::Owner("2026-12-16: waterfalls on the simulated rivers"))
    .group(Group::Water);

/// `water.fall.white`: how white falling water is, per measured air in it.
pub const WATER_FALL_WHITE: Def<f32> = def!(float "water.fall.white" = 2.5)
    .range(0.0, 8.0)
    .unit(Unit::Ratio)
    .help("Waterfalls: how white the water turns on the way down (0 = clear all the way)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.holes`: the largest share of a sheet that tears open.
pub const WATER_FALL_HOLES: Def<f32> = def!(float "water.fall.holes" = 0.55)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Waterfalls: how much of the sheet tears open on a long fall (0 = whole down to the foot)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.strand_m`: width of the strands the sheet tears into.
pub const WATER_FALL_STRAND_M: Def<f32> = def!(float "water.fall.strand_m" = 0.4)
    .range(0.05, 4.0)
    .unit(Unit::Meters)
    .help("Waterfalls: width of the strands and holes, in metres")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.streak`: how far the patterns are drawn out along the fall at [`RUN_MPS`]; twice that at twice the speed.
pub const WATER_FALL_STREAK: Def<f32> = def!(float "water.fall.streak" = 3.0)
    .range(0.5, 12.0)
    .unit(Unit::Ratio)
    .help("Waterfalls: how long the streaks are for their width (they also grow longer as the water speeds up)")
    .source(Source::Guess)
    .group(Group::Water);

/// `water.fall.relief`: how far the strands bend the light.
pub const WATER_FALL_RELIEF: Def<f32> = def!(float "water.fall.relief" = 0.03)
    .range(0.0, 0.2)
    .unit(Unit::Ratio)
    .help("Waterfalls: how thick the strands stand out, as a share of the pattern's size (0 = a flat sheet)")
    .source(Source::Guess)
    .group(Group::Water);

/// Speed at which [`WATER_FALL_STREAK`] is the streaks' own ratio, m/s: after about a metre of fall.
pub(crate) const RUN_MPS: f32 = 4.5; // tunables: const (units: the streak's reference speed)
/// Strands across one copy of the pattern.
const STRANDS: f32 = 8.0; // tunables: const (maths: what a strand's width counts in the foam texture)
/// The patterns' period, metres (as the foam's, `water_foam.wesl`).
const PERIOD_M: f64 = 1024.0; // tunables: const (maths: the noise period)

/// The falls' look (bound from [`crate::TUNABLES`] by the host; live both ways).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct WaterFallSettings {
    /// [`WATER_FALLS`]: hosts hide their [`crate::WaterMeshSurface::falling`] entities when off.
    pub shown: bool,
    pub white: f32,
    pub holes: f32,
    pub strand_m: f32,
    pub streak: f32,
    pub relief: f32,
}

impl Default for WaterFallSettings {
    fn default() -> Self {
        Self {
            shown: WATER_FALLS.default_value(),
            white: WATER_FALL_WHITE.default_value(),
            holes: WATER_FALL_HOLES.default_value(),
            strand_m: WATER_FALL_STRAND_M.default_value(),
            streak: WATER_FALL_STREAK.default_value(),
            relief: WATER_FALL_RELIEF.default_value(),
        }
    }
}

/// The uniform's `fall`, `fall2` slots (`water_common.wesl` `WaterParams`): (white; largest share of holes; the strands' noise
/// periods per metre of pattern; metres of pattern per second of falling), (how far the patterns have fallen: the white one, metres,
/// and the strands', periods; relief; a strand's width m). `tiles`: the foam texture's copies per noise period (0: no texture, no
/// holes). Both clocks wrap on whole periods, in f64: no jump, exact after hours.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn slots(time: f64, s: &WaterFallSettings, tiles: f32) -> [Vec4; 2] {
    let finite = |x: f32, min: f32, max: f32, or: f32| if x.is_finite() { x.clamp(min, max) } else { or };
    let strand = finite(s.strand_m, 0.01, 64.0, 0.4);
    let run = RUN_MPS / finite(s.streak, 0.1, 64.0, 1.0);
    let per_m = if tiles > 0.0 { (tiles * strand * STRANDS).recip() } else { 0.0 };
    let fallen = time * f64::from(run);
    [
        Vec4::new(finite(s.white, 0.0, 64.0, 0.0), finite(s.holes, 0.0, 1.0, 0.0), per_m, run),
        Vec4::new(fallen.rem_euclid(PERIOD_M) as f32, (fallen * f64::from(per_m)).rem_euclid(1.0) as f32, finite(s.relief, 0.0, 1.0, 0.0), strand),
    ]
}

/// A sheet as [`crate::WaterMeshSurface::falling`] draws it.
#[must_use]
pub fn sheet_mesh(sheet: &sf_water::FallSheet) -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, sheet.positions.clone());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, sheet.normals.clone());
    mesh.insert_attribute(crate::mesh::ATTRIBUTE_WATER_FLOW, sheet.flow.clone());
    mesh.insert_attribute(crate::mesh::ATTRIBUTE_WATER_FALL, sheet.fall.clone());
    mesh.insert_attribute(crate::mesh::ATTRIBUTE_WATER_SHEET, sheet.sheet.clone());
    mesh.insert_indices(Indices::U32(sheet.indices.clone()));
    mesh
}
