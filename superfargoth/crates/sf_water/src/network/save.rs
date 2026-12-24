//! A network at rest kept on disk ([`solve_or_load`]): its water is run once, then read back until something it came from
//! changes. One small [`Store`] per network, so a world with many solves only those that changed.
//!
//! *What counts as changed.* The trace of [`sf_bake`]: everything known up front is the key (springs, drains, pools, every
//! setting but the threads, and [`solver`], a digest of the solver's own source), and the ground is an input recorded while
//! it is read. The ground is a closure, so nothing can be asked of it but heights. The solver asks for them only at the
//! centres of a lattice's cells (`grid::height`), and depends on nothing else: the same heights there give the same
//! questions and the same water. So the trace keeps which squares of [`SIDE`] cells it looked into, each with the digest of
//! all its heights; a later start reads those again and compares. More is read than the solver asked for, never less.
//!
//! *What can go wrong* ends in a solve: no folder, a damaged or cut file (an object is checked against its own digest), an
//! older layout (this file is part of [`solver`]).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use glam::DVec2;
use serde::Serialize;
use sf_bake::{BakeError, Baker, Digest, Inputs, PlanCx, ProductKey, RunCx, Step, Store};

use super::grid::{Node, Set};
use super::{Inflow, Network, NetworkError, NetworkInput, NetworkSettings, Outlet, Pool};

const STEP: &str = "water.network";
/// The recorded input's kind: a [`GroundTile`].
const GROUND: &str = "water.ground";
/// Cells along a side of the squares the ground is compared by.
const SIDE: i32 = 32; // tunables: const (format: a square is read again whole)

/// The ground's height at a world XZ, `None` where the world ends.
pub type GroundFn = Arc<dyn Fn(DVec2) -> Option<f64> + Send + Sync>;

/// [`NetworkInput`] and its settings, owned.
#[derive(Clone)]
pub struct NetworkJob {
    pub ground: GroundFn,
    pub inflows: Vec<Inflow>,
    pub outlets: Vec<Outlet>,
    pub pools: Vec<Pool>,
    pub settings: NetworkSettings,
}

/// What [`solve_or_load`] brought.
pub struct Answer {
    pub network: Result<Network, NetworkError>,
    /// Read from disk, not solved.
    pub loaded: bool,
    /// What was wrong with the folder or its files, for the log. The network is good all the same.
    pub trouble: Option<String>,
}

/// The folder under `root` for the network called `name`, its own for any name: what a path cannot hold is left out, and a
/// digest keeps apart the names that then read the same, also where folders ignore case.
#[must_use]
pub fn folder(root: &Path, name: &str) -> PathBuf {
    const READABLE: usize = 40; // tunables: const (format: paths have a longest length)
    let plain: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).take(READABLE).collect();
    root.join(format!("{plain}-{}", &Digest::of(name.as_bytes()).hex()[..16]))
}

/// The water of `job`: read from `folder` (this network's own) if it was run there before with the same ground, springs,
/// drains, settings and solver; else solved now and kept there.
#[must_use]
pub fn solve_or_load(job: &NetworkJob, folder: &Path) -> Answer {
    let mut trouble = None;
    // Twice: a damaged file is dropped, then made again.
    for _ in 0..2 {
        match try_folder(job, folder, true) {
            Ok((network, loaded)) => return Answer { network, loaded, trouble },
            Err(Failed { why, solved }) => {
                trouble = Some(why);
                if let Some(network) = solved {
                    return Answer { network: *network, loaded: false, trouble };
                }
            }
        }
    }
    Answer { network: job.solve().0, loaded: false, trouble }
}

/// Whether the water of `job` is in `folder` and [`solve_or_load`] would read it back: the ground is compared, nothing is
/// solved.
#[must_use]
pub fn is_kept(job: &NetworkJob, folder: &Path) -> bool {
    folder.exists() && matches!(try_folder(job, folder, false), Ok((Ok(_), true)))
}

