//! A finished bake feeding a later session ([`Baker::pin`]): `text` products come from the bake, `shout` runs over them.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::*;

type Runs = Arc<AtomicUsize>;
/// What the made-up source says, by name.
type Texts = Arc<Mutex<BTreeMap<String, String>>>;

/// The bake's own step: the text of its subject.
struct Text(Texts, Runs);
impl Step for Text {
    fn id(&self) -> &'static str {
        "text"
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        cx.param("text", self.0.lock().unwrap().get(subject).cloned().unwrap_or_default());
        Ok(())
    }
    fn run(&self, subject: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        self.1.fetch_add(1, Ordering::SeqCst);
        let texts = self.0.lock().unwrap();
        texts.get(subject).map(|t| t.clone().into_bytes()).ok_or_else(|| BakeError::Other(format!("no text {subject}")))
    }
}

/// Upper-cases `head+tail`: the head is planned, the tail read while running.
struct Shout(Runs);
impl Step for Shout {
    fn id(&self) -> &'static str {
        "shout"
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, subject: &str, cx: &mut PlanCx) -> Result<(), BakeError> {
        cx.product("text", subject.split('+').next().unwrap());
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let mut out = Vec::new();
        for part in subject.split('+') {
            cx.product_digest("text", part)?;
            out.extend(cx.product("text", part)?.to_ascii_uppercase());
        }
        Ok(out)
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    texts: Texts,
    text: Runs,
    shout: Runs,
}

fn shout(subject: &str) -> ProductKey {
    ProductKey::new("shout", subject)
}

fn text(subject: &str) -> ProductKey {
    ProductKey::new("text", subject)
}

impl Fixture {
    fn new() -> Self {
        let texts = ["a", "b", "c"].map(|t| (t.to_owned(), format!("{t} text ")));
        Self {
            dir: tempfile::tempdir().unwrap(),
            texts: Arc::new(Mutex::new(BTreeMap::from(texts))),
            text: Runs::default(),
            shout: Runs::default(),
        }
    }

    fn path(&self, store: &str) -> std::path::PathBuf {
        self.dir.path().join(store)
    }

    fn store(&self, store: &str) -> Store {
        Store::open(self.path(store)).unwrap()
    }

    /// The bake's process: every text, and `more`.
    fn bake(&self, more: &[ProductKey]) -> Arc<Manifest> {
        let mut baker = Baker::new(self.store("bake"), Arc::new(NoInputs));
        baker.register(Text(self.texts.clone(), self.text.clone())).register(Shout(self.shout.clone()));
        let texts: Vec<_> = self.texts.lock().unwrap().keys().map(|t| text(t)).collect();
        // The texts first: a tail read while its text is still in the making would make it twice.
        for keys in [&texts[..], more] {
            assert_eq!(baker.bake(keys).failures().count(), 0);
        }
        Arc::new(baker.manifest())
    }

    /// The later process: `shout` alone, over that bake, into a store of its own.
    fn live(&self, bake: &Arc<Manifest>) -> Baker {
        let mut baker = Baker::new(self.store("live"), Arc::new(NoInputs));
        baker.register(Shout(self.shout.clone())).pin(["text"], bake.clone(), self.store("bake"));
        baker
    }
}

fn runs(r: &Runs) -> usize {
    r.swap(0, Ordering::SeqCst)
}

/// Every file under `dir` and what is in it.
fn files(dir: &Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap().map(Result::unwrap) {
        if entry.file_type().unwrap().is_dir() {
            out.extend(files(&entry.path()));
        } else {
            out.insert(entry.path(), fs::read(entry.path()).unwrap());
        }
    }
    out
}

