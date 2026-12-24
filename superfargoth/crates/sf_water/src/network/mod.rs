//! One water per network (RF-6, `water-river-flow.md`): ground, inflows and outlets in; level, depth, current and
//! agitation at every point out, at rest. Lakes, outlets, side rivers, islands and delta arms are only ground. Where it
//! drops too steeply for a surface the water is cut and falls ([`Network::falls`], `falls.rs`).
//!
//! Shallow-water equations on a staggered grid, levels in the cells and speeds on the faces. As in the semi-implicit
//! schemes after Casulli (read here: Busto & Dumbser 2023, arXiv 2301.08823, eq. 6-20) the current carries its momentum
//! explicitly, and gravity and the levels are solved together, so the speed of waves in a deep lake sets no limit. The
//! depth at a face is the upstream one (Chentanez & Müller 2010, eq. 5-6) over the higher of the two beds: still water
//! stays still over any bed, no depth goes below zero, nothing is lost. We only want the state at rest, so time is a
//! means: each face takes the step its own current allows, the levels a step that grows without end.

mod carried;
mod coarse;
#[cfg(test)]
mod coarse_tests;
mod falls;
pub mod foot;
pub mod rest;
pub mod sheet;
pub mod spray;
#[cfg(test)]
mod sheet_tests;
#[cfg(test)]
mod falls_tests;
#[cfg(test)]
mod foot_tests;
#[cfg(test)]
mod spray_tests;
mod flow;
mod grid;
mod lu;
#[cfg(test)]
mod made_river;
pub mod save;
pub mod world;
#[cfg(test)]
mod save_tests;
#[cfg(test)]
mod spent;
mod surface;
mod tiles;
#[cfg(test)]
mod measure_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
mod tests;

use glam::DVec2;
use serde::{Deserialize, Serialize};
use sf_tunables::{Def, Group, Lifetime, Scope, Source, Unit, def};

use carried::{Carried, laid};
use flow::{Change, Flow};
use falls::{Edge, Kept};
pub use falls::{Fall, FootPoint, LipEdge, LipPoint};
pub use sheet::{FallColumn, FallSheet, SheetSettings};
use grid::{Grid, Ground, Map, Node, Set};
use save::GroundTile;
pub use surface::NetworkMesh;

/// First step of the levels, and how it grows.
const STEP_FIRST: f64 = 5.0; // tunables: const (maths: the resting state does not depend on it)
const STEP_GROWTH: f64 = 1.5; // tunables: const (maths: as above)
const STEP_LAST: f64 = 1e8; // tunables: const (maths: as above)
/// Steps between two looks at the water's edge.
const EDGE_EVERY: u32 = 4; // tunables: const (maths: a new grid costs several steps)
/// Steps of the first window the water is watched over, and how the next ones grow while two in a row disagree.
const WATCH: u32 = 20; // tunables: const (maths: calm water passes with the first two)
const WATCH_GROWTH: [u32; 2] = [3, 2]; // tunables: const (maths: what swings has a steady mean only over many swings)
/// Longest run without inertia, steps.
const LEVELS_FIRST: u32 = 60; // tunables: const (maths: a first guess; the steps after it find the rest)
/// Grids laid again over the settled water.
const ROUNDS: u32 = 4; // tunables: const (maths: ends a shore that keeps moving across one cell)

/// `water.network.cell_m`: [`NetworkSettings::cell_m`].
pub const NETWORK_CELL_M: Def<f64> = def!("water.network.cell_m" = 1.0_f64)
    .range(0.1, 16.0)
    .unit(Unit::Meters)
    .help("Simulated inland water: smallest cell, used along every shore and in narrow rivers")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.coarser`: [`NetworkSettings::coarser`].
pub const NETWORK_COARSER: Def<u32> = def!("water.network.coarser" = 4_u32)
    .range(0, 8)
    .unit(Unit::Count)
    .help("Simulated inland water: how many times a cell may double in size far from the shore")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.to_shore`: [`NetworkSettings::to_shore`].
pub const NETWORK_TO_SHORE: Def<u32> = def!("water.network.to_shore" = 3_u32)
    .range(1, 16)
    .unit(Unit::Count)
    .help("Simulated inland water: cells of one size between the shore and the next bigger size")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.manning_n`: [`NetworkSettings::manning`].
pub const NETWORK_MANNING_N: Def<f64> = def!("water.network.manning_n" = 0.035_f64)
    .range(0.01, 0.2)
    .unit(Unit::Ratio)
    .help("Simulated inland water: Manning roughness n of the bed, s/m^(1/3) (higher = slower, deeper)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.film_m`: [`NetworkSettings::film_m`].
pub const NETWORK_FILM_M: Def<f64> = def!("water.network.film_m" = 0.02_f64)
    .range(0.001, 0.5)
    .unit(Unit::Meters)
    .help("Simulated inland water: ground under less water than this counts as dry")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.courant`: [`NetworkSettings::courant`].
pub const NETWORK_COURANT: Def<f64> = def!("water.network.courant" = 0.7_f64)
    .range(0.1, 10.0)
    .unit(Unit::Ratio)
    .help("Simulated inland water: how often a cell's water is exchanged in one step (higher = rests sooner, may swing)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.rest_m_per_min`: [`NetworkSettings::rest_m_per_min`].
