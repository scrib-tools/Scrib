//! "Nothing changed" (module docs): made-up steps, files and folders.

use std::sync::Arc;

use super::*;
use crate::{Inputs, PlanCx, ProductKey, RunCx, Step};

const PROFILE: &str = "made-up";

struct NoInputs;
impl Inputs for NoInputs {
    fn file_fingerprint(&self, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        Err(BakeError::Other(path.to_owned()))
    }
    fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}

/// The subject's own bytes; `bad...` is refused, `disk...` meets a disk error.
struct Echo;
impl Step for Echo {
    fn id(&self) -> &'static str {
        "echo"
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, _: &str, _: &mut PlanCx) -> Result<(), BakeError> {
        Ok(())
    }
    fn run(&self, subject: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        match subject {
            s if s.starts_with("bad") => Err(BakeError::Other("refused".to_owned())),
            s if s.starts_with("disk") => Err(io::Error::other("full").into()),
            s => Ok(s.as_bytes().to_vec()),
        }
    }
}

fn baker(root: &Path, subjects: &[&str]) -> Baker {
    let mut baker = Baker::new(Store::open(root).unwrap(), Arc::new(NoInputs));
    baker.register(Echo);
    baker.bake(&subjects.iter().map(|s| ProductKey::new("echo", *s)).collect::<Vec<_>>());
    baker
}

fn beside() -> Vec<PathBuf> {
    vec![PathBuf::from("kept")]
}

/// A finished bake of three products and one kept file under `root`; returns its stamp.
fn finished(root: &Path) -> Digest {
    let baker = baker(root, &["a", "b", "c"]);
    fs::create_dir_all(root.join("kept/x")).unwrap();
    fs::write(root.join("kept/x/lake"), "wet").unwrap();
    let stamp = Digest::of(b"inputs");
    baker.store().save_manifest(PROFILE, &baker.manifest()).unwrap();
    baker.store().save_finish(PROFILE, &stamp, &beside(), vec!["a note".to_owned()]).unwrap();
    stamp
}

/// Asked with a fresh handle, as the next process would.
fn ask(root: &Path, stamp: &Digest) -> Result<Finish, Look> {
    Store::open(root).unwrap().last_finish(PROFILE, stamp, &beside())
}

#[test]
fn nothing_changed_is_told_with_the_notes_of_that_run() {
    let dir = tempfile::tempdir().unwrap();
    let stamp = finished(dir.path());
    let held = Finish { products: 3, notes: vec!["a note".to_owned()] };
    assert_eq!(ask(dir.path(), &stamp), Ok(held.clone()));
    assert_eq!(ask(dir.path(), &stamp), Ok(held), "asking changes nothing");
    assert_eq!(ask(dir.path(), &Digest::of(b"other inputs")), Err(Look::Inputs));
    assert_eq!(Store::open(dir.path()).unwrap().last_finish("another", &stamp, &beside()), Err(Look::NeverFinished));
}

#[test]
fn a_deleted_object_looks_again() {
    let dir = tempfile::tempdir().unwrap();
    let stamp = finished(dir.path());
    let hex = Digest::of(b"b").hex();
    fs::remove_file(dir.path().join("objects").join(&hex[..2]).join(&hex[2..])).unwrap();
    assert_eq!(ask(dir.path(), &stamp), Err(Look::Products(1)));
}

#[test]
fn a_file_beside_the_objects_looks_again() {
    let dir = tempfile::tempdir().unwrap();
    let stamp = finished(dir.path());
    fs::write(dir.path().join("kept/x/lake"), "dried up").unwrap();
    assert_eq!(ask(dir.path(), &stamp), Err(Look::Beside));
    fs::remove_dir_all(dir.path().join("kept")).unwrap();
    assert_eq!(ask(dir.path(), &stamp), Err(Look::Beside));
}

