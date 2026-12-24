//! A made-up game: `ground` it needs, `clouds` it can start without. A cloud is made from the ground below it.

use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::{BakeError, Baker, Digest, Inputs, Manifest, PlanCx, ProductKey, RunCx, Step, Store};

const PROFILE: &str = "p";
const LATER: &[&str] = &["clouds"];

/// The land as this run finds it: any ground's text is `<name> <land>`.
struct Land(String);
impl Inputs for Land {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        Ok(Some(Digest::of(format!("{path} {}", self.0).as_bytes())))
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        Ok(format!("{path} {}", self.0).into_bytes())
    }
    fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}

/// `ran`: what was made, not found.
struct Made(&'static str, Arc<Mutex<Vec<String>>>);
impl Step for Made {
    fn id(&self) -> &'static str {
        self.0
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, _: &str, _: &mut PlanCx) -> Result<(), BakeError> {
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        self.1.lock().unwrap().push(format!("{}:{subject}", self.0));
        if self.0 == "ground" { cx.read_file(subject) } else { Ok([b"above ".as_slice(), &*cx.product("ground", subject)?].concat()) }
    }
}

/// One bake of `places`: `early` saves at the point, `stop` ends there. Returns the final manifest and what was made.
fn bake(root: &Path, land: &str, places: &[&str], early: bool, stop: bool) -> (Manifest, Vec<String>) {
    let ran: Arc<Mutex<Vec<String>>> = Arc::default();
    let store = Store::open(root).unwrap();
    store.forget_finish(PROFILE).unwrap();
    let mut baker = Baker::new(store.clone(), Arc::new(Land(land.to_owned())));
    baker.register(Made("ground", ran.clone())).register(Made("clouds", ran.clone()));
    let keys = |step: &str| places.iter().map(|p| ProductKey::new(step, *p)).collect::<Vec<_>>();
    baker.bake(&keys("ground"));
    if early {
        store.save_early(PROFILE, &baker.manifest(), LATER).unwrap();
    }
    if !stop {
        baker.bake(&keys("clouds"));
        store.save_manifest(PROFILE, &baker.manifest()).unwrap();
        store.save_profile_fingerprint(PROFILE, &Digest::of(b"mods")).unwrap();
        store.save_finish(PROFILE, &Digest::of(land.as_bytes()), &[], Vec::new()).unwrap();
    }
    let mut ran = std::mem::take(&mut *ran.lock().unwrap());
    ran.sort();
    (store.load_manifest(PROFILE).unwrap(), ran)
}

fn finished(root: &Path, land: &str) -> bool {
    let store = Store::open(root).unwrap();
    let finish = store.last_finish(PROFILE, &Digest::of(land.as_bytes()), &[]).is_ok();
    assert_eq!(store.profile_fingerprint(PROFILE) == Some(Digest::of(b"mods")), finish, "both or none");
    finish
}

#[test]
fn a_stop_after_the_early_save_leaves_a_start_and_the_next_bake_makes_only_the_rest() {
    let (once, twice) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let places = ["hill", "bay"];
    let (whole, _) = bake(once.path(), "green", &places, false, false);
    let (early, _) = bake(twice.path(), "green", &places, true, true);
    assert_eq!(early.products.len(), 2);
    for place in places {
        assert_eq!(early.get("ground", place), whole.get("ground", place), "{place}: nothing a start needs is missing");
        assert!(Store::open(twice.path()).unwrap().verify(&early.get("ground", place).unwrap()).unwrap());
    }
    assert!(!finished(twice.path(), "green"));
    let (end, made) = bake(twice.path(), "green", &places, true, false);
    assert_eq!(made, ["clouds:bay", "clouds:hill"]);
    assert_eq!(end, whole, "the list of a bake in one go");
    assert!(finished(twice.path(), "green"));
}

#[test]
fn a_bake_again_keeps_what_the_player_had_until_it_is_made_anew() {
    let dir = tempfile::tempdir().unwrap();
    let (old, _) = bake(dir.path(), "green", &["hill", "bay", "isle"], true, false);
    assert!(finished(dir.path(), "green"));
    // An object lost since is not promised again.
    let lost = old.get("clouds", "bay").unwrap().hex();
    std::fs::remove_file(dir.path().join("objects").join(&lost[..2]).join(&lost[2..])).unwrap();
    // The same mods (a new build, say), another land, no isle any more.
    let (early, _) = bake(dir.path(), "white", &["hill", "bay"], true, true);
    assert!(!finished(dir.path(), "white") && !finished(dir.path(), "green"), "not even where the mods are the old bake's");
    assert_ne!(early.get("ground", "hill"), old.get("ground", "hill"));
    assert_eq!(early.get("ground", "isle"), None, "of what a start needs only the new");
    assert_eq!(early.get("clouds", "hill"), old.get("clouds", "hill"));
    assert_eq!((early.get("clouds", "bay"), early.get("clouds", "isle")), (None, old.get("clouds", "isle")));
    let store = Store::open(dir.path()).unwrap();
    store.gc(0).unwrap();
    assert!(early.products.values().all(|d| store.contains(d)), "a clean-up in between spares them");
    // Stopped once more at the same point: still there. Then to the end: nothing old is left.
    assert_eq!(bake(dir.path(), "white", &["hill", "bay"], true, true).0, early);
    let fresh = tempfile::tempdir().unwrap();
    assert_eq!(bake(dir.path(), "white", &["hill", "bay"], true, false).0, bake(fresh.path(), "white", &["hill", "bay"], false, false).0);
    assert!(finished(dir.path(), "white"));
}

#[test]
fn a_step_that_made_something_already_is_not_mixed_with_its_old_products() {
    let dir = tempfile::tempdir().unwrap();
    let (old, _) = bake(dir.path(), "green", &["hill", "bay"], true, false);
    let store = Store::open(dir.path()).unwrap();
    let made = Manifest { products: [(ProductKey::new("clouds", "hill"), old.get("clouds", "hill").unwrap())].into() };
    assert_eq!(store.save_early(PROFILE, &made, LATER).unwrap(), 0);
    assert_eq!(store.load_manifest(PROFILE).unwrap(), made);
}