pub const NETWORK_REST_M_PER_MIN: Def<f64> = def!("water.network.rest_m_per_min" = 0.01_f64)
    .range(1e-6, 1.0)
    .unit(Unit::Meters)
    .help("Simulated inland water: at rest once the mean level moves less than this in a minute, metres")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.rest_share`: [`NetworkSettings::rest_share`].
pub const NETWORK_REST_SHARE: Def<f64> = def!("water.network.rest_share" = 0.99_f64)
    .range(0.5, 1.0)
    .unit(Unit::Ratio)
    .help("Simulated inland water: share of the wet area that must be at rest (a steep lip may go on trembling)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.rest_outflow`: [`NetworkSettings::rest_outflow`].
pub const NETWORK_REST_OUTFLOW: Def<f64> = def!("water.network.rest_outflow" = 0.01_f64)
    .range(1e-6, 0.5)
    .unit(Unit::Ratio)
    .help("Simulated inland water: at rest once what leaves equals what comes in, within this share")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.tile_m`: the side of the pieces a network's surface is drawn in ([`NetworkMesh::tiles`]). Not the solve's: changing it solves nothing again.
pub const NETWORK_TILE_M: Def<f32> = def!(float "water.network.tile_m" = 64.0)
    .range(8.0, 1024.0)
    .unit(Unit::Meters)
    .help("Simulated inland water: its surface is drawn in squares of this side; those out of view cost nothing (smaller: less drawn, more pieces)")
    .source(Source::Guess)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.search_cells`: [`NetworkSettings::search_cells`].
pub const NETWORK_SEARCH_CELLS: Def<u32> = def!("water.network.search_cells" = 4_000_000_u32)
    .range(10_000, 100_000_000)
    .unit(Unit::Count)
    .help("Simulated inland water: how many of its smallest cells a spring's way to the sea, or a lake, is looked for in before it is left out (4 million: 1 km2 at 0.5 m)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.steps`: [`NetworkSettings::steps`].
pub const NETWORK_STEPS: Def<u32> = def!("water.network.steps" = 2000_u32)
    .range(1, 100_000)
    .unit(Unit::Count)
    .help("Simulated inland water: most steps a network gets before it is reported as not settled")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.network.coarse_starts`: [`NetworkSettings::coarse_starts`].
pub const NETWORK_COARSE_STARTS: Def<u32> = def!("water.network.coarse_starts" = 0_u32)
    .range(0, 4)
    .unit(Unit::Count)
    .help("Simulated inland water: how many times it is first run on cells twice as big, for a start near rest (0: at once on the smallest cells; the same water, slower)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.fall.min_drop_m`: [`NetworkSettings::fall_drop_m`].
pub const FALL_MIN_DROP_M: Def<f64> = def!("water.fall.min_drop_m" = 2.0_f64)
    .range(0.5, 20.0)
    .unit(Unit::Meters)
    .help("Simulated inland water: water that drops more than this, steeply, leaves the ground as a fall")
    .source(Source::Owner("2026-11-26: falls at drops > 2 m"))
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.fall.min_grade`: [`NetworkSettings::fall_grade`].
pub const FALL_MIN_GRADE: Def<f64> = def!("water.fall.min_grade" = 0.5_f64)
    .range(0.1, 5.0)
    .unit(Unit::Ratio)
    .help("Simulated inland water: how steep the ground must go down for a fall, metres down per metre along")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.fall.drowned_m`: [`NetworkSettings::fall_drowned_m`].
pub const FALL_DROWNED_M: Def<f64> = def!("water.fall.drowned_m" = 1.5_f64)
    .range(0.0, 20.0)
    .unit(Unit::Meters)
    .help("Simulated inland water: a fall ends once the water below has risen to less than this under the water above")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetworkSettings {
    /// Smallest cell, metres.
    pub cell_m: f64,
    /// Doublings of it allowed far from the shore.
    pub coarser: u32,
    /// Cells of a size between the shore and the next size.
    pub to_shore: u32,
    pub manning: f64,
    /// Depth under which ground counts as dry, metres.
    pub film_m: f64,
    pub courant: f64,
    /// Rest, in terms of what can be seen: the mean level of a cell moves less than this in a minute of its own time...
    pub rest_m_per_min: f64,
    /// ...on this share of the wet area...
    pub rest_share: f64,
    /// ...and what leaves is within this share of what comes in.
    pub rest_outflow: f64,
    pub steps: u32,
    /// Coarser waters run first, each on cells twice the size of the next (`coarse.rs`).
    pub coarse_starts: u32,
    /// Fine cells one spring's or pool's first search may cover.
    pub search_cells: u32,
    /// Water falls where it drops more than this...
    pub fall_drop_m: f64,
    /// ...over ground at least this steep...
    pub fall_grade: f64,
    /// ...until the water below rises to less than this under it.
    pub fall_drowned_m: f64,
    /// Worker threads; the result is the same for any number.
    pub threads: usize,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            cell_m: NETWORK_CELL_M.default_value(),
            coarser: NETWORK_COARSER.default_value(),
            to_shore: NETWORK_TO_SHORE.default_value(),
            manning: NETWORK_MANNING_N.default_value(),
            film_m: NETWORK_FILM_M.default_value(),
            courant: NETWORK_COURANT.default_value(),
            rest_m_per_min: NETWORK_REST_M_PER_MIN.default_value(),
            rest_share: NETWORK_REST_SHARE.default_value(),
            rest_outflow: NETWORK_REST_OUTFLOW.default_value(),
            steps: NETWORK_STEPS.default_value(),
            coarse_starts: NETWORK_COARSE_STARTS.default_value(),
            search_cells: NETWORK_SEARCH_CELLS.default_value(),
            fall_drop_m: FALL_MIN_DROP_M.default_value(),
            fall_grade: FALL_MIN_GRADE.default_value(),
            fall_drowned_m: FALL_DROWNED_M.default_value(),
            threads: 1, // tunables: const (maths: the result is the same for any number; the host gives its own)
        }
    }
}