#[test]
fn a_started_bake_and_another_manifest_end_the_finish() {
    let dir = tempfile::tempdir().unwrap();
    let stamp = finished(dir.path());
    let store = Store::open(dir.path()).unwrap();
    let manifest = store.load_manifest(PROFILE).unwrap();
    // A partial re-bake that knows nothing of the finish; writing the same list again is no change.
    store.save_manifest(PROFILE, &manifest).unwrap();
    assert!(ask(dir.path(), &stamp).is_ok());
    let mut other = manifest.clone();
    other.merge(&baker(dir.path(), &["d"]).manifest());
    store.save_manifest(PROFILE, &other).unwrap();
    assert_eq!(ask(dir.path(), &stamp), Err(Look::Manifest));

    store.save_manifest(PROFILE, &manifest).unwrap();
    assert!(store.has_finish(PROFILE));
    store.forget_finish(PROFILE).unwrap();
    store.forget_finish(PROFILE).unwrap();
    assert!(!store.has_finish(PROFILE));
    assert_eq!(ask(dir.path(), &stamp), Err(Look::NeverFinished), "a killed bake leaves none");
}

#[test]
fn a_lasting_failure_is_noted_and_a_passing_one_stands_apart() {
    let dir = tempfile::tempdir().unwrap();
    let mut left = Leftovers::default();
    left.products(&baker(dir.path(), &["a", "bad 1", "bad 2"]));
    assert_eq!((left.lasting.len(), left.passing.len()), (1, 0));
    assert!(left.lasting[0].starts_with("echo: 2 not made") && left.lasting[0].contains("refused"), "{:?}", left.lasting);
    left.products(&baker(dir.path(), &["disk"]));
    assert_eq!(left.passing.len(), 1, "a disk error may pass: that run is not finished");
}

#[test]
fn a_stamp_follows_every_field() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("clips");
    let stamp = |text: &str| {
        let mut s = InputStamp::new("test");
        s.text("speed", text).folder("clips", &folder).unwrap().file("ini", &dir.path().join("game.ini")).unwrap();
        s.finish()
    };
    let missing = stamp("1");
    assert_eq!(missing, stamp("1"));
    assert_ne!(missing, stamp("2"));
    fs::create_dir_all(folder.join("pack")).unwrap();
    let mut seen = vec![missing, stamp("1")];
    fs::write(folder.join("pack/walk.bvh"), "one").unwrap();
    seen.push(stamp("1"));
    fs::write(folder.join("pack/walk.bvh"), "three").unwrap();
    seen.push(stamp("1"));
    // Same size, another date.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    File::options().write(true).open(folder.join("pack/walk.bvh")).unwrap().set_modified(later).unwrap();
    seen.push(stamp("1"));
    fs::write(dir.path().join("game.ini"), "").unwrap();
    seen.push(stamp("1"));
    let all: std::collections::BTreeSet<_> = seen.iter().collect();
    assert_eq!(all.len(), seen.len(), "each change gives another stamp");
}

/// Made-up content of a real store's size: 250,000 small products of one step without inputs. A real full look costs more
/// (it also fingerprints files and records).
#[test]
#[ignore = "measurement: seconds of a full look and of the skip over 250,000 made-up products"]
fn measure_nothing_changed() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..250_000).map(|i| format!("product {i}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let stamp = Digest::of(b"inputs");
    let first = baker(dir.path(), &names);
    first.store().save_manifest(PROFILE, &first.manifest()).unwrap();
    first.store().save_finish(PROFILE, &stamp, &[], Vec::new()).unwrap();
    drop(first);
    let start = std::time::Instant::now();
    let full = baker(dir.path(), &names);
    assert_eq!(full.step_stats()["echo"].hits, 250_000);
    let before = start.elapsed();
    drop(full);
    let start = std::time::Instant::now();
    let held = Store::open(dir.path()).unwrap().last_finish(PROFILE, &stamp, &[]);
    println!("250,000 made-up products: full look {before:.2?}, skip {:.2?}", start.elapsed());
    assert_eq!(held.unwrap().products, 250_000);
}
