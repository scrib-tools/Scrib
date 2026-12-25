//! The erosion filter of a generated world, live: a change of `worldgen.filter`, `worldgen.octaves` or `worldgen.sharp`
//! rebuilds the provider and the terrain refills.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Last, Update};
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_time::{Real, Time};
use sf_terrain_bevy::sf_terrain::TerrainTiles;
use sf_terrain_bevy::{TerrainStats, TerrainWorld};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Source, Unit, def};
use sf_worldgen::tiles::LevelTiming;

/// `worldgen.filter`: the runtime erosion filter on a generated world (live: off shows the guide's bare
/// Catmull-Rom surface, so the owner sees what the filter adds).
pub const WORLDGEN_FILTER: Def<bool> = def!(bool "worldgen.filter" = true)
    .help("Generated world: the runtime erosion filter's gully and ridge detail (off: the guide's smooth surface)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `worldgen.octaves`: the filter's octaves at runtime (live). 8 from 160 m at lacunarity 2 end at 1.25 m
/// (`sf_worldgen::tiles` `runtime_octaves`); fewer drop the finest.
pub const WORLDGEN_OCTAVES: Def<u32> = def!(count "worldgen.octaves" = 8)
    .range(0, 8)
    .unit(Unit::Count)
    .help("Generated world: erosion filter octaves (each halves the wavelength from 160 m; 8 ends at 1.25 m)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `worldgen.sharp`: multiplier on the Phase 3a runtime sharp-landform operators (strata benches, Voronoi
/// rock fracture blocks, ridged crests). Live: 0 = off (default, owner 2026-11-22 prefers the look without them),
/// 1 = the full sharp profile, > 1 = more aggressive cliffs and rocky outcrops.
pub const WORLDGEN_SHARP: Def<f32> = def!(float "worldgen.sharp" = 0.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("Generated world: runtime sharp-landform scale (strata, Voronoi rock blocks, ridged crests; 0 = off, the default; 1 = full sharp profile)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const TUNABLES: &[&dyn AnyDef] = &[&WORLDGEN_FILTER, &WORLDGEN_OCTAVES, &WORLDGEN_SHARP];

/// Seconds between the tile timing lines while tiles are being generated.
// tunables: const (log cadence: how often a diagnostic line prints, no look, feel or cost)
const REPORT_EVERY_S: u64 = 5;

/// A provider and its cumulative per-level timing summary.
pub type WorldgenTiles = (Arc<dyn TerrainTiles>, Arc<dyn Fn() -> String + Send + Sync>);

#[derive(Resource)]
struct Timings(Arc<dyn Fn() -> String + Send + Sync>);

/// The live filter values ([`WORLDGEN_FILTER`], [`WORLDGEN_OCTAVES`], [`WORLDGEN_SHARP`]).
#[derive(Resource, Clone, Copy, PartialEq)]
struct LiveFilter {
    on: bool,
    octaves: u32,
    sharp: f32,
}

impl LiveFilter {
    fn effective(self) -> (u32, f32) {
        if self.on { (self.octaves, self.sharp) } else { (0, 0.0) }
    }
}

#[derive(Resource)]
struct Rebuild {
    rebuild: Arc<dyn Fn(u32, f32) -> WorldgenTiles + Send + Sync>,
    /// The `(octaves, sharp)` the shown provider has.
    shown: (u32, f32),
}

/// The live filter and the timing lines of the world the terrain shows ([`TerrainWorld`]): built with `octaves` and
/// [`WORLDGEN_SHARP`]'s default; `rebuild` makes the same world with the filter at `(octaves, sharp_scale)` (`(0, 0.0)`: bare).
pub fn add_live_filter(app: &mut App, octaves: u32, timings: Arc<dyn Fn() -> String + Send + Sync>, rebuild: Arc<dyn Fn(u32, f32) -> WorldgenTiles + Send + Sync>) {
    let sharp0 = WORLDGEN_SHARP.default_value();
    app.insert_resource(Timings(timings))
        .insert_resource(LiveFilter { on: octaves > 0, octaves: octaves.max(1), sharp: sharp0 })
        .insert_resource(Rebuild { rebuild, shown: (octaves, sharp0) })
        .add_systems(Update, apply_live_filter)
        .add_systems(Last, report_timings);
    let _on = app.add_tunable(&WORLDGEN_FILTER).bind_resource(|f: &mut LiveFilter, v| f.on = v);
    let _octaves = app.add_tunable(&WORLDGEN_OCTAVES).bind_resource(|f: &mut LiveFilter, v| f.octaves = v);
    let _sharp = app.add_tunable(&WORLDGEN_SHARP).bind_resource(|f: &mut LiveFilter, v| f.sharp = v);
}

/// A live filter change rebuilds the provider (the guide is shared) and swaps the terrain world: the clipmaps
/// and the CPU twin refill from it.
fn apply_live_filter(mut commands: Commands, live: Res<LiveFilter>, mut rebuild: ResMut<Rebuild>) {
    let want = live.effective();
    if !live.is_changed() || want == rebuild.shown {
        return;
    }
    let (tiles, timings) = (rebuild.rebuild)(want.0, want.1);
    info!(
        "worldgen filter: {} (live), the terrain refills",
        if want.0 == 0 && want.1 <= 0.0 {
            "off".to_owned()
        } else {
            format!("{} octaves, sharp {:.2}", want.0, want.1)
        }
    );
    commands.insert_resource(TerrainWorld::new(tiles));
    commands.insert_resource(Timings(timings));
    rebuild.shown = want;
}

/// Logs the CPU tile summary (the CPU twin's on a GPU-filled world) and the GPU fill counts every few seconds
/// while they change.
fn report_timings(
    time: Res<Time<Real>>,
    timings: Res<Timings>,
    stats: Option<Res<TerrainStats>>,
    mut last: Local<(Duration, String, u64)>,
) {
    let now = time.elapsed();
    if now.saturating_sub(last.0) < Duration::from_secs(REPORT_EVERY_S) {
        return;
    }
    last.0 = now;
    let line = (timings.0)();
    if !line.is_empty() && line != last.1 {
        let what = if stats.as_ref().is_some_and(|s| s.gpu_fill) { "CPU twin tiles" } else { "tiles" };
        info!("worldgen {what}: {line}");
        last.1 = line;
    }
    if let Some(s) = stats.filter(|s| s.gpu_fill && s.gpu_frames != last.2) {
        #[allow(clippy::cast_precision_loss)]
        let mtex = s.gpu_texels as f64 / 1e6;
        info!("worldgen gpu fill: {} pieces, {mtex:.2} M texels in {} frames so far (GPU time: render/terrain_gpu_fill_*)", s.gpu_pieces, s.gpu_frames);
        last.2 = s.gpu_frames;
    }
}

/// `L0 12 x 31.2 ms (max 45.0) + macro 2.1 ms | L1 ...`: tiles per level, mean and max ms each.
pub fn summary(levels: &[LevelTiming]) -> String {
    #[allow(clippy::cast_precision_loss)]
    let per = |ms: f64, n: u64| if n == 0 { 0.0 } else { ms / n as f64 };
    levels
        .iter()
        .map(|t| {
            format!(
                "L{} {} x {:.1} ms (max {:.1}) + macro {:.1} ms",
                t.level,
                t.tiles,
                per(t.total_ms, t.tiles),
                t.max_ms,
                per(t.macro_ms, t.macros)
            )
        })
        .collect::<Vec<_>>()
        .join(" | ")
}