impl NetworkSettings {
    /// The settings registered in a fresh `store`, after `set` gave it the files' values, on one thread: for a solve outside the game.
    #[must_use]
    pub fn of(store: &mut sf_tunables::Tunables, set: impl FnOnce(&mut sf_tunables::Tunables)) -> Self {
        let f = [&NETWORK_CELL_M, &NETWORK_MANNING_N, &NETWORK_FILM_M, &NETWORK_COURANT, &NETWORK_REST_M_PER_MIN, &NETWORK_REST_SHARE, &NETWORK_REST_OUTFLOW, &FALL_MIN_DROP_M, &FALL_MIN_GRADE, &FALL_DROWNED_M].map(|d| store.register_def(d).expect("a setting registers once"));
        let u = [&NETWORK_COARSER, &NETWORK_TO_SHORE, &NETWORK_STEPS, &NETWORK_SEARCH_CELLS, &NETWORK_COARSE_STARTS].map(|d| store.register_def(d).expect("a setting registers once"));
        set(store);
        Self {
            cell_m: store.read(f[0]),
            manning: store.read(f[1]),
            film_m: store.read(f[2]),
            courant: store.read(f[3]),
            rest_m_per_min: store.read(f[4]),
            rest_share: store.read(f[5]),
            rest_outflow: store.read(f[6]),
            fall_drop_m: store.read(f[7]),
            fall_grade: store.read(f[8]),
            fall_drowned_m: store.read(f[9]),
            coarser: store.read(u[0]),
            to_shore: store.read(u[1]),
            steps: store.read(u[2]),
            search_cells: store.read(u[3]),
            coarse_starts: store.read(u[4]),
            threads: 1, // tunables: const (maths: the result is the same for any number)
        }
    }
}

/// A piece of the plane.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Area {
    Disc { centre: DVec2, radius: f64 },
    /// Everything within `half_width` of a line.
    Band { from: DVec2, to: DVec2, half_width: f64 },
}

impl Area {
    #[must_use]
    pub fn contains(&self, p: DVec2) -> bool {
        match *self {
            Self::Disc { centre, radius } => p.distance_squared(centre) <= radius * radius,
            Self::Band { from, to, half_width } => {
                let along = to - from;
                let t = ((p - from).dot(along) / along.length_squared().max(1e-12)).clamp(0.0, 1.0);
                p.distance_squared(from + along * t) <= half_width * half_width
            }
        }
    }

    #[must_use]
    pub fn bounds(&self) -> (DVec2, DVec2) {
        match *self {
            Self::Disc { centre, radius } => (centre - radius, centre + radius),
            Self::Band { from, to, half_width } => (from.min(to) - half_width, from.max(to) + half_width),
        }
    }

    #[must_use]
    pub fn middle(&self) -> DVec2 {
        let (lo, hi) = self.bounds();
        (lo + hi) * 0.5
    }
}

/// Water coming in, spread over the low ground of `area`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Inflow {
    pub area: Area,
    /// m³/s.
    pub discharge: f64,
}

/// Where water leaves. The area must part the network from what lies beyond: no water is simulated behind it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outlet {
    pub area: Area,
    /// The level outside (the sea); `None` where the water drops away (a fall, the map's edge).
    pub level: Option<f64>,
}

/// Standing water to start from: all ground under `level` connected to `at`. A lake nothing flows through stays so.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pool {
    pub at: DVec2,
    pub level: f64,
}

/// One connected water.
pub struct NetworkInput<'a> {
    /// The ground's height at a world XZ, `None` where the world ends (a wall).
    pub ground: &'a (dyn Fn(DVec2) -> Option<f64> + Sync),
    pub inflows: &'a [Inflow],
    pub outlets: &'a [Outlet],
    pub pools: &'a [Pool],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum NetworkError {
    /// No ground under the inflow here.
    NoGround(DVec2),
    /// Water from here reaches no outlet: the ground closes round it.
    NoWayOut(DVec2),
    /// The search from here was stopped at [`NetworkSettings::search_cells`]: an outlet may lie further, or the ground may never end.
    SearchLimit(DVec2),
}

