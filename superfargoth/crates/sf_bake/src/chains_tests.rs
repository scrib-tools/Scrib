//! [`run_chains`]: the order, the limit, what waits and what a panic leaves.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// Six chains that note when they start and end and how many ran beside them; `burst` panics in the second.
fn six(limit: usize, burst: bool) -> (thread::Result<Vec<usize>>, Vec<String>, usize) {
    const AFTER: [(&str, &[&str]); 6] = [("a", &[]), ("b", &["a"]), ("c", &[]), ("d", &["b"]), ("e", &[]), ("f", &["a", "c"])];
    let (log, now, most) = (Mutex::new(Vec::new()), AtomicUsize::new(0), AtomicUsize::new(0));
    let chains = AFTER.iter().enumerate().map(|(i, &(name, after))| {
        let (log, now, most) = (&log, &now, &most);
        Chain::new(name, after, move || {
            log.lock().unwrap().push(format!("{name} starts"));
            most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            // The first one holds on until another runs beside it: on a busy machine a thread may take longer to start than all six last.
            let begun = Instant::now();
            while name == "a" && limit > 1 && most.load(Ordering::SeqCst) < 2 && begun.elapsed() < Duration::from_secs(30) {
                thread::sleep(Duration::from_millis(1));
            }
            thread::sleep(Duration::from_millis(5 * (6 - i as u64)));
            now.fetch_sub(1, Ordering::SeqCst);
            log.lock().unwrap().push(format!("{name} ends"));
            assert!(!(burst && name == "b"), "burst");
            i * 10
        })
    });
    let ran = catch_unwind(AssertUnwindSafe(|| run_chains(limit, chains.collect()).0));
    (ran, log.into_inner().unwrap(), most.into_inner())
}

#[test]
fn any_limit_gives_the_same_results_in_the_same_order() {
    let (one, log, most) = six(1, false);
    let (order, expected): (String, Vec<usize>) = (log.concat(), (0..6).map(|i| i * 10).collect());
    assert_eq!(order, ["a", "b", "c", "d", "e", "f"].map(|n| format!("{n} starts{n} ends")).concat(), "one after another, as listed");
    assert_eq!((one.unwrap(), most), (expected.clone(), 1));
    for limit in [2, 3, 16] {
        let (many, log, most) = six(limit, false);
        assert_eq!(many.unwrap(), expected);
        assert!(most > 1 && most <= limit, "{most} at once under {limit}");
        let at = |what: &str| log.iter().position(|l| l == what).unwrap();
        for (first, then) in [("a", "b"), ("b", "d"), ("a", "f"), ("c", "f")] {
            assert!(at(&format!("{first} ends")) < at(&format!("{then} starts")), "{then} waits for {first}: {log:?}");
        }
    }
}

#[test]
fn a_panic_goes_on_after_the_others_ended() {
    for limit in [1, 4] {
        let (ran, log, _) = six(limit, true);
        assert_eq!(ran.unwrap_err().downcast_ref::<&str>(), Some(&"burst"));
        for name in ["a", "c", "e", "f"] {
            assert!(log.contains(&format!("{name} ends")), "{name} ended: {log:?}");
        }
        assert!(!log.contains(&"d starts".to_owned()), "d reads what b did not finish");
    }
}

#[test]
fn the_times_say_what_overlapped() {
    let ((), times) = {
        let (_, t) = run_chains(2, vec![Chain::new("ground", &[], || ()), Chain::new("nav", &["ground"], || ())]);
        ((), t)
    };
    assert!(times.chains[0].end <= times.chains[1].start && times.chains[1].end <= times.wall);
    let s = Duration::from_secs;
    let chains = vec![ChainTime { name: "ground", start: s(0), end: s(9) }, ChainTime { name: "nav", start: s(9), end: s(30) }];
    assert_eq!(ChainTimes { limit: 2, wall: s(30), chains }.to_string(), "30.0 s: ground 9.0 (from 0.0), nav 21.0 (from 9.0)");
}
