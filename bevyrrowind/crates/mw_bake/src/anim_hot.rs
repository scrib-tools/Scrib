//! Dev hot re-bake of animation content (MQ21, `bevyrrowind/docs/specs/motion-quality.md`): when the
//! clip slot manifest (`animation/sources.ron`, through the VFS) or a library clip file changes, the
//! running game re-bakes animation and swaps the changed graphs in, with no Rust build and no restart.
//!
//! [`HotAnimBake::rebake`] runs [`crate::anim::bake_animation`] against the warm store, over the actor
//! sets whose graph has a manifest slot. The store is content-addressed, so only the products whose
//! inputs changed run (a swapped slot's `anim.retarget` per skeleton, the graphs that name it); the
//! rest are cache hits, and [`HotBakeOutcome`] counts both. It saves the profile manifest as
//! `bevyrrowind bake` does, so the next launch starts from it. Bevy-free and blocking: the game runs
//! it on a worker thread (`mw_exterior_bevy::anim_hot`).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mw_install::MorrowindInstall;
use sf_anim::steps::ANIM_RETARGET;
use sf_anim_graph::CompiledGraph;
use sf_anim_graph::steps::{ANIMGRAPH_COMPILE, graph_subject};
use sf_bake::{Baker, Manifest, ProductKey, Store};
use sf_records::RecordDb;
use sf_vfs::Vfs;

use crate::VfsInputs;
use crate::anim::{ActorSets, actor_sets, bake_animation};
use crate::sources::AnimSources;

/// Where a hot re-bake reads and writes: the game's store and profile, and the install (archive paths
/// for the input fingerprints).
#[derive(Clone)]
pub struct HotBakeSetup {
    pub store: Store,
    pub profile: String,
    pub install: MorrowindInstall,
}

/// What one [`HotAnimBake::rebake`] did.
#[derive(Clone, Debug, Default)]
pub struct HotBakeOutcome {
    /// `(graph, skeleton)` pairs whose compiled graph changed since the last bake the game loaded.
    pub graphs: Vec<(String, String)>,
    /// Slot clip names whose clip changed (or appeared) in a changed graph.
    pub slots: Vec<String>,
    /// `anim.retarget` products that ran (the changed slots' clips, per skeleton) and that were hits.
    pub retargets_built: u32,
    pub retargets_hit: u32,
    /// `animgraph.compile` products that ran.
    pub graphs_built: u32,
    /// The profile manifest after the re-bake (saved).
    pub manifest: Manifest,
    pub elapsed: Duration,
    /// Failed products: `key: error`.
    pub failures: Vec<String>,
}

/// The hot re-bake state of one game session (module docs).
pub struct HotAnimBake {
    setup: HotBakeSetup,
    db: Option<Arc<RecordDb>>,
    sets: Option<ActorSets>,
    /// The manifest of the products the game runs on (the one it loaded, then each re-bake's).
    last: Manifest,
}

impl HotAnimBake {
    /// `db`: the records the actor sets come from (computed on the first re-bake); `None` with
    /// [`Self::with_sets`].
    pub fn new(setup: HotBakeSetup, db: Option<Arc<RecordDb>>) -> Self {
        let last = setup.store.load_manifest(&setup.profile).unwrap_or_default();
        Self { setup, db, sets: None, last }
    }

    /// Fixed actor sets instead of the records' (tests).
    #[must_use]
    pub fn with_sets(mut self, sets: ActorSets) -> Self {
        self.sets = Some(sets);
        self
    }

    /// The manifest the game runs on.
    pub fn manifest(&self) -> &Manifest {
        &self.last
    }

    /// The store it bakes into.
    pub fn store(&self) -> &Store {
        &self.setup.store
    }