/// How the solve ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rest {
    /// `false`: the water still moved when the steps ran out; the fields below say how much.
    pub settled: bool,
    pub steps: u32,
    /// Steps on bigger cells before those ([`NetworkSettings::coarse_starts`]).
    pub coarse_steps: u32,
    /// Grids the water was solved on.
    pub grids: u32,
    /// Share of the wet area whose level moves less than [`NetworkSettings::rest_m_per_min`].
    pub share: f64,
    /// The cells that move most: where, metres a minute. Told openly, also when the water counts as at rest.
    pub worst: Vec<(DVec2, f64)>,
    /// Share of the wet area that goes up and down by more than that many metres round its resting level, and the places
    /// that do most, metres between highest and lowest. Fast water at its critical depth never stands quite still.
    pub trembling: f64,
    pub trembles: Vec<(DVec2, f64)>,
    pub inflow: f64,
    /// Water leaving by each outlet, m³/s.
    pub outflow: Vec<f64>,
}

/// The water at a point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NetworkSample {
    pub level: f64,
    pub depth: f64,
    /// World XZ, m/s.
    pub current: DVec2,
    /// Speed of the turbulence, m/s: the cube root of the energy lost per kilogram and second times the depth. Calm water is near 0.
    pub agitation: f64,
}

/// A cell of the solution, wet or beside the water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetworkCell {
    pub centre: DVec2,
    pub size: f64,
    pub bed: f64,
    pub water: NetworkSample,
}

/// A network at rest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Network {
    grid: Grid,
    levels: u8,
    film: f64,
    water: Vec<NetworkSample>,
    discharge: Vec<f64>,
    /// The edges water falls over: nothing is drawn or read across them.
    cuts: Set<Edge>,
    falls: Vec<Fall>,
    /// The inflows that were left out, each with its place: the rest of the water runs without them.
    pub dropped: Vec<NetworkError>,
    pub rest: Rest,
}

impl Network {
    /// Runs the water of `input` until it rests. [`save::solve_or_load`] does it once and keeps the answer.
    pub fn solve(input: &NetworkInput<'_>, settings: &NetworkSettings) -> Result<Self, NetworkError> {
        Self::solve_telling(input, settings).0
    }

    /// [`Self::solve`], and where it read the ground, also when it fails.
    fn solve_telling(input: &NetworkInput<'_>, settings: &NetworkSettings) -> (Result<Self, NetworkError>, Vec<GroundTile>) {
        let solve = || {
            let mut ground = Ground::new(input, settings.cell_m);
            let network = Self::run(&mut ground, settings);
            (network, ground.tiles())
        };
        // Its own threads: no more than it was given, and none of the pool everything else runs on.
        match rayon::ThreadPoolBuilder::new().num_threads(settings.threads.max(1)).thread_name(|i| format!("water network {i}")).build() {
            Ok(pool) => pool.install(solve),
            Err(_) => solve(),
        }
    }

    /// Saved water has no index.
    fn indexed(mut self) -> Self {
        self.grid.reindex();
        self
    }

    fn run(ground: &mut Ground<'_>, settings: &NetworkSettings) -> Result<Self, NetworkError> {
        let water = grid::pour(ground, settings)?;
        let (begin, coarse_steps) = coarse::start(ground, water, settings);
        Ok(Self::run_from(ground, begin, coarse_steps, settings))
    }

    /// The water at rest on the smallest cells, from `begin` on.
    fn run_from(ground: &mut Ground<'_>, begin: Begin, coarse_steps: u32, settings: &NetworkSettings) -> Self {
        let input = ground.input;
        let end = |mut flow: Flow<'_>, done: Done, ground: &Ground<'_>| {
            let grid = flow.grid;
            let (inflow, outflow) = passed(input, &flow, &flow.discharge);
            let Done { settled, steps, grids, seen: Verdict { share, worst, trembling, trembles }, .. } = done;
            let rest = Rest { settled, steps, coarse_steps, grids, share, worst, trembling, trembles, inflow, outflow };
            for (i, fed) in fed(input, ground, &flow, settings.film_m).into_iter().enumerate() {
                if !fed {
                    flow.level[i] = grid.cells[i].bed;
                }
            }
            let current: Vec<DVec2> = (0..grid.cells.len()).map(|i| flow.current(i)).collect();
            let water: Vec<NetworkSample> = (0..grid.cells.len())
                .map(|i| {
                    let depth = flow.depth(i);
                    NetworkSample { level: flow.level[i], depth, current: current[i], agitation: (flow.lost(i, &current) * depth).cbrt() }
                })
                .collect();
            (water, flow.discharge, rest)
        };
        let (mut grid, (mut water, discharge, rest)) = Self::stage(ground, begin, settings, ROUNDS, end);
        // An outlet's own water is only its level: there to be seen, in no equation.
        water.extend(grid.fill_outlets(ground).map(|(level, bed)| NetworkSample { level, depth: level - bed, ..NetworkSample::default() }));
        #[allow(clippy::cast_possible_truncation)]
        let levels = settings.coarser as u8;
        let cuts = grid.falls.iter().filter(|(_, f, _)| discharge[*f] != 0.0).map(|f| f.0).collect();
        let mut out = Self { grid, levels, film: settings.film_m, water, discharge, cuts, falls: Vec::new(), dropped: ground.dropped.iter().map(|d| d.1).collect(), rest };
        let place = |n: Node| DVec2::new(f64::from(n.0), f64::from(n.1)) * out.grid.cell;
        out.falls = falls::falls(&out.grid, &out.water, &out.discharge, out.film, &|n, home| out.sample_from(place(n), home));
        out
    }

