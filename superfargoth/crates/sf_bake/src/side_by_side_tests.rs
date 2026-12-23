//! Chains of steps on several handles of one baker at once: the same products, failures and session as one after another.

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::AtomicU32;
use std::thread;

use super::*;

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

/// Reads `common/<n % 4>` and hashes a little in parallel. `bad` is refused, `burst` panics, `lost` meets a broken disk
/// `faults` times.
struct Mix {
    id: &'static str,
    faults: AtomicU32,
}
impl Step for Mix {
    fn id(&self) -> &'static str {
        self.id
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, _: &str, _: &mut PlanCx) -> Result<(), BakeError> {
        Ok(())
    }
    fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        match subject {
            "bad" => return Err(BakeError::Other("refused".into())),
            "burst" => panic!("burst"),
            "lost" if self.faults.fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1)).is_ok() => {
                return Err(io::Error::other("disk").into());
            }
            _ => {}
        }
        let mut out = Vec::new();
        if self.id != "common" {
            out = cx.product("common", &(subject.len() % 4).to_string())?;
        }
        let parts: Vec<Digest> = (0..8u32).into_par_iter().map(|i| Digest::of(format!("{subject}{i}").as_bytes())).collect();
        out.extend(parts.iter().flat_map(|d| d.0));
        Ok(out)
    }
}

fn keys(step: &str, odd: &[&str]) -> Vec<ProductKey> {
    (0..40).map(|i| "x".repeat(i)).chain(odd.iter().map(|&s| s.to_owned())).map(|s| ProductKey::new(step, s)).collect()
}

/// A chain registers its own step late, as the game's do, and bakes it twice.
fn chain(baker: &Baker, id: &'static str, faults: u32, odd: &[&str]) -> Vec<String> {
    let mut baker = baker.clone();
    baker.register(Mix { id, faults: AtomicU32::new(faults) });
    let report = baker.bake(&keys(id, odd));
    report.failures().map(|(k, e)| format!("{k}: {e}")).collect()
}

/// The chains' reported failures, the manifest and the session's failures.
type Outcome3 = (Vec<Vec<String>>, Manifest, Vec<String>);

fn all(together: bool, lost: u32) -> Outcome3 {
    let dir = tempfile::tempdir().unwrap();
    let mut baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(NoInputs));
    baker.register(Mix { id: "common", faults: AtomicU32::new(0) });
    let work: [(&'static str, u32, &[&str]); 3] = [("a", lost, &["lost", "bad"]), ("b", 1, &["lost"]), ("c", 0, &["burst"])];
    let said = if together {
        thread::scope(|s| {
            let started = work.map(|(id, faults, odd)| s.spawn({
                let baker = &baker;
                move || chain(baker, id, faults, odd)
            }));
            started.into_iter().map(|t| t.join().unwrap()).collect()
        })
    } else {
        work.iter().map(|&(id, faults, odd)| chain(&baker, id, faults, odd)).collect()
    };
    for digest in baker.manifest().products.values() {
        assert!(baker.store().get(digest).is_ok(), "every listed object is there");
    }
    (said, baker.manifest(), baker.failures().iter().map(|(k, e)| format!("{k}: {e}")).collect())
}

#[test]
fn chains_side_by_side_make_and_say_what_they_do_one_after_another() {
    // `lost` twice: chain a gives up on it, while b's own retry forgets what the store failed: b's alone.
    for lost in [1, 2] {
        let apart = all(false, lost);
        assert_eq!(apart.0[0].len(), lost as usize, "{:?}", apart.0);
        assert_eq!((apart.0[1].len(), apart.0[2].len()), (0, 1), "b's second try works; the panic is c's product alone");
        assert_eq!(apart.2.len(), lost as usize + 1, "another chain's retry forgets none of a's failures: {:?}", apart.2);
        for _ in 0..60 {
            assert_eq!(all(true, lost), apart);
        }
    }
}

#[test]
fn a_chain_that_panics_surfaces_after_the_others_ended() {
    let dir = tempfile::tempdir().unwrap();
    let mut baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(NoInputs));
    baker.register(Mix { id: "common", faults: AtomicU32::new(0) });
    let ended = catch_unwind(AssertUnwindSafe(|| {
        thread::scope(|s| {
            s.spawn(|| chain(&baker, "a", 0, &[]));
            s.spawn(|| panic!("the chain's own code"));
        });
    }));
    assert!(ended.is_err());
    assert_eq!(baker.manifest().products.keys().filter(|k| k.step == "a").count(), 40);
}

/// Works or waits for the milliseconds its subject names (`<ms>/<n>`).
struct Take(&'static str, fn(Duration));
impl Step for Take {
    fn id(&self) -> &'static str {
        self.0
    }
    fn version(&self) -> u32 {
        1
    }
    fn plan(&self, _: &str, _: &mut PlanCx) -> Result<(), BakeError> {
        Ok(())
    }
    fn run(&self, subject: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        self.1(Duration::from_millis(subject.split('/').next().unwrap().parse().unwrap()));
        Ok(Vec::new())
    }
}

fn busy(d: Duration) {
    let t = Instant::now();
    while t.elapsed() < d {
        std::hint::spin_loop();
    }
}

#[test]
#[ignore = "measurement: wall time of two chains one after another and side by side"]
fn what_two_chains_gain() {
    // Milliseconds of work on the chain's own thread, then products of so many milliseconds each.
    type Chain = (u64, Vec<u64>, fn(Duration));
    let wide = || -> Chain { (0, vec![10; 200], busy) };
    let pairs: [(&str, Chain, Chain); 4] = [
        ("parallel + parallel", wide(), wide()),
        ("0.5 s serial first + parallel", (500, vec![10; 100], busy), wide()),
        ("one product of 0.5 s last + parallel", (0, [vec![10; 100], vec![500]].concat(), busy), wide()),
        ("products that wait (disk) + parallel", (0, vec![10; 200], thread::sleep), wide()),
    ];
    println!("{} threads; median of 7 runs, then the spread", rayon::current_num_threads());
    for (name, one, two) in &pairs {
        let run = |together: bool| {
            let dir = tempfile::tempdir().unwrap();
            let baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(NoInputs));
            let part = |id: &'static str, (serial, products, how): &Chain| {
                let mut baker = baker.clone();
                busy(Duration::from_millis(*serial));
                baker.register(Take(id, *how));
                baker.bake(&products.iter().enumerate().map(|(i, ms)| ProductKey::new(id, format!("{ms}/{i}"))).collect::<Vec<_>>());
            };
            let t = Instant::now();
            if together {
                thread::scope(|s| {
                    s.spawn(|| part("one", one));
                    part("two", two);
                });
            } else {
                part("one", one);
                part("two", two);
            }
            t.elapsed().as_secs_f64()
        };
        let mut times = [Vec::new(), Vec::new()];
        for i in 0..14 {
            times[i % 2].push(run(i % 2 == 1));
        }
        for t in &mut times {
            t.sort_by(f64::total_cmp);
        }
        let [a, b] = times.map(|t| format!("{:.2} s ({:.2}-{:.2})", t[3], t[0], t[6]));
        println!("{name}: apart {a}, side by side {b}");
    }
}