    /// Re-bakes animation over `vfs` (the snapshot after the change) and saves the profile manifest.
    /// Fails before baking when the manifest doesn't parse or the library folder is gone (BG-178).
    pub fn rebake(&mut self, vfs: &Arc<Vfs>) -> Result<HotBakeOutcome, String> {
        let start = Instant::now();
        let sources = AnimSources::edited_from_vfs(vfs)?;
        sources.check_folder(&self.last)?;
        if self.sets.is_none() {
            let db = self.db.as_ref().ok_or("no records to find the actor sets in")?;
            self.sets = Some(actor_sets(db, vfs));
        }
        let mut sets = self.sets.clone().unwrap_or_default();
        // Only the graphs a manifest slot can join (`Slot::graph`), new or removed.
        let templates: BTreeSet<&str> = sources.manifest.slots.values().map(|s| s.graph.as_str()).collect();
        let wanted: BTreeSet<&str> =
            mw_graphs::Template::ALL.into_iter().filter(|t| templates.contains(t.sources_name())).map(mw_graphs::Template::path).collect();
        sets.sets.retain(|_, s| s.graphs.iter().any(|g| wanted.contains(g.as_str())));

        let sources = Arc::new(sources);
        let inputs = VfsInputs::new(vfs.clone(), &self.setup.install, self.setup.store.root().join("filehash.memo")).with_anim_sources(sources.clone());
        let mut baker = Baker::new(self.setup.store.clone(), Arc::new(inputs));
        let report = bake_animation(&mut baker, &sets, &sources);
        let stats = baker.step_stats();
        let fresh = baker.manifest();

        let mut graphs = Vec::new();
        let mut slots = BTreeSet::new();
        for (graph, skeleton) in sets.graph_pairs() {
            let key = ProductKey::new(ANIMGRAPH_COMPILE, graph_subject(graph, skeleton));
            let Some(new) = fresh.products.get(&key) else { continue };
            let old = self.last.products.get(&key);
            let decode = |d: &sf_bake::Digest| self.setup.store.get(d).ok().and_then(|b| CompiledGraph::from_bytes(&b).ok());
            let Some(after) = decode(new) else { continue };
            // A graph names its clips by product: one cooked differently (a rule of its slot, a clip it joins) leaves the graph as it
            // was, and the running game still has to take it.
            let recooked = |p: &ProductKey| self.last.products.get(p) != fresh.products.get(p);
            if Some(new) == old && !after.clips.iter().any(|c| recooked(&c.product)) {
                continue;
            }
            graphs.push((graph.to_owned(), skeleton.to_owned()));
            slots.extend(changed_slots(old.and_then(decode).as_ref(), &after, recooked));
        }
        let built = |step: &str| stats.get(step).map_or((0, 0), |s| (s.built, s.hits));
        let (retargets_built, retargets_hit) = built(ANIM_RETARGET);
        let (graphs_built, _) = built(ANIMGRAPH_COMPILE);

        self.last.merge(&fresh);
        // Reloaded first: a `bevyrrowind bake` may have saved since the game started.
        let mut saved = self.setup.store.load_manifest(&self.setup.profile).unwrap_or_default();
        saved.merge(&fresh);
        self.setup.store.save_manifest(&self.setup.profile, &saved).map_err(|e| format!("saving the profile manifest: {e}"))?;
        Ok(HotBakeOutcome {
            graphs,
            slots: slots.into_iter().collect(),
            retargets_built,
            retargets_hit,
            graphs_built,
            manifest: self.last.clone(),
            elapsed: start.elapsed(),
            failures: report.failures.iter().map(|(k, e)| format!("{k}: {e}")).collect(),
        })
    }
}

/// Slot clips of `after` whose product differs from `before`'s (or that `before` lacks), or that was cooked anew (`recooked`).
pub fn changed_slots(before: Option<&CompiledGraph>, after: &CompiledGraph, recooked: impl Fn(&ProductKey) -> bool) -> Vec<String> {
    let product = |g: &CompiledGraph, name: &str| g.slot_clip(name).and_then(|c| g.clips.get(usize::from(c))).map(|c| c.product.clone());
    after
        .slot_clips
        .iter()
        .filter(|(name, _)| {
            let now = product(after, name);
            before.is_none_or(|b| product(b, name) != now) || now.as_ref().is_some_and(&recooked)
        })
        .map(|(name, _)| name.clone())
        .collect()
}
