//! The walking tiles a game needs to begin, made before the others (`ai.nav.bake.start_first`; nav.md "The start first"):
//! those around the start places of the records ([`mw_world::start`]) and those an earlier bake left that still hold.
//! [`super::bake_nav`] makes these and hands the [`Rest`] on, for the bake to make behind the point the game may start from.
//! In between, the running game builds a tile it lacks itself ([`super::live`]).

use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mw_world::ids;
use rayon::prelude::*;
use sf_bake::{BakeError, Baker, ProductKey, StepStats};
use sf_nav_bake::area::NavArea;
use sf_nav_bake::{NavBake, TILES, parse_tile_subject};
use sf_records::RecordDb;

use super::{ClassReport, MwNavSource, NavReport};

/// The areas of the start places, `radius` meters around one outdoors and the whole room of one indoors, and a line for each
/// place that is not in the content.
pub(super) fn areas(db: &RecordDb, radius: f32) -> (Vec<NavArea>, Vec<String>) {
    let starts = mw_world::start::places(db);
    let area = |s: mw_world::start::Start| match s.worldspace {
        ws if ws == ids::exterior() => NavArea::Around { ws, at: s.pose.pos, radius },
        room => NavArea::Whole(room),
    };
    let lost = starts.refused.iter().map(|(id, why)| format!("no walking tiles first for the start place {id}: {why}")).collect();
    (starts.list.into_iter().map(area).collect(), lost)
}

/// Some tiles of one agent, for one of the bake's two parts.
#[derive(Clone, Debug, Default)]
pub(super) struct Split {
    pub near: Vec<ProductKey>,
    /// Farther ones an earlier bake made of the very same inputs. Whatever else it made would hide a mod's change.
    pub kept: Vec<ProductKey>,
    pub rest: Vec<ProductKey>,
}

/// `keys` by when they are due. Builds no tile.
pub(super) fn split(baker: &Baker, bake: &NavBake, keys: Vec<ProductKey>, areas: &[NavArea]) -> Split {
    let is_near = |k: &ProductKey| parse_tile_subject(&k.subject).is_some_and(|tile| bake.is_in(&tile, areas));
    let (near, far): (Vec<_>, Vec<_>) = keys.into_iter().partition(is_near);
    let (kept, rest) = far.into_par_iter().partition(|k| baker.cached(k).is_some());
    Split { near, kept, rest }
}

/// How many of an agent's tiles were there when the game could start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ahead {
    pub near: usize,
    pub kept: usize,
}

/// Bakes `keys`, all of one agent's; what that took, its failures, and how many came out.
pub(super) fn bake_tiles(baker: &Baker, keys: &[ProductKey]) -> Tiles {
    let before = baker.step_stats().get(TILES).copied().unwrap_or_default();
    let started = Instant::now();
    let r = baker.bake(keys);
    let wall = started.elapsed();
    let failures: Vec<_> = r.failures().map(|(k, e)| (k.clone(), e.clone())).collect();
    let after = baker.step_stats().get(TILES).copied().unwrap_or_default();
    let stats = StepStats {
        hits: after.hits - before.hits,
        built: after.built - before.built,
        overrides: after.overrides - before.overrides,
        failed: after.failed - before.failed,
        duplicates: after.duplicates - before.duplicates,
        run_time: after.run_time.saturating_sub(before.run_time),
        bytes_written: after.bytes_written - before.bytes_written,
    };
    Tiles { made: keys.len() - failures.len(), stats, wall, failures }
}

/// What [`bake_tiles`] did.
#[derive(Debug)]
pub(super) struct Tiles {
    pub made: usize,
    pub stats: StepStats,
    pub wall: Duration,
    pub failures: Vec<(ProductKey, Arc<BakeError>)>,
}

impl ClassReport {
    pub(super) fn add(&mut self, t: &Tiles) {
        let (all, part) = (&mut self.stats, t.stats);
        all.hits += part.hits;
        all.built += part.built;
        all.overrides += part.overrides;
        all.failed += part.failed;
        all.duplicates += part.duplicates;
        all.run_time += part.run_time;
        all.bytes_written += part.bytes_written;
        self.wall += t.wall;
    }
}

/// The tiles still to make, by agent, as [`NavReport::classes`] lists them.
pub struct Rest {
    pub(super) keys: Vec<Vec<ProductKey>>,
    pub(super) source: Arc<MwNavSource>,
}

impl fmt::Debug for Rest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Rest").field(&self.len()).finish()
    }
}

/// What [`Rest::bake`] did, for [`NavReport::add`].
#[derive(Debug)]
pub struct RestDone {
    classes: Vec<Tiles>,
    elapsed: Duration,
}

impl RestDone {
    /// The tiles that did not come out, of all agents.
    pub fn failures(&self) -> impl Iterator<Item = (&ProductKey, &Arc<BakeError>)> {
        self.classes.iter().flat_map(|t| &t.failures).map(|(key, error)| (key, error))
    }
}

impl Rest {
    pub fn len(&self) -> usize {
        self.keys.iter().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Makes them, on the baker of the first part; the geometry read for them is let go again at the end.
    pub fn bake(&self, baker: &Baker) -> RestDone {
        let started = Instant::now();
        let classes = self.keys.iter().map(|keys| bake_tiles(baker, keys)).collect();
        self.source.release_geometry();
        RestDone { classes, elapsed: started.elapsed() }
    }
}

impl NavReport {
    /// What the game goes without if it starts now, in words. `None`: every tile was made or failed.
    pub fn to_come(&self) -> Option<String> {
        let rest = self.rest.as_ref().map(Rest::len).filter(|n| *n > 0)?;
        let all: usize = self.classes.iter().map(|c| c.tiles).sum();
        Some(format!("{rest} of {all} walking tiles"))
    }

    /// Takes in what the second part did: from here on the report is of the whole navmesh.
    pub fn add(&mut self, done: RestDone) {
        for (class, t) in self.classes.iter_mut().zip(done.classes) {
            class.add(&t);
            self.failures.extend(t.failures);
        }
        self.elapsed += done.elapsed;
        if let Some(rest) = self.rest.take() {
            self.geometry = rest.source.geometry_stats();
        }
    }
}