#[test]
fn a_pinned_product_is_read_and_never_made() {
    let f = Fixture::new();
    let bake = f.bake(&[shout("a+b")]);
    assert_eq!((runs(&f.text), runs(&f.shout)), (3, 1));

    let live = f.live(&bake);
    let (digest, outcome) = live.product_inline(&shout("a+b")).unwrap();
    assert_eq!(live.store().get(&digest).unwrap(), b"A TEXT B TEXT ");
    assert_eq!(outcome, Outcome::Built);
    assert_eq!(bake.get("shout", "a+b"), Some(digest), "the same bytes as in the bake");
    assert_eq!((runs(&f.text), runs(&f.shout)), (0, 1));
    // The scheduler takes the same way, and a pinned product itself can be asked for.
    let report = live.bake(&[shout("c"), text("a")]);
    assert_eq!(report.failures().count(), 0);
    assert_eq!((runs(&f.text), runs(&f.shout)), (0, 1));
    // Its own products are its own: the bake's are in neither its manifest nor its store.
    assert_eq!(live.manifest().products.into_keys().collect::<Vec<_>>(), [shout("a+b"), shout("c")]);
    assert!(!live.store().contains(&bake.get("text", "a").unwrap()));
    assert_eq!(live.step_stats().into_keys().collect::<Vec<_>>(), ["shout"]);
}

#[test]
fn a_pin_wins_over_a_registered_step_and_the_last_pin_counts() {
    let f = Fixture::new();
    let bake = f.bake(&[]);
    runs(&f.text);
    let mut live = f.live(&bake);
    live.register(Text(f.texts.clone(), f.text.clone()));
    live.product_inline(&shout("a")).unwrap();
    assert_eq!(runs(&f.text), 0);
    live.pin(["text"], Arc::new(Manifest::default()), f.store("bake"));
    assert!(matches!(live.product(&text("a")), Err(BakeError::NotInBake(k)) if k == text("a")));
}

#[test]
fn a_product_the_bake_does_not_have_is_named() {
    let f = Fixture::new();
    let bake = f.bake(&[]);
    let live = f.live(&bake);
    for (subject, missing) in [("x", "x"), ("a+y", "y")] {
        let error = live.product(&shout(subject)).unwrap_err();
        assert!(error.is_failure());
        let said = error.to_string();
        assert!(said.ends_with(&format!("text({missing}), which is not in the finished bake")), "{said}");
        assert_eq!(live.cached(&shout(subject)), None);
    }
    // In the manifest, but its object is gone: also named, and not an answer for good.
    let object = bake.get("text", "b").unwrap().hex();
    fs::remove_file(f.path("bake").join("objects").join(&object[..2]).join(&object[2..])).unwrap();
    let error = live.product_inline(&shout("b")).unwrap_err();
    assert!(!error.is_failure());
    assert!(error.to_string().contains("text(b) of the finished bake"), "{error}");
    assert_eq!(live.product(&shout("a")).ok(), live.cached(&shout("a")), "the others go on");
}

#[test]
fn what_was_made_is_a_hit_until_a_pinned_product_changes() {
    let f = Fixture::new();
    let bake = f.bake(&[]);
    let keys = [shout("a"), shout("a+b"), shout("c+b")];
    assert!(keys.iter().all(|k| f.live(&bake).cached(k).is_none()));
    let first = f.live(&bake).bake(&keys);
    assert_eq!(runs(&f.shout), 3);

    let again = f.live(&bake);
    for (key, made) in &first.products {
        assert_eq!(again.cached(key), made.as_ref().ok().copied());
        assert_eq!(again.product_inline(key).unwrap(), (*made.as_ref().unwrap(), Outcome::Hit));
    }
    assert_eq!((runs(&f.shout), again.step_stats()["shout"].hits), (0, 3));

    f.texts.lock().unwrap().insert("b".into(), "new ".into());
    let live = f.live(&f.bake(&[]));
    let built: Vec<bool> = keys.iter().map(|k| live.product_inline(k).unwrap().1 == Outcome::Built).collect();
    assert_eq!(built, [false, true, true], "only what read the changed text");
    assert_eq!(live.store().get(&live.cached(&keys[2]).unwrap()).unwrap(), b"C TEXT NEW ");
}