/// Why the folder gave nothing; the water if it was solved before that.
struct Failed {
    why: String,
    solved: Option<Box<Result<Network, NetworkError>>>,
}

fn try_folder(job: &NetworkJob, folder: &Path, allowed: bool) -> Result<(Result<Network, NetworkError>, bool), Failed> {
    let failed = |why: String| Failed { why: format!("{}: {why}", folder.display()), solved: None };
    let store = Store::open(folder).map_err(|e| failed(e.to_string()))?;
    let solved: Solved = Arc::default();
    let mut baker = Baker::new(store.clone(), Arc::new(Heights(job.ground.clone())));
    baker.register(Solve { job: job.clone(), solved: solved.clone(), allowed });
    let key = ProductKey::new(STEP, "");
    // A thread of its own: the solve must not hold one of the pool everything else loads on.
    let digest = match rayon::ThreadPoolBuilder::new().num_threads(1).build() {
        Ok(pool) => pool.install(|| baker.product(&key)),
        Err(e) => Err(BakeError::Other(e.to_string())),
    };
    let solved = solved.lock().unwrap_or_else(PoisonError::into_inner).take();
    let digest = match digest {
        Ok(digest) => digest,
        Err(e) => return Err(Failed { solved: solved.map(Box::new), ..failed(e.to_string()) }),
    };
    if let Some(network) = solved {
        // Only this water is kept: what an earlier ground or setting gave goes.
        let kept = store.save_manifest(STEP, &baker.manifest()).and_then(|()| store.gc(0));
        return match kept {
            Ok(_) => Ok((network, false)),
            Err(e) => Err(Failed { solved: Some(Box::new(network)), ..failed(e.to_string()) }),
        };
    }
    let read = store.get(&digest).map_err(|e| e.to_string()).and_then(|bytes| {
        if Digest::of(&bytes) != digest {
            return Err("the saved water is damaged".to_owned());
        }
        postcard::from_bytes::<Result<Network, NetworkError>>(&bytes).map_err(|e| e.to_string())
    });
    match read {
        Ok(network) => Ok((network.map(Network::indexed), true)),
        Err(why) => {
            // The folder is this water's alone: its objects go, and the next try makes them again.
            let _ = std::fs::remove_dir_all(store.root().join("objects"));
            Err(failed(why))
        }
    }
}

impl NetworkJob {
    fn solve(&self) -> (Result<Network, NetworkError>, Vec<GroundTile>) {
        let ground = |p: DVec2| (self.ground)(p);
        Network::solve_telling(&NetworkInput { ground: &ground, inflows: &self.inflows, outlets: &self.outlets, pools: &self.pools }, &self.settings)
    }
}

type Solved = Arc<Mutex<Option<Result<Network, NetworkError>>>>;

struct Solve {
    job: NetworkJob,
    /// The water itself, so it need not be read back, nor be solved again when it cannot be written.
    solved: Solved,
    /// `false`: only what is kept is wanted, a solve fails.
    allowed: bool,
}

impl Step for Solve {
    fn id(&self) -> &'static str {
        STEP
    }

    fn version(&self) -> u32 {
        0 // [`solver`] is in the key
    }

    fn plan(&self, _: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        let job = &self.job;
        cx.param("solver", solver().0.to_vec());
        cx.param("settings", settings(&job.settings));
        cx.param("inflows", encoded(&job.inflows)?).param("outlets", encoded(&job.outlets)?).param("pools", encoded(&job.pools)?);
        Ok(())
    }

    fn run(&self, _: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        if !self.allowed {
            return Err(BakeError::Other("not kept, or out of date".to_owned()));
        }
        let (network, tiles) = self.job.solve();
        let bytes = encoded(&network);
        *self.solved.lock().unwrap_or_else(PoisonError::into_inner) = Some(network);
        for tile in tiles {
            cx.record(GROUND, &tile.name())?;
        }
        bytes
    }

    /// Read at every start: plain is faster, and a damaged length cannot ask for memory.
    fn compress(&self) -> bool {
        false
    }
}

