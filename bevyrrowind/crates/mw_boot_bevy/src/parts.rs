//! What a bake ([`crate::bake::run`]) tells of the parts the start page lists: when the work of each ran, what could not be made, and
//! how large its products are. Which part has which work and which steps is said in `records/setup_steps.ron`, under the names used here.

use std::collections::BTreeMap;
use std::fmt::Display;

use sf_bake::{Baker, Manifest, ProductKey, Store};
use sf_ui::progress::Progress;
use sf_ui::setup_parts::{Stock, Stocks};

/// Tells `progress` of the work done with `baker`.
#[derive(Clone, Copy)]
pub struct Telling<'a> {
    pub progress: &'a Progress,
    pub baker: &'a Baker,
}

impl Telling<'_> {
    /// Does `work` and says when it began and ended, as work `id`. One that panics never ends: why the bake broke off is then told on it.
    pub fn during<T>(&self, id: &str, work: impl FnOnce() -> T) -> T {
        self.progress.begin_work(id);
        let done = work();
        self.progress.end_work(id);
        done
    }

    /// As [`Self::during`], unless `id` is left for later: then nothing ([`Progress::wants`]).
    pub fn unless_left<T>(&self, id: &str, work: impl FnOnce() -> T) -> Option<T> {
        self.progress.wants(id).then(|| self.during(id, work))
    }

    /// `failures` of work `id`, each on its step, by what it could not be made from ([`cause`]). Where the baker has no such step (what a step would have read did not open), on the work.
    pub fn failed<'f, E: Display + 'f>(&self, id: &str, failures: impl IntoIterator<Item = (&'f ProductKey, &'f E)>) {
        let steps = self.baker.step_ids();
        for (key, error) in failures {
            let step = if steps.contains(&key.step.as_str()) { &key.step } else { id };
            let error = error.to_string();
            let cause = cause(&error);
            self.lines(step, [(if cause.contains(&key.subject) { "" } else { &key.subject }, &cause)]);
        }
    }

    /// What failed of `step` (or a work's id), as (subject, why). Once a stop is asked nothing is told: what fails from then on may
    /// be the stop's own refusal ([`crate::prepare::Gate`]), and work that ends then does not count as whole.
    pub fn lines<'f, E: Display + 'f>(&self, step: &str, failures: impl IntoIterator<Item = (&'f str, &'f E)>) {
        if self.progress.stopped() {
            return;
        }
        for (subject, error) in failures {
            let line = if subject.is_empty() { error.to_string() } else { format!("{subject}: {error}") };
            self.progress.failed(step, line);
        }
    }
}

/// The end of a chain of products that need each other (`a(x) needs b(y) needs why`), as [`sf_bake::BakeError`] writes it.
fn cause(error: &str) -> &str {
    error.rsplit_once(") needs ").map_or(error, |(_, cause)| cause)
}

/// The two halves of each pair, as [`Telling::failed`] takes them.
pub fn each<K, E>(failures: &[(K, E)]) -> impl Iterator<Item = (&K, &E)> {
    failures.iter().map(|(key, error)| (key, error))
}

/// What the store holds of each step of `manifest`: files' lengths, none opened ([`Store::sizes`]). What two parts share is in both.
#[must_use]
pub fn stocks(store: &Store, manifest: &Manifest) -> Stocks {
    let sizes: BTreeMap<_, _> = store.sizes(manifest);
    sizes.into_iter().map(|(step, size)| (step, Stock { count: size.products, bytes: size.bytes })).collect()
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::Arc;

    use sf_bake::{BakeError, NoInputs, RunCx, Step};

    use super::*;

    /// Needs a rope; there is none.
    struct Net;

    impl Step for Net {
        fn id(&self) -> &'static str {
            "test.net"
        }

        fn version(&self) -> u32 {
            1
        }

        fn run(&self, _: &str, cx: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
            cx.product("test.rope", "hemp")
        }
    }

    #[test]
    fn a_failure_goes_to_its_step_or_to_the_work_and_says_the_cause_once() {
        let dir = tempfile::tempdir().unwrap();
        let progress = Progress::default();
        let mut baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(NoInputs));
        baker.register(Net);
        let tell = Telling { progress: &progress, baker: &baker };
        tell.failed("fishing", baker.bake(&[ProductKey::new("test.net", "cod")]).failures());
        tell.failed("fishing", each(&[(ProductKey::new("a file", ""), "not found"), (ProductKey::new("a file", "bait"), "no bait")]));
        let told: Vec<_> = progress.failures().into_iter().map(|f| (f.step, f.line)).collect();
        let line = |step: &str, line: &str| (step.to_owned(), line.to_owned());
        let rope = line("test.net", "cod: no step named \"test.rope\" is registered");
        assert_eq!(told, [rope, line("fishing", "not found"), line("fishing", "no bait")]);
        progress.stop();
        tell.failed("fishing", each(&[(ProductKey::new("test.net", "eel"), "stopped")]));
        assert_eq!(progress.failures().len(), 3);
    }

    #[test]
    fn work_that_breaks_off_stays_open_and_work_that_ends_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let progress = Progress::default();
        let baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(NoInputs));
        let tell = Telling { progress: &progress, baker: &baker };
        assert_eq!(tell.during("row", || 2), 2);
        catch_unwind(AssertUnwindSafe(|| tell.during("sail", || panic!("no wind")))).unwrap_err();
        let open: Vec<_> = progress.works().0.into_iter().map(|w| (w.id, w.ended.is_none())).collect();
        assert_eq!(open, [("row".to_owned(), false), ("sail".to_owned(), true)]);
    }
}