    /// Runs the water from `begin` on the cells `ground` is at, until it rests on a grid laid again over itself, `most_rounds`
    /// times at most. `end` makes what is wanted of it; the last grid comes back beside it.
    #[allow(clippy::too_many_lines)] // one loop: grid, steps, verdict
    fn stage<R>(ground: &mut Ground<'_>, begin: Begin, settings: &NetworkSettings, most_rounds: u32, end: impl FnOnce(Flow<'_>, Done, &Ground<'_>) -> R) -> (Grid, R) {
        let input = ground.input;
        let Begin { water: mut still_there, mut seconds, mut levels_first, calm } = begin;
        let mut kept = Kept::default();
        let mut grid = Grid::new(ground, &mut still_there.level, &still_there.current, &kept, settings);
        let (mut steps, mut grids, mut rounds) = (0, 0, 0);
        let (mut settled, mut last_seen) = (false, Verdict::default());
        loop {
            grids += 1;
            let source = sources(ground, &grid);
            let mut flow = Flow::new(&grid, laid(&grid, &still_there), source);
            let (mut watch, mut earlier, mut window) = (Watch::new(&flow), None::<Watch>, WATCH);
            let mut change = Change::default();
            let next = loop {
                if steps >= settings.steps {
                    break None;
                }
                levels_first &= steps < LEVELS_FIRST && !(change.solved && seconds >= STEP_LAST);
                #[cfg(test)]
                let clock = std::time::Instant::now();
                change = flow.step(seconds, settings, !levels_first);
                #[cfg(test)]
                spent::add(|s| {
                    s.step += clock.elapsed().as_secs_f64();
                    *(if levels_first { &mut s.levels_first } else if seconds < STEP_LAST { &mut s.growing } else { &mut s.watched }) += 1;
                });
                steps += 1;
                if change.solved {
                    seconds = (seconds * STEP_GROWTH).min(STEP_LAST);
                } else {
                    seconds = (seconds / STEP_GROWTH).max(STEP_FIRST);
                }
                if levels_first || seconds < 0.1 * STEP_LAST || steps <= calm {
                    watch = Watch::new(&flow);
                } else {
                    watch.add(&flow);
                }
                let mut at_rest = false;
                if watch.steps >= window {
                    let seen = std::mem::replace(&mut watch, Watch::new(&flow));
                    if let Some(earlier) = &earlier {
                        last_seen = seen.against(earlier, &flow, settings);
                        let (inflow, outflow) = passed(input, &flow, &seen.mean(&seen.discharge));
                        let balanced = inflow == 0.0 || (outflow.iter().sum::<f64>() - inflow).abs() <= settings.rest_outflow * inflow;
                        at_rest = balanced && last_seen.share >= settings.rest_share;
                    }
                    window = window * WATCH_GROWTH[0] / WATCH_GROWTH[1];
                    earlier = Some(seen);
                }
                let look = steps % EDGE_EVERY == 0 || at_rest;
                let drowned = if look { drowned(&flow, settings, at_rest) } else { Vec::new() };
                let escapes = look && (!drowned.is_empty() || grid.cells.iter().enumerate().any(|(i, c)| c.rim && flow.depth(i) > settings.film_m));
                if at_rest || steps >= settings.steps {
                    // What trembles is told as its mean; sums of discharges are as exact in it as in any step.
                    if let Some(seen) = &earlier {
                        (flow.level, flow.speed, flow.discharge) = (seen.levels(), seen.mean(&seen.speed), seen.mean(&seen.discharge));
                    }
                }
                if steps < settings.steps && (escapes || (at_rest && rounds < most_rounds)) {
                    let fed = fed(input, ground, &flow, settings.film_m);
                    // What nothing feeds is left out once the water rests. Before, it may only be on its way back from where
                    // the grid ends: left out there it comes again, and the grid never grows to let it on.
                    let wet = |i: usize| flow.depth(i) > if fed[i] { 0.0 } else if escapes { settings.film_m } else { f64::MAX };
                    let current: Vec<DVec2> = (0..grid.cells.len()).map(|i| flow.current(i)).collect();
                    still_there = Carried { level: grid.refine(&flow.level, wet), current: grid.refine(&current, wet), passing: carried::passing(&flow, 1) };
                    if escapes {
                        kept.reached.extend(grid.cells.iter().enumerate().filter(|(i, c)| c.rim && flow.depth(*i) > settings.film_m).map(|(_, c)| c.node));
                    } else {
                        kept.reached.clear();
                    }
                    kept.drowned.extend(drowned);
                    kept.falling = grid.falls.iter().filter(|(e, f, _)| flow.discharge[*f] != 0.0 && !kept.drowned.contains(e)).map(|f| f.0).collect();
                    let next = Grid::new(ground, &mut still_there.level, &still_there.current, &kept, settings);
                    if escapes {
                        // Films and what is on its way down shape no grid, but none of it is lost.
                        for (n, level) in grid.refine(&flow.level, |i| flow.depth(i) > 0.0) {
                            still_there.level.entry(n).or_insert(level);
                        }
                        still_there.current = grid.refine(&current, |_| true);
                    }
                    if at_rest && !escapes {
                        rounds += 1;
                        if !finer(&grid, &next) && !falls_moved(&flow, &next) {
                            settled = true;
                            break None;
                        }
                    }
                    break Some(next);
                }
                if at_rest {
                    settled = true;
                    break None;
                }
            };
            #[cfg(test)]
            spent::tell(grid.cells.len(), grid.cell);
            if let Some(next) = next {
                grid = next;
                continue;
            }
            let out = end(flow, Done { settled, steps, grids, seconds, seen: last_seen }, ground);
            return (grid, out);
        }
    }

