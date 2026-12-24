//! A made-up store: boats and nets, some of them damaged on disk.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use crate::{Digest, LookedOver, Manifest, ProductKey, Store};

struct Quay {
    dir: tempfile::TempDir,
    store: Store,
}

const BOATS: &[&str] = &["cog", "ketch", "punt", "raft", "skiff"];

fn boat(name: &str) -> Vec<u8> {
    name.repeat(50).into_bytes()
}

impl Quay {
    /// All boats and a net with a cog's bytes, whole and stamped.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        // Half of them packed.
        let mut products: Vec<_> = BOATS.iter().enumerate().map(|(n, b)| (ProductKey::new("boat", *b), store.put(&boat(b), n % 2 == 0).unwrap())).collect();
        products.push((ProductKey::new("net", "cog's"), Digest::of(&boat("cog"))));
        products.push((ProductKey::new("net", "cod"), store.put(b"cod", false).unwrap()));
        store.save_manifest("p", &Manifest { products: products.into_iter().collect() }).unwrap();
        store.save_profile_fingerprint("p", &Digest::of(b"mods")).unwrap();
        store.save_finish("p", &Digest::of(b"stamp"), &[], Vec::new()).unwrap();
        Self { dir, store }
    }

    fn file(&self, bytes: &[u8]) -> PathBuf {
        let hex = Digest::of(bytes).hex();
        self.dir.path().join("objects").join(&hex[..2]).join(&hex[2..])
    }

    fn look(&self, steps: &[&str]) -> LookedOver {
        let (count, told) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let steps: Vec<String> = steps.iter().map(|s| (*s).to_owned()).collect();
        let looked = self.store.look_over("p", &steps, |n| count.store(n, SeqCst), || false, || _ = told.fetch_add(1, SeqCst)).unwrap();
        assert_eq!(count.into_inner(), told.into_inner());
        looked
    }

    fn whole(&self) -> bool {
        let finish = self.store.has_finish("p");
        assert_eq!(finish, self.store.profile_fingerprint("p") == Some(Digest::of(b"mods")), "both or none");
        finish
    }
}

fn names(keys: &[ProductKey]) -> Vec<&str> {
    keys.iter().map(|k| k.subject.as_str()).collect()
}

#[test]
fn only_what_is_damaged_is_deleted_and_the_profile_is_not_finished_after() {
    let quay = Quay::new();
    let (cog, ketch, punt, raft) = (quay.file(&boat("cog")), quay.file(&boat("ketch")), quay.file(&boat("punt")), quay.file(&boat("raft")));
    // One byte turned, cut to nothing, a length of gigabytes, gone.
    let mut bytes = fs::read(&ketch).unwrap();
    bytes[20] ^= 1;
    fs::write(&ketch, bytes).unwrap();
    fs::write(&cog, b"").unwrap();
    let mut bytes = fs::read(&punt).unwrap();
    bytes[1..5].copy_from_slice(&u32::MAX.to_le_bytes());
    fs::write(&punt, bytes).unwrap();
    fs::remove_file(&raft).unwrap();
    let cod = quay.file(b"cod");
    fs::write(&cod, "damaged too, of a step nobody asked for").unwrap();
    assert!(quay.whole());

    let looked = quay.look(&["boat"]);
    let mut damaged = names(&looked.damaged);
    damaged.sort_unstable();
    assert_eq!((damaged, names(&looked.gone), looked.good), (vec!["cog", "ketch", "punt"], vec!["raft"], 1));
    assert!(looked.trouble.is_empty() && !looked.stopped);
    assert!(!cog.exists() && !ketch.exists() && !punt.exists() && cod.exists() && quay.file(&boat("skiff")).exists());
    assert!(!quay.whole());
    assert_eq!(quay.store.load_manifest("p").unwrap().products.len(), 7, "the list stays");
    // Stored again, and as before.
    for name in ["cog", "ketch", "punt", "raft"] {
        assert!(!quay.store.contains(&Digest::of(&boat(name))), "{name}: this very store knows");
        quay.store.put(&boat(name), true).unwrap();
    }
    assert_eq!(quay.look(&["boat"]).good, 5);
}

#[test]
fn what_cannot_be_read_stays_and_is_told_and_a_stop_leaves_the_rest() {
    let quay = Quay::new();
    // A folder in the file's place reads as an error that is no damage, on every system and for every user.
    let skiff = quay.file(&boat("skiff"));
    fs::remove_file(&skiff).unwrap();
    fs::create_dir(&skiff).unwrap();
    let looked = quay.look(&["boat"]);
    assert_eq!((looked.trouble.len(), looked.trouble[0].0.subject.as_str(), looked.good), (1, "skiff", 4));
    assert!(skiff.exists() && looked.damaged.is_empty());

    let quay = Quay::new();
    let looked = quay.store.look_over("p", &["boat".into()], |_| {}, || true, || panic!("nothing is looked at")).unwrap();
    assert!(looked.stopped && !quay.whole());
}

#[test]
fn a_file_that_cannot_be_replaced_is_an_error_and_then_nothing_is_deleted() {
    let quay = Quay::new();
    let raft = quay.file(&boat("raft"));
    fs::write(&raft, "wet").unwrap();
    // A folder stands where the file has to go.
    for file in ["p.fingerprint", "q.manifest", "q.fingerprint"] {
        let path = quay.dir.path().join("profiles").join(file);
        let _ = fs::remove_file(&path);
        fs::create_dir(&path).unwrap();
    }
    assert!(quay.store.save_manifest("q", &Manifest::default()).is_err());
    assert!(quay.store.save_profile_fingerprint("q", &Digest::of(b"mods")).is_err());
    assert!(quay.store.look_over("p", &["boat".into()], |_| {}, || false, || {}).is_err());
    assert!(raft.exists(), "it could not be said that the bake is not finished");
    let left: Vec<_> = fs::read_dir(quay.dir.path().join("profiles")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".tmp")).collect();
    assert!(left.is_empty(), "{left:?}");
}
