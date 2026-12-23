use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::handover::LIMIT_BYTES;
use super::*;

/// A disk that knows a file's hash after the first time, as [`FileHashMemo`] does, and counts whole-file reads.
#[derive(Default)]
struct Disk {
    files: Mutex<HashMap<String, Vec<u8>>>,
    memo: Mutex<HashMap<String, Digest>>,
    reads: AtomicUsize,
    /// Hash and use each read the file, as before the handover.
    twice: bool,
    /// Every file gets this appended right after it was hashed.
    edited_after_hash: Option<&'static str>,
}

impl Disk {
    fn with(files: impl IntoIterator<Item = (String, Vec<u8>)>, twice: bool) -> Self {
        Self { files: Mutex::new(files.into_iter().collect()), twice, ..Self::default() }
    }

    fn reads(&self) -> usize {
        self.reads.swap(0, Ordering::SeqCst)
    }
}

impl Inputs for Disk {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        Ok(self.hash_file(path)?.map(|(fp, _)| fp))
    }

    fn hash_file(&self, path: &str) -> Result<Option<HashedFile>, BakeError> {
        if let Some(fp) = self.memo.lock().unwrap().get(path) {
            return Ok(Some((*fp, None)));
        }
        let mut files = self.files.lock().unwrap();
        let Some(bytes) = files.get_mut(path) else { return Ok(None) };
        self.reads.fetch_add(1, Ordering::SeqCst);
        let (fp, read) = (Digest::of(bytes), bytes.clone());
        self.memo.lock().unwrap().insert(path.to_owned(), fp);
        bytes.extend_from_slice(self.edited_after_hash.unwrap_or_default().as_bytes());
        Ok(Some((fp, (!self.twice).then_some(read))))
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.files.lock().unwrap().get(path).cloned().ok_or_else(|| BakeError::MissingInput(Input::File(path.into())))
    }

    fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}

/// Its subject's file turned round; the file is planned, or (`dynamic`) only asked for while running.
struct Turn {
    dynamic: bool,
}

impl Step for Turn {
    fn id(&self) -> &'static str {
        if self.dynamic { "turn.dynamic" } else { "turn" }
    }

    fn version(&self) -> u32 {
        1
    }

    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        if !self.dynamic {
            cx.file(subject);
        }
        Ok(())
    }

    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        if self.dynamic && !cx.file_exists(subject)? {
            return Ok(b"none".to_vec());
        }
        let mut bytes = cx.read_file(subject)?;
        bytes.reverse();
        Ok(bytes)
    }
}

/// Plans the shared file `big` and never reads it.
struct Bystander;

impl Step for Bystander {
    fn id(&self) -> &'static str {
        "bystander"
    }

    fn version(&self) -> u32 {
        1
    }

    fn plan(&self, _: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        cx.file("big");
        Ok(())
    }

    fn run(&self, subject: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        Ok(subject.as_bytes().to_vec())
    }
}

fn baker(store: &Store, disk: &Arc<Disk>) -> Baker {
    let mut b = Baker::new(store.clone(), disk.clone());
    b.register(Turn { dynamic: false }).register(Turn { dynamic: true }).register(Bystander);
    b
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    (dir, store)
}

/// A cold bake reads each source once instead of twice, a warm one never; products and traces are the same as with two
/// reads. For planned files and for files a step asks for while it runs.
#[test]
fn a_cold_bake_reads_each_file_once() {
    let files: Vec<(String, Vec<u8>)> = (0..40u8).map(|i| (format!("t/{i}"), vec![i; 100 + usize::from(i)])).collect();
    for step in ["turn", "turn.dynamic"] {
        let keys: Vec<ProductKey> = files.iter().map(|(path, _)| ProductKey::new(step, path.as_str())).collect();
        let made = |twice: bool| {
            let (_dir, store) = store();
            let disk = Arc::new(Disk::with(files.clone(), twice));
            let cold = baker(&store, &disk);
            assert_eq!(cold.bake(&keys).failures().count(), 0);
            assert_eq!(cold.handed.load(Ordering::SeqCst), 0, "nothing is held after a bake");
            let reads = disk.reads();
            let warm = baker(&store, &disk);
            assert_eq!(warm.bake(&keys).steps[step].hits, 40);
            assert_eq!(disk.reads(), 0, "a warm bake reads nothing");
            let traces: Vec<_> = keys.iter().map(|k| postcard::to_stdvec(&store.load_trace(k).unwrap()).unwrap()).collect();
            (reads, cold.manifest().products, traces)
        };
        let (old, new) = (made(true), made(false));
        assert_eq!((old.0, new.0), (80, 40), "{step}");
        assert_eq!((old.1, old.2), (new.1, new.2), "{step}");
    }
}