    /// Every cell of the solution; dry ones beside the water have a depth of 0.
    pub fn cells(&self) -> impl Iterator<Item = NetworkCell> + '_ {
        self.grid.cells.iter().zip(&self.water).map(|(c, &water)| NetworkCell { centre: c.centre, size: c.size, bed: c.bed, water })
    }

    /// The box (world XZ) outside which [`Self::sample`] finds nothing.
    #[must_use]
    pub fn bounds(&self) -> Option<(DVec2, DVec2)> {
        // A cell is read as far as its neighbour's middle.
        self.cells().filter(|c| c.water.depth > self.film).map(|c| (c.centre - c.size, c.centre + c.size)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// The water at a world XZ, smooth between the cells. Within a cell of the shore the level of the nearest water goes on
    /// under the bank; `None` further out.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn sample(&self, p: DVec2) -> Option<NetworkSample> {
        let home = (p / self.grid.cell).floor();
        self.sample_from(p, (home.x as i32, home.y as i32))
    }

    /// Which of the four fine cells from `low` up belong together with the one at `home` (one of them): no fall between.
    fn joined(&self, low: Node, home: Node) -> [bool; 4] {
        if self.cuts.is_empty() {
            return [true; 4];
        }
        let edges = [(0, 1, (low, 0)), (2, 3, ((low.0, low.1 + 1), 0)), (0, 2, (low, 1)), (1, 3, ((low.0 + 1, low.1), 1))];
        let mut joined = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| (low.0 + i, low.1 + j) == home);
        for _ in 0..3 {
            for (a, b, edge) in edges {
                if joined[a] != joined[b] && !self.cuts.contains(&edge) {
                    (joined[a], joined[b]) = (true, true);
                }
            }
        }
        joined
    }

    /// [`Self::sample`] as seen from the fine cell `home` that `p` lies in, or on the edge of.
    #[allow(clippy::cast_possible_truncation, clippy::many_single_char_names)]
    fn sample_from(&self, p: DVec2, home: Node) -> Option<NetworkSample> {
        let mut sum = NetworkSample::default();
        let (mut wet, mut all, mut bed) = (0.0, 0.0, 0.0);
        for level in 0..=self.levels {
            let size = self.grid.cell * f64::from(1 << level);
            let at = p / size - 0.5;
            let low = at.floor();
            let t = at - low;
            let joined = if level == 0 { self.joined((low.x as i32, low.y as i32), home) } else { [true; 4] };
            for ((i, j), _) in [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().zip(joined).filter(|(_, joined)| *joined) {
                let Some(&c) = self.grid.index.get(&(level, (low.x as i32 + i, low.y as i32 + j))) else { continue };
                let w = (if i == 0 { 1.0 - t.x } else { t.x }) * (if j == 0 { 1.0 - t.y } else { t.y });
                let s = &self.water[c as usize];
                all += w;
                bed += self.grid.cells[c as usize].bed * w;
                if s.depth > self.film {
                    wet += w;
                    sum.level += s.level * w;
                    sum.current += s.current * w;
                    sum.agitation += s.agitation * w;
                }
            }
        }
        (wet > 1e-9).then(|| {
            let level = sum.level / wet;
            NetworkSample { level, depth: (level - bed / all).max(0.0), current: sum.current / wet, agitation: sum.agitation / wet }
        })
    }

    /// Water through the line from `a` to `b`, m³/s, counted towards its left as seen on a map with Z up (`(b - a).perp()`).
    /// Exact if both ends stand on dry ground.
    #[must_use]
    pub fn through(&self, a: DVec2, b: DVec2) -> f64 {
        let left = |a: DVec2, b: DVec2, p: DVec2| (b - a).perp_dot(p - a) > 0.0;
        let crossing = |(f, q): (&grid::Face, &f64)| {
            let (from, to) = (self.grid.cells[f.a as usize].centre, self.grid.cells[f.b as usize].centre);
            let (side, other) = (left(a, b, from), left(a, b, to));
            (side != other && left(from, to, a) != left(from, to, b)).then_some(if other { *q } else { -q })
        };
        self.grid.faces.iter().zip(&self.discharge).filter_map(crossing).sum()
    }
}

