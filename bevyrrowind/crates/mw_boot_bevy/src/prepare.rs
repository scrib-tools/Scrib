//! How a bake ([`crate::bake::run`]) tells how far it is and lets itself be stopped: the counts of a phase ([`counting`]), its
//! inputs that refuse once a stop is asked ([`Gate`]), and the error it then leaves with ([`Stopped`]).

use std::collections::BTreeSet;
use std::fmt;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use sf_bake::{BakeError, Baker, Digest, Inputs, ProductKey};
use sf_ui::progress::{Progress, StageNews};

/// How often a phase's products are counted.
const LOOK_EVERY: Duration = Duration::from_millis(100); // tunables: const (how often a count is read)

/// A bake that was asked to stop, and did: what it finished is kept, the profile's data is what it was before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped;

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("stopped; what is finished is kept")
    }
}

impl std::error::Error for Stopped {}

/// Inputs that refuse with an I/O error once a stop is asked, while they are [`Self::shut`]: the planner keeps no I/O error as
/// a product's result, so the next bake takes up what was refused.
pub struct Gate {
    inner: Arc<dyn Inputs>,
    progress: Progress,
    shut: AtomicBool,
}

impl Gate {
    #[must_use]
    pub fn new(inner: Arc<dyn Inputs>, progress: Progress) -> Self {
        Self { inner, progress, shut: AtomicBool::new(false) }
    }

    /// Whether a stop is answered here from now on.
    pub fn shut(&self, on: bool) {
        self.shut.store(on, Ordering::Relaxed);
    }

    fn pass(&self) -> Result<&dyn Inputs, BakeError> {
        if self.shut.load(Ordering::Relaxed) && self.progress.stopped() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, Stopped).into());
        }
        Ok(&*self.inner)
    }
}

impl Inputs for Gate {
    fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
        self.pass()?.file_fingerprint(path)
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        self.pass()?.read_file(path)
    }

    fn record_fingerprint(&self, kind: &str, id: &str) -> Result<Option<Digest>, BakeError> {
        self.pass()?.record_fingerprint(kind, id)
    }
}

/// Does `work`, which bakes `keys` with `baker`, and tells `progress` meanwhile how many products of their steps are done.
pub fn counting<T>(baker: &Baker, keys: &[ProductKey], progress: &Progress, work: impl FnOnce() -> T) -> T {
    let steps: BTreeSet<&str> = keys.iter().map(|k| k.step.as_str()).collect();
    let count = || {
        let stats = baker.step_stats();
        let of = stats.iter().filter(|(step, _)| steps.contains(**step));
        of.fold((0, 0), |(done, ready), (_, s)| (done + u64::from(s.hits + s.built + s.overrides + s.failed), ready + u64::from(s.hits)))
    };
    let before = count();
    thread::scope(|scope| {
        let (working, ended) = channel::<()>();
        scope.spawn(move || {
            let mut told = before;
            loop {
                let more = ended.recv_timeout(LOOK_EVERY) == Err(RecvTimeoutError::Timeout);
                let now = count();
                progress.add(now.0 - told.0);
                progress.reused(now.1 - told.1);
                told = now;
                if !more {
                    break;
                }
            }
        });
        let done = work();
        drop(working);
        done
    })
}

/// A [`Progress`] that prints a line as each phase begins and ends, for the command.
#[must_use]
pub fn printed() -> Progress {
    Progress::telling(|news| match news {
        StageNews::Began { id, total: 0 } => println!("[{id}]"),
        StageNews::Began { id, total } => println!("[{id}] {total}"),
        StageNews::Ended(s) if s.done > 0 => println!("[{}] {:.1} s, {} done, {} of them ready before", s.id, s.seconds, s.done, s.reused),
        StageNews::Ended(s) => println!("[{}] {:.1} s", s.id, s.seconds),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use sf_bake::{RunCx, Step, Store};

    use super::*;

    /// A sea of files: every one is there.
    struct Sea;

    impl Inputs for Sea {
        fn file_fingerprint(&self, path: &str) -> Result<Option<Digest>, BakeError> {
            Ok(Some(Digest::of(path.as_bytes())))
        }

        fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
            Ok(path.as_bytes().to_vec())
        }

        fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
            Ok(None)
        }
    }

    /// Reads its file; the third asks for a stop first.
    struct Net(Progress, Arc<AtomicU32>);

    impl Step for Net {
        fn id(&self) -> &'static str {
            "test.net"
        }

        fn version(&self) -> u32 {
            1
        }

        fn run(&self, subject: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
            if self.1.fetch_add(1, Ordering::SeqCst) == 2 {
                self.0.stop();
            }
            cx.read_file(subject)
        }
    }

    fn keys() -> Vec<ProductKey> {
        (0..200).map(|n| ProductKey::new("test.net", format!("fish{n}"))).collect()
    }

    fn baker(dir: &std::path::Path, progress: &Progress, shut: bool, stop: bool) -> Baker {
        let gate = Gate::new(Arc::new(Sea), progress.clone());
        gate.shut(shut);
        let mut baker = Baker::new(Store::open(dir).unwrap(), Arc::new(gate));
        baker.register(Net(if stop { progress.clone() } else { Progress::default() }, Arc::default()));
        baker
    }

    #[test]
    fn a_stop_inside_a_phase_keeps_what_was_done_and_the_next_bake_does_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let progress = Progress::default();
        let stopped = baker(dir.path(), &progress, true, true).bake(&keys());
        let failed = stopped.failures().count();
        assert!(failed > 0 && stopped.failures().all(|(_, e)| e.is_io()), "{failed}");
        let again = baker(dir.path(), &Progress::default(), true, false);
        let report = again.bake(&keys());
        assert_eq!(report.failures().count(), 0, "no refusal is kept as a result");
        assert_eq!(again.step_stats()["test.net"].hits as usize, keys().len() - failed, "what was done is found");
        // Where a step may swallow an error, a stop waits for the end of the phase.
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(baker(dir.path(), &Progress::default(), false, true).bake(&keys()).failures().count(), 0);
        assert_eq!(baker(dir.path(), &progress, false, true).bake(&keys()).failures().count(), 0);
    }

    #[test]
    fn a_phase_counts_its_products_and_what_was_ready() {
        let dir = tempfile::tempdir().unwrap();
        for ready in [0, 200] {
            let progress = Progress::default();
            progress.begin("nets", 200);
            let baker = baker(dir.path(), &progress, true, false);
            counting(&baker, &keys(), &progress, || baker.bake(&keys()));
            let stage = progress.snapshot().stage.unwrap();
            assert_eq!((stage.done, stage.reused), (200, ready));
        }
    }
}