#[test]
fn a_passing_fault_is_asked_again_after_forget() {
    let f = Fixture::new();
    let bake = f.bake(&[]);
    let live = f.live(&bake);
    let object = bake.get("text", "a").unwrap().hex();
    let file = f.path("bake").join("objects").join(&object[..2]).join(&object[2..]);
    let bytes = fs::read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    assert!(live.product_inline(&shout("a")).is_err());
    fs::write(&file, bytes).unwrap();
    assert!(live.product_inline(&shout("a")).is_err(), "a session remembers its errors");
    live.forget(&shout("a"));
    assert_eq!(live.product_inline(&shout("a")).unwrap().1, Outcome::Built);
}

#[test]
fn two_processes_stores_do_not_disturb_each_other() {
    let f = Fixture::new();
    let bake = f.bake(&[shout("a")]);
    let before = files(&f.path("bake"));
    let live = f.live(&bake);
    live.product_inline(&shout("a")).unwrap();
    live.product_inline(&shout("a+b")).unwrap();
    assert_eq!(files(&f.path("bake")), before, "the finished bake is only read");

    // The bake runs again, with a change, while the live session is open: each goes on with its own.
    f.texts.lock().unwrap().insert("c".into(), "other ".into());
    let newer = f.bake(&[shout("a"), shout("c")]);
    runs(&f.shout);
    let old = live.product_inline(&shout("c")).unwrap().0;
    assert_eq!(live.store().get(&old).unwrap(), b"C TEXT ", "the bake it was opened with");
    assert_eq!(f.bake(&[shout("a"), shout("c")]), newer);
    assert_eq!(runs(&f.shout), 1, "and the bake's own products are still hits");

    // Two live processes over one live store: both write, the next one finds what either made.
    let other = f.live(&newer);
    other.product_inline(&shout("b")).unwrap();
    live.product_inline(&shout("b+a")).unwrap();
    other.product_inline(&shout("a+a")).unwrap();
    let next = f.live(&newer);
    assert!(["b", "b+a", "a+a"].iter().all(|s| next.cached(&shout(s)).is_some()));
}

#[test]
fn threads_asking_at_once_all_get_the_product() {
    let f = Fixture::new();
    let live = f.live(&f.bake(&[]));
    let ask = || ["a", "b", "a+b", "b+c"].map(|s| live.product_inline(&shout(s)).unwrap().0);
    let got = std::thread::scope(|s| {
        let threads: Vec<_> = (0..4).map(|_| s.spawn(ask)).collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect::<Vec<_>>()
    });
    assert!(got.iter().all(|g| *g == got[0]));
    let sizes = got[0].map(|d| live.store().get(&d).unwrap().len());
    assert_eq!(sizes, [7, 7, 14, 14]);
}

/// The last bytes of a product, read in place, and the whole of it through the reader for many.
struct Last;
impl Step for Last {
    fn id(&self) -> &'static str {
        "last"
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, _: &str, _: &mut PlanCx) -> Result<(), BakeError> {
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let mut out = cx.product_tail("text", subject)?.last(5)?;
        let digest = cx.product_digest("text", subject)?;
        out.extend(cx.product_reader().get(&digest)?);
        Ok(out)
    }
}

#[test]
fn every_way_to_read_a_pinned_product_asks_the_finished_bake() {
    let f = Fixture::new();
    let bake = f.bake(&[]);
    let mut live = f.live(&bake);
    live.register(Last);
    let (digest, _) = live.product_inline(&ProductKey::new("last", "a")).unwrap();
    assert_eq!(live.store().get(&digest).unwrap(), b"text a text ");
}

/// A shared decode ([`Decoded`]) reads a pinned product from the bake that made it, as [`RunCx::product`] does.
#[test]
fn a_shared_decode_reads_the_pinned_bake() {
    let f = Fixture::new();
    let live = f.live(&f.bake(&[]));
    let texts = Decoded::<String>::new(1 << 10);
    let got = texts.read(&mut &live, ("text", "a"), |b| Ok((String::from_utf8(b.to_vec()).unwrap(), b.len())));
    assert_eq!(got.unwrap().as_str(), "a text ");
}