/// What a run of the water begins with.
struct Begin {
    water: Carried,
    /// First step of the levels.
    seconds: f64,
    /// The first steps leave inertia out: for a guess without speeds.
    levels_first: bool,
    /// Steps before the water is watched for its rest: 0 for a guess, whose own way to the long steps is long enough.
    calm: u32,
}

impl Begin {
    fn cold(level: Map<Node, f64>) -> Self {
        Self { water: Carried { level, ..Carried::default() }, seconds: STEP_FIRST, levels_first: true, calm: 0 }
    }
}

/// How a run of the water ended.
struct Done {
    settled: bool,
    steps: u32,
    grids: u32,
    seconds: f64,
    seen: Verdict,
}

/// Each inflow over the ground of its area, more where it is lower.
fn sources(ground: &mut Ground<'_>, grid: &Grid) -> Vec<f64> {
    let mut source = vec![0.0; grid.cells.len()];
    for (i, inflow) in ground.input.inflows.iter().enumerate() {
        if ground.dropped.iter().any(|d| d.0 == grid::Dropped::Inflow(i)) {
            continue;
        }
        let nodes = ground.nodes_in(&inflow.area);
        let low = nodes.iter().filter_map(|&n| ground.bed(n)).fold(f64::MAX, f64::min);
        let brim = low + grid::guess_depth(inflow.discharge);
        let mut shares = Vec::new();
        for n in nodes {
            let depth = brim - ground.bed(n).unwrap_or(f64::MAX);
            if let Some(c) = grid.find(n, 8).filter(|_| depth > 0.0) {
                shares.push((c as usize, depth));
            }
        }
        let total: f64 = shares.iter().map(|s| s.1).sum();
        for (c, share) in shares {
            source[c] += inflow.discharge * share / total;
        }
    }
    source
}

/// Whether `next` splits a cell of `grid` by more than one size, or one that went dry.
fn finer(grid: &Grid, next: &Grid) -> bool {
    next.cells.iter().any(|c| {
        (c.level + 2..=16).any(|l| grid.index.contains_key(&(l, (c.node.0 >> (l - c.level), c.node.1 >> (l - c.level)))))
    })
}

/// The edges whose fall the water below has filled up: to the lip at any time, or to less than a fall at rest.
fn drowned(flow: &Flow<'_>, settings: &NetworkSettings, at_rest: bool) -> Vec<Edge> {
    let filled = |&&(_, f, _): &&(Edge, usize, Node)| {
        let face = &flow.grid.faces[f];
        let up = face.fall.unwrap_or(0);
        let (lip, foot) = (face.ends()[up], face.ends()[1 - up]);
        flow.depth(lip) > settings.film_m && (flow.level[foot] > face.sill || (at_rest && flow.level[lip] - flow.level[foot] < settings.fall_drowned_m))
    };
    flow.grid.falls.iter().filter(filled).map(|f| f.0).collect()
}

/// Whether water falls elsewhere on `next`, or lands more than a cell from where it did.
fn falls_moved(flow: &Flow<'_>, next: &Grid) -> bool {
    let flowing = |&&(_, f, _): &&(Edge, usize, Node)| flow.discharge[f] != 0.0;
    let now: Map<Edge, Node> = flow.grid.falls.iter().filter(flowing).map(|f| (f.0, f.2)).collect();
    let then: Map<Edge, Node> = next.falls.iter().map(|f| (f.0, f.2)).collect();
    now.iter().any(|(e, a)| then.get(e).is_none_or(|b| (a.0 - b.0).abs().max((a.1 - b.1).abs()) > 1))
}

/// The cells whose water comes from an inflow or a pool. The way to the rest can slop some into a hollow that nothing
/// feeds, where it would stand for ever; the network does not hold it.
fn fed(input: &NetworkInput<'_>, ground: &Ground<'_>, flow: &Flow<'_>, film: f64) -> Vec<bool> {
    let grid = flow.grid;
    let mut fed: Vec<bool> = grid.cells.iter().zip(&flow.source).map(|(c, &source)| source > 0.0 || c.held.is_some()).collect();
    for pool in input.pools {
        if let Some(c) = grid.find(ground.node(pool.at), 16) {
            fed[c as usize] = true;
        }
    }
    let mut queue: Vec<usize> = (0..fed.len()).filter(|&i| fed[i]).collect();
    while let Some(i) = queue.pop() {
        for (f, other, _, sign) in flow.faces(i) {
            // One standing water has one level; what stands higher runs down to fed water and is not fed by it.
            let one = || grid.faces[f].fall.is_none() && flow.depth(i).min(flow.depth(other)) > film && flow.level[other] - flow.level[i] <= film;
            // Down steep ground a film carries a lot; what would not lift the next cell by a film in a minute feeds nothing.
            let feeds = || sign * flow.discharge[f] * 60.0 > film * grid.cells[other].size.powi(2);
            if !fed[other] && (feeds() || one()) {
                fed[other] = true;
                queue.push(other);
            }
        }
    }
    fed
}

