//! A bake for headless proofs on the real install (pose lab, `docs/specs/test-levels.md` "Pose lab"): the first
//! humanoid set's animation (Morrowind's groups and the library clips, `AnimSources::local`) and the furniture defs
//! of a few base records, baked with this checkout's code into a store of the caller's own. A proof then neither
//! depends on the game's last bake (made by whichever checkout ran `bevyrrowind bake`) nor rewrites it. The store is
//! kept between runs: a re-run is all hits.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use mw_graphs::{HUMANOID_SETS, Template};
use mw_install::MorrowindInstall;
use mw_interaction::{FurnitureParams, MeasureParams};
use sf_bake::{Baker, ProductKey, Store};
use sf_records::RecordDb;
use sf_vfs::Vfs;

use crate::anim::{self, ActorAnimSet, ActorSets, AnimLibrary};
use crate::interact::{INTERACT_DEFS, InteractDefs, InteractDefsStep, SUBJECT, decode_interact_defs};
use crate::sources::AnimSources;
use crate::{VfsInputs, census};

/// What [`humanoid_and_defs`] baked.
pub struct ProofBake {
    /// The bake's products (the first humanoid set's skeleton, clips and graphs).
    pub library: AnimLibrary,
    /// The defs of the records asked for that have one.
    pub defs: InteractDefs,
}

/// Bakes the first humanoid set's animation with the local library clips and the furniture defs of `records` (base
/// ids) into the store under `dir`. `vfs` is the install's (with `mw_graphs::builtin_source` mounted: the graphs).
///
/// # Errors
/// The store does not open, or a product failed (each failure's key and error).
pub fn humanoid_and_defs(dir: &Path, install: &MorrowindInstall, vfs: Arc<Vfs>, db: &RecordDb, records: &[&str]) -> Result<ProofBake, String> {
    let store = Store::open(dir.join("store")).map_err(|e| format!("store {}: {e}", dir.display()))?;
    let sources = Arc::new(AnimSources::local());
    let inputs = Arc::new(VfsInputs::new(vfs, install, dir.join("filehash.memo")).with_anim_sources(Arc::clone(&sources)));
    let mut baker = Baker::new(store, inputs);
    let set = &HUMANOID_SETS[0];
    let mut sets = ActorSets::default();
    let s = ActorAnimSet {
        skeleton: set.skeleton.to_owned(),
        files: set.animations.iter().map(|f| (*f).to_owned()).collect(),
        humanoid: true,
        graphs: BTreeSet::from([Template::Humanoid.path().to_owned()]),
        actors: 1,
        ..ActorAnimSet::default()
    };
    sets.sets.insert(s.skeleton.clone(), s);
    let report = anim::bake_animation(&mut baker, &sets, &sources);
    let mut failures: Vec<String> = report.failures.iter().map(|(k, e)| format!("{k}: {e}")).collect();
    let wanted: BTreeSet<String> = records.iter().map(|r| r.to_ascii_lowercase()).collect();
    let furniture = census::furniture_records(db).into_iter().filter(|r| wanted.contains(&r.id)).collect();
    baker.register(InteractDefsStep::new(furniture, FurnitureParams::default(), MeasureParams::default()).with_families(mw_interaction::data::measured_families(db)));
    let key = ProductKey::new(INTERACT_DEFS, SUBJECT);
    failures.extend(baker.bake(std::slice::from_ref(&key)).failures().map(|(k, e)| format!("{k}: {e}")));
    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    let digest = baker.product(&key).map_err(|e| format!("{key}: {e}"))?;
    let bytes = baker.store().get(&digest).map_err(|e| format!("{key}: {e}"))?;
    let defs = decode_interact_defs(&bytes).map_err(|e| format!("{key}: {e}"))?;
    Ok(ProofBake { library: AnimLibrary::new(baker.store().clone(), baker.manifest()), defs })
}
