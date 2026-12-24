//! What the store says each step holds, and what that look costs.

use std::time::Instant;

use rayon::prelude::*;

use crate::{Digest, Manifest, ProductKey, StepSize, Store};

fn listed(products: impl IntoIterator<Item = (&'static str, String, Digest)>) -> Manifest {
    Manifest { products: products.into_iter().map(|(step, subject, digest)| (ProductKey::new(step, subject), digest)).collect() }
}

#[test]
fn a_step_holds_the_files_of_its_products_and_a_shared_one_once_in_each() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let put = |bytes: &[u8]| store.put(bytes, false).unwrap();
    let (hull, oar, rope) = (put(&[1; 100]), put(&[2; 40]), put(&[3; 7]));
    let gone = Digest::of(b"sunk");
    let of = |step, subject: &str, digest| (step, subject.to_owned(), digest);
    let manifest = listed([
        of("boat", "hull", hull),
        of("boat", "oar", oar),
        of("boat", "other oar", oar),
        of("boat", "anchor", gone),
        of("net", "rope", rope),
        of("net", "oar", oar),
        of("sunk", "all of it", gone),
    ]);
    let length = |digest: &Digest| std::fs::metadata(dir.path().join("objects").join(&digest.hex()[..2]).join(&digest.hex()[2..])).unwrap().len();
    let sizes = store.sizes(&manifest);
    assert_eq!(sizes.get("boat"), Some(&StepSize { products: 3, bytes: length(&hull) + length(&oar) }));
    assert_eq!(sizes.get("net"), Some(&StepSize { products: 2, bytes: length(&rope) + length(&oar) }));
    assert_eq!(sizes.get("sunk"), None, "nothing of it is there");
    assert_eq!(store.sizes(&Manifest::default()).len(), 0);
}

#[test]
#[ignore = "measurement: the sizes of a store of 100,000 small objects"]
fn measure_the_sizes_of_a_hundred_thousand_objects() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let steps = ["boat", "net", "oar", "rope", "sail"];
    let made: Vec<(&'static str, String, Digest)> = (0..100_000_u32)
        .into_par_iter()
        .map(|n| (steps[n as usize % steps.len()], format!("thing {n}"), store.put(&n.to_le_bytes().repeat(8), false).unwrap()))
        .collect();
    store.save_manifest("p", &listed(made)).unwrap();
    for look in ["first", "second", "third"] {
        let store = Store::open(dir.path()).unwrap();
        let start = Instant::now();
        let manifest = store.load_manifest("p").unwrap();
        let read = start.elapsed();
        let sizes = store.sizes(&manifest);
        println!("{look} look: manifest {read:.1?}, with the sizes {:.1?}, {} threads", start.elapsed(), rayon::current_num_threads());
        assert_eq!(sizes.values().map(|s| s.products).sum::<u64>(), 100_000);
    }
}