/// What comes in, and what leaves by each outlet, m³/s.
fn passed(input: &NetworkInput<'_>, flow: &Flow<'_>, discharge: &[f64]) -> (f64, Vec<f64>) {
    let mut outflow = vec![0.0; input.outlets.len()];
    for (f, q) in flow.grid.faces.iter().zip(discharge) {
        for (end, sign) in [(f.b, 1.0), (f.a, -1.0)] {
            let cell = &flow.grid.cells[end as usize];
            if cell.held.is_some() && let Some(o) = input.outlets.iter().position(|o| o.area.contains(cell.centre)) {
                outflow[o] += sign * q;
            }
        }
    }
    (flow.source.iter().sum(), outflow)
}

/// The water over some steps: sums for its mean, the highest and lowest levels, and each cell's own time.
struct Watch {
    steps: u32,
    level: Vec<f64>,
    speed: Vec<f64>,
    discharge: Vec<f64>,
    low: Vec<f64>,
    high: Vec<f64>,
    seconds: Vec<f64>,
}

#[derive(Default)]
struct Verdict {
    share: f64,
    worst: Vec<(DVec2, f64)>,
    trembling: f64,
    trembles: Vec<(DVec2, f64)>,
}

impl Watch {
    fn new(flow: &Flow<'_>) -> Self {
        let (cells, faces) = (flow.level.len(), flow.speed.len());
        Self {
            steps: 0,
            level: vec![0.0; cells],
            speed: vec![0.0; faces],
            discharge: vec![0.0; faces],
            low: vec![f64::MAX; cells],
            high: vec![f64::MIN; cells],
            seconds: vec![0.0; cells],
        }
    }

    fn add(&mut self, flow: &Flow<'_>) {
        for (i, &level) in flow.level.iter().enumerate() {
            self.level[i] += level;
            self.low[i] = self.low[i].min(level);
            self.high[i] = self.high[i].max(level);
            self.seconds[i] += flow.pace[i];
        }
        for (i, (&speed, &discharge)) in flow.speed.iter().zip(&flow.discharge).enumerate() {
            self.speed[i] += speed;
            self.discharge[i] += discharge;
        }
        self.steps += 1;
    }

    fn mean(&self, sums: &[f64]) -> Vec<f64> {
        sums.iter().map(|s| s / f64::from(self.steps)).collect()
    }

    /// The mean levels, bit for bit the level itself where it never moved: dry ground stays dry.
    fn levels(&self) -> Vec<f64> {
        let still = |i: usize| (self.low[i].to_bits() == self.high[i].to_bits()).then_some(self.low[i]);
        self.mean(&self.level).into_iter().enumerate().map(|(i, mean)| still(i).unwrap_or(mean)).collect()
    }

    /// How far the mean moved since the window before. Time past a minute earns nothing: the long steps of a lake must
    /// not hide that it still rises.
    fn against(&self, earlier: &Self, flow: &Flow<'_>, settings: &NetworkSettings) -> Verdict {
        const WORST: usize = 4; // tunables: const (a report's length)
        let note = |list: &mut Vec<(DVec2, f64)>, at: DVec2, by: f64| {
            if list.len() < WORST || by > list[WORST - 1].1 {
                list.insert(list.partition_point(|w| w.1 >= by), (at, by));
                list.truncate(WORST);
            }
        };
        let (mean, before) = (self.levels(), earlier.levels());
        let (mut all, mut resting) = (0.0, 0.0);
        let mut told = Verdict::default();
        for (i, c) in flow.grid.cells.iter().enumerate().filter(|(i, c)| c.held.is_none() && mean[*i] - c.bed > settings.film_m) {
            let apart = f64::midpoint(self.seconds[i], earlier.seconds[i]).clamp(1e-3, 60.0);
            let (moved, swing) = ((mean[i] - before[i]).abs() * 60.0 / apart, self.high[i] - self.low[i]);
            let area = c.size * c.size;
            all += area;
            resting += if moved <= settings.rest_m_per_min { area } else { 0.0 };
            told.trembling += if swing > settings.rest_m_per_min { area } else { 0.0 };
            note(&mut told.worst, c.centre, moved);
            note(&mut told.trembles, c.centre, swing);
        }
        told.share = if all > 0.0 { resting / all } else { 1.0 };
        told.trembling /= f64::max(all, f64::MIN_POSITIVE);
        told
    }
}
