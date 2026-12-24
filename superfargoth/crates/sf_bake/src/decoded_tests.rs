use std::sync::atomic::AtomicBool;

use super::*;
use crate::{Input, Inputs, Step, Store};

#[test]
fn evicts_least_recently_used_past_its_budget() {
    let d = |i: u8| Digest([i; 32]);
    let cache: Decoded<u8> = Decoded::new(10);
    cache.insert(d(1), Arc::new(1), 4);
    cache.insert(d(2), Arc::new(2), 4);
    assert_eq!(cache.get(&d(1)).as_deref(), Some(&1)); // 1 is now the most recent
    cache.insert(d(3), Arc::new(3), 4); // 12 > 10: evicts 2
    assert!(cache.contains(&d(1)) && !cache.contains(&d(2)) && cache.contains(&d(3)));
    cache.insert(d(3), Arc::new(3), 5); // again: its old size is given back
    assert_eq!(cache.bytes(), 9);
    cache.insert(d(4), Arc::new(4), 20); // over budget alone: keeps only itself
    assert!(!cache.contains(&d(1)) && !cache.contains(&d(3)) && cache.contains(&d(4)));
    assert_eq!(cache.bytes(), 20);
    cache.clear();
    assert!(cache.get(&d(4)).is_none());
    assert_eq!(cache.bytes(), 0);
}

struct Files(Mutex<HashMap<String, Vec<u8>>>);

impl Inputs for Files {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        Ok(self.0.lock().unwrap().get(path).map(|b| Digest::of(b)))
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        self.0
            .lock()
            .unwrap()
            .get(path)
            .cloned()
            .ok_or_else(|| BakeError::MissingInput(Input::File(path.into())))
    }
    fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}

/// `src`: the file named by the subject.
struct Source;

impl Step for Source {
    fn id(&self) -> &'static str {
        "src"
    }
    fn version(&self) -> u32 {
        1
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        cx.read_file(subject)
    }
}

struct Texts(Decoded<String>);

impl Default for Texts {
    fn default() -> Self {
        Self(Decoded::new(1 << 10))
    }
}

/// `join`: the products `src` of the names in its subject, one after the other; `a` is planned when the subject starts with `!`.
struct Join {
    shared: bool,
}

impl Step for Join {
    fn id(&self) -> &'static str {
        "join"
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, subject: &str, cx: &mut crate::PlanCx) -> Result<(), BakeError> {
        if subject.starts_with('!') {
            cx.product("src", "a");
        }
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        let mut out = String::new();
        for name in subject.trim_start_matches('!').split('+') {
            if self.shared {
                let texts = cx.shared::<Texts>();
                let text = texts.0.read(cx, ("src", name), |b| {
                    String::from_utf8(b.to_vec())
                        .map(|s| (s, b.len()))
                        .map_err(|e| e.to_string())
                })?;
                out += &text;
            } else {
                out += &String::from_utf8(cx.product("src", name)?)
                    .map_err(|e| BakeError::step(&ProductKey::new("src", name), e))?;
            }
        }
        Ok(out.into_bytes())
    }
}

const SUBJECTS: [&str; 5] = ["a+b", "b+a", "a+a+c", "!a+b", "bad+a"];

type Results = Vec<(Result<Vec<u8>, String>, Option<Vec<(Input, Digest)>>)>;

/// The products, or their errors, and what their traces recorded.
fn joined(shared: bool, files: &Arc<Files>) -> (tempfile::TempDir, Results, DecodeStats) {
    let dir = tempfile::tempdir().unwrap();
    let mut baker = Baker::new(Store::open(dir.path()).unwrap(), files.clone());
    baker.register(Source).register(Join { shared });
    let out = SUBJECTS
        .iter()
        .map(|s| {
            let key = ProductKey::new("join", *s);
            let product = baker
                .product(&key)
                .map(|d| baker.store().get(&d).unwrap())
                .map_err(|e| format!("{e} {e:?}"));
            (product, baker.store().load_trace(&key).map(|t| t.dynamic))
        })
        .collect();
    let stats = baker.shared::<Texts>().0.stats();
    (dir, out, stats)
}

#[test]
fn a_shared_copy_is_recorded_and_refused_like_a_read_one() {
    let file = |name: &str, text: &[u8]| (name.to_owned(), text.to_vec());
    let files = Arc::new(Files(Mutex::new(HashMap::from([
        file("a", b"1"),
        file("b", b"2"),
        file("c", b"3"),
        file("bad", &[0xff]),
    ]))));
    let (_old, plain, none) = joined(false, &files);
    let (dir, shared, stats) = joined(true, &files);
    assert_eq!(
        plain, shared,
        "the same products, errors and recorded inputs"
    );
    assert_eq!(none.reads, 0);
    assert_eq!(
        (stats.reads, stats.decoded),
        (10, 3),
        "ten reads, each product decoded once, the broken one never kept"
    );
    assert_eq!(
        shared[1].1.as_ref().unwrap().len(),
        2,
        "both inputs of a product that read none itself"
    );

    // A new session after `b` changed: what shared its copy is made again, and only that.
    files.0.lock().unwrap().insert("b".into(), b"9".to_vec());
    let mut again = Baker::new(Store::open(dir.path()).unwrap(), files);
    again.register(Source).register(Join { shared: true });
    let keys: Vec<ProductKey> = SUBJECTS[..4]
        .iter()
        .map(|s| ProductKey::new("join", *s))
        .collect();
    let report = again.bake(&keys);
    let read = |i: usize| {
        again
            .store()
            .get(report.products[i].1.as_ref().unwrap())
            .unwrap()
    };
    assert_eq!(
        (read(0), read(1), read(2), read(3)),
        (
            b"19".to_vec(),
            b"91".to_vec(),
            b"113".to_vec(),
            b"19".to_vec()
        )
    );
    assert_eq!(
        (report.steps["join"].built, report.steps["join"].hits),
        (3, 1)
    );
}

#[test]
fn a_baker_shares_one_value_per_type_until_it_drops_them() {
    let dir = tempfile::tempdir().unwrap();
    let mut baker = &Baker::new(
        Store::open(dir.path()).unwrap(),
        Arc::new(Files(Mutex::default())),
    );
    let first = baker.shared::<AtomicBool>();
    first.store(true, Ordering::Relaxed);
    baker.shared::<Texts>();
    assert!(baker.shared::<AtomicBool>().load(Ordering::Relaxed));
    baker.drop_shared();
    assert!(
        !baker.shared::<AtomicBool>().load(Ordering::Relaxed),
        "a new one"
    );
    assert_eq!(
        Arc::strong_count(&first),
        1,
        "the baker holds the old one no longer"
    );
    assert!(baker.product_digest("nothing", "x").is_err());
}
