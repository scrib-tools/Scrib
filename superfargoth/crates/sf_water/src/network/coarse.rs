//! A start near rest: the water is first run on cells of twice (four times...) the size, where it finds its level in a few
//! cheap steps, and handed down. The fine cells then run the same loop to the same rest as ever; a coarse water that looks
//! wrong in any way is thrown away, and the next stage starts from the poured guess as without it.

use super::carried::{self, Carried};
use super::flow::Flow;
use super::grid::{self, Dropped, Ground, Map, Node};
use super::{Area, Begin, Done, Network, NetworkError, NetworkSettings, fed, passed};

/// When a coarse water is good enough: share of its area at rest, outflow against inflow, and its longest run.
const SHARE: f64 = 0.9; // tunables: const (maths: a start need not be at rest)
const OUTFLOW: f64 = 0.05; // tunables: const (maths: as above)
const STEPS: u32 = 300; // tunables: const (maths: as above)
/// What throws a coarse water away: outflow this far from the inflow, or more area than this many times the first guess's.
const LOST: f64 = 0.1; // tunables: const (maths: a guard)
const FLOODED: f64 = 2.0; // tunables: const (maths: a guard)
/// A band of this half width holds a line of cells across it, however they lie: half a cell's diagonal.
const PARTS: f64 = 0.71; // tunables: const (maths: geometry)
/// Coarse cells the handed water may run on over lower ground beside it.
const BESIDE: u32 = 2; // tunables: const (maths: a bank the coarse mean had hidden)
/// Steps of the smallest cells after a coarse start before they are watched. Its levels are right at once, so the test of rest
/// passes while the currents still turn: with this many they come at least about as near to their last state as
/// the cold start's (`measure_drift_to_rest`).
const CALM: u32 = 130; // tunables: const (maths: only ever later at rest)

/// What the fine grid begins with, and the coarse steps it took. `water`: the first guess on the fine cells.
pub(super) fn start(ground: &mut Ground<'_>, water: Map<Node, f64>, settings: &NetworkSettings) -> (Begin, u32) {
    let (dropped, mut begin, mut steps) = (ground.dropped.clone(), None, 0);
    #[allow(clippy::cast_precision_loss)]
    let guessed = water.len() as f64 * ground.cell * ground.cell;
    #[allow(clippy::cast_possible_truncation)]
    for step in (1..=settings.coarse_starts.min(8) as u8).rev() {
        ground.set_step(step);
        begin = stage(ground, begin, step, guessed, &dropped, settings, &mut steps);
        ground.dropped.clone_from(&dropped);
    }
    ground.set_step(0);
    (begin.map_or_else(|| Begin::cold(water), |begin| Begin { calm: CALM, ..begin }), steps)
}

/// The water of the cells at `step` for the next finer ones.
fn stage(ground: &mut Ground<'_>, begin: Option<Begin>, step: u8, guessed: f64, dropped: &[(Dropped, NetworkError)], settings: &NetworkSettings, steps: &mut u32) -> Option<Begin> {
    let input = ground.input;
    let narrow = |area: &Area| match *area {
        Area::Disc { radius, .. } => radius < PARTS * ground.cell,
        Area::Band { half_width, .. } => half_width < PARTS * ground.cell,
    };
    if input.outlets.iter().any(|o| narrow(&o.area)) {
        return None;
    }
    let settings = NetworkSettings {
        rest_share: SHARE.min(settings.rest_share),
        rest_outflow: OUTFLOW.max(settings.rest_outflow),
        steps: STEPS.min(settings.steps),
        coarser: settings.coarser.saturating_sub(u32::from(step)),
        ..*settings
    };
    let begin = if let Some(begin) = begin {
        begin
    } else {
        ground.dropped.clear();
        let water = grid::pour(ground, &settings).ok()?;
        // What the fine cells leave out has to be left out here, and nothing else.
        if !ground.dropped.iter().map(|d| d.0).eq(dropped.iter().map(|d| d.0)) {
            return None;
        }
        Begin::cold(water)
    };
    let due: f64 = input.inflows.iter().enumerate().filter(|(i, _)| !dropped.iter().any(|d| d.0 == Dropped::Inflow(*i))).map(|(_, f)| f.discharge).sum();
    let end = |flow: Flow<'_>, done: Done, ground: &Ground<'_>| {
        *steps += done.steps;
        let (inflow, outflow) = passed(input, &flow, &flow.discharge);
        let wet: f64 = flow.grid.cells.iter().enumerate().filter(|(i, c)| c.held.is_none() && flow.depth(*i) > settings.film_m).map(|(_, c)| c.size * c.size).sum();
        let sane = flow.level.iter().chain(&flow.speed).all(|v| v.is_finite());
        let whole = (inflow - due).abs() <= 1e-6 * due && (outflow.iter().sum::<f64>() - inflow).abs() <= LOST * inflow;
        (sane && whole && wet <= FLOODED * guessed).then(|| down(&flow, ground, settings.film_m, done.seconds))
    };
    let (_, ended) = Network::stage(ground, begin, &settings, 0, end);
    let (from, mut begin) = ended?;
    ground.set_step(step - 1);
    grid::spread(ground, &mut begin.water.level, from, 2 * BESIDE, &settings);
    Some(begin)
}

/// The levels of the cells that hold fed water, by the nodes of a lattice twice as fine, and what else goes with them.
fn down(flow: &Flow<'_>, ground: &Ground<'_>, film: f64, seconds: f64) -> (Vec<(Node, f64)>, Begin) {
    let fed = fed(ground.input, ground, flow, film);
    let mut water = Carried { passing: carried::passing(flow, 2), ..Carried::default() };
    let mut from = Vec::new();
    for (i, c) in flow.grid.cells.iter().enumerate().filter(|&(i, _)| fed[i] && flow.depth(i) > 0.0) {
        let (size, current) = (2_i32 << c.level, flow.current(i));
        for k in 0..size * size {
            let n = (c.node.0 * size + k % size, c.node.1 * size + k / size);
            from.push((n, flow.level[i]));
            water.current.insert(n, current);
        }
    }
    (from, Begin { water, seconds, levels_first: false, calm: 0 })
}