fn encoded<T: Serialize>(value: &T) -> Result<Vec<u8>, BakeError> {
    postcard::to_stdvec(value).map_err(|e| BakeError::Other(e.to_string()))
}

/// Every setting that shapes the water: all but the threads. A new one does not compile until it is listed.
fn settings(of: &NetworkSettings) -> Vec<u8> {
    let &NetworkSettings { cell_m, coarser, to_shore, manning, film_m, courant, rest_m_per_min, rest_share, rest_outflow, steps, coarse_starts, search_cells, fall_drop_m, fall_grade, fall_drowned_m, threads: _ } = of;
    let real = [cell_m, manning, film_m, courant, rest_m_per_min, rest_share, rest_outflow, fall_drop_m, fall_grade, fall_drowned_m].map(f64::to_le_bytes);
    let whole = [coarser, to_shore, steps, coarse_starts, search_cells].map(u32::to_le_bytes);
    [real.concat(), whole.concat()].concat()
}

/// A digest of the source the water comes from. Any edit there solves again: nobody has to remember a version.
fn solver() -> Digest {
    static SOLVER: OnceLock<Digest> = OnceLock::new();
    *SOLVER.get_or_init(|| {
        let files: [&[u8]; 8] = [include_bytes!("mod.rs"), include_bytes!("coarse.rs"), include_bytes!("carried.rs"), include_bytes!("flow.rs"), include_bytes!("grid.rs"), include_bytes!("lu.rs"), include_bytes!("falls.rs"), include_bytes!("save.rs")];
        Digest::of(&files.map(|f| Digest::of(f).0).concat())
    })
}

/// A square of `SIDE` cells of the lattice with cells of `cell` metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GroundTile {
    cell: f64,
    at: Node,
}

impl GroundTile {
    /// The squares `nodes` lie in, in order.
    pub fn of<'a>(cell: f64, nodes: impl Iterator<Item = &'a Node>) -> Vec<Self> {
        let squares: Set<Node> = nodes.map(|n| (n.0.div_euclid(SIDE), n.1.div_euclid(SIDE))).collect();
        let mut squares: Vec<Node> = squares.into_iter().collect();
        squares.sort_unstable();
        squares.into_iter().map(|at| Self { cell, at }).collect()
    }

    fn name(&self) -> String {
        format!("{:016x} {} {}", self.cell.to_bits(), self.at.0, self.at.1)
    }

    fn named(name: &str) -> Option<Self> {
        let mut parts = name.split(' ');
        let cell = f64::from_bits(u64::from_str_radix(parts.next()?, 16).ok()?);
        Some(Self { cell, at: (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?) })
    }

    /// The digest of its heights, bit for bit, as the solver would read them.
    fn digest(&self, ground: &GroundFn) -> Digest {
        let mut bytes = Vec::with_capacity(8 * (SIDE * SIDE).unsigned_abs() as usize);
        for k in 0..SIDE * SIDE {
            let node = (self.at.0 * SIDE + k % SIDE, self.at.1 * SIDE + k / SIDE);
            let height = super::grid::height(ground.as_ref(), node, self.cell);
            bytes.extend(height.to_bits().to_le_bytes());
        }
        Digest::of(&bytes)
    }
}

/// The ground, as the fingerprints of its tiles.
struct Heights(GroundFn);

impl Inputs for Heights {
    fn file_fingerprint(&self, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        Err(BakeError::Other(format!("{STEP} reads no file, asked for {path}")))
    }

    fn record_fingerprint(&self, kind: &str, id: &str) -> Result<Option<Digest>, BakeError> {
        Ok(if kind == GROUND { GroundTile::named(id).map(|t| t.digest(&self.0)) } else { None })
    }
}