/// A file edited between its hash and its use: the product is made from what was hashed, so the next bake sees the
/// edit. Read a second time, the product of the new text was recorded under the old text's hash.
#[test]
fn a_file_edited_after_its_hash_is_not_recorded_under_the_wrong_one() {
    for (twice, made) in [(false, "cba"), (true, "!cba")] {
        for step in ["turn", "turn.dynamic"] {
            let (_dir, store) = store();
            let disk = Disk { edited_after_hash: Some("!"), ..Disk::with([("f".to_owned(), b"abc".to_vec())], twice) };
            let digest = baker(&store, &Arc::new(disk)).product(&ProductKey::new(step, "f")).unwrap();
            assert_eq!(store.get(&digest).unwrap(), made.as_bytes(), "{step}, read twice: {twice}");
        }
    }
}

/// Bytes a build does not use go with the build, a hit's too, and all handovers together stay under the limit.
#[test]
fn held_bytes_are_bounded_and_let_go() {
    let (_dir, store) = store();
    let disk = Arc::new(Disk::with([("big".to_owned(), vec![7; 1 << 20])], false));
    let keys: Vec<ProductKey> = (0..500).map(|i| ProductKey::new("bystander", i.to_string())).collect();
    for _ in 0..2 {
        disk.memo.lock().unwrap().clear();
        let b = baker(&store, &disk);
        assert_eq!(b.bake(&keys).failures().count(), 0);
        assert_eq!(b.handed.load(Ordering::SeqCst), 0);
    }

    let held = AtomicU64::new(LIMIT_BYTES - 10);
    let (mut a, mut b) = (Handover::new(&held), Handover::new(&held));
    let fp = |t: &[u8]| Digest::of(t);
    a.keep("one", fp(b"123456"), b"123456".to_vec());
    b.keep("two", fp(b"123456"), b"123456".to_vec());
    assert!(b.take("two").is_none(), "over the limit: read again when used");
    a.keep("one", fp(b"other"), b"other".to_vec());
    assert_eq!(a.take("one"), Some((fp(b"123456"), b"123456".to_vec())), "the first bytes stay");
    b.keep("two", fp(b"1234567890"), b"1234567890".to_vec());
    assert_eq!(held.load(Ordering::SeqCst), LIMIT_BYTES);
    drop((a, b));
    assert_eq!(held.load(Ordering::SeqCst), LIMIT_BYTES - 10);
}

/// The end of a product, raw or compressed: recorded like a whole read, errors instead of panics when it is too short.
#[test]
fn a_products_tail_is_read_in_place() {
    struct Ends(bool);
    impl Step for Ends {
        fn id(&self) -> &'static str {
            "ends"
        }
        fn version(&self) -> u32 {
            1
        }
        fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
            if self.0 { Ok(cx.product_tail("raw", subject)?.last(3)?) } else { Ok(cx.product("raw", subject)?.split_off(7)) }
        }
    }
    struct Raw(bool);
    impl Step for Raw {
        fn id(&self) -> &'static str {
            "raw"
        }
        fn version(&self) -> u32 {
            1
        }
        fn run(&self, subject: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
            Ok(subject.as_bytes().to_vec())
        }
        fn compress(&self) -> bool {
            self.0
        }
    }
    let key = ProductKey::new("ends", "0123456xyz");
    let mut made = Vec::new();
    for (tail, compress) in [(false, false), (true, false), (true, true)] {
        let (dir, store) = store();
        let mut b = Baker::new(store.clone(), Arc::new(Disk::default()));
        b.register(Ends(tail)).register(Raw(compress));
        let digest = b.product(&key).unwrap();
        assert_eq!(store.get(&digest).unwrap(), b"xyz");
        made.push((digest, postcard::to_stdvec(&store.load_trace(&key).unwrap()).unwrap()));

        let raw = Digest::of(key.subject.as_bytes());
        let mut end = store.tail(&raw).unwrap();
        assert_eq!((end.object_len(), end.last(10).unwrap(), end.last(0).unwrap()), (10, b"0123456xyz".to_vec(), Vec::new()));
        assert!(end.last(11).is_err() && end.last(u64::MAX).is_err());
        // Damaged on disk: cut to its tag, an unknown tag, empty, gone.
        let hex = raw.hex();
        let file = dir.path().join("objects").join(&hex[..2]).join(&hex[2..]);
        let whole = std::fs::read(&file).unwrap();
        std::fs::write(&file, &whole[..1]).unwrap();
        assert!(store.tail(&raw).and_then(|mut t| t.last(1)).is_err());
        for damaged in [b"\xffrest".as_slice(), b""] {
            std::fs::write(&file, damaged).unwrap();
            assert!(store.tail(&raw).is_err());
        }
        std::fs::remove_file(&file).unwrap();
        assert!(store.tail(&raw).is_err());

        // Lost during a bake, before the tail is read: one more try stores it again.
        let raw = b.product(&ProductKey::new("raw", "0123456abc")).unwrap().hex();
        std::fs::remove_file(dir.path().join("objects").join(&raw[..2]).join(&raw[2..])).unwrap();
        assert_eq!(b.bake(&[ProductKey::new("ends", "0123456abc")]).failures().count(), 0);
    }
    assert!(made.iter().all(|m| *m == made[0]), "same bytes, same trace");
}
