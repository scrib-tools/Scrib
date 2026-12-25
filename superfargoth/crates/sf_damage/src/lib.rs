//! Tests only: damaged copies of a good file, and what a reader does with them. A broken file must be an error: never a panic,
//! never an endless loop, never far more memory than the file has bytes.
//!
//! ```text
//! Broken::new("sf_x.things").text(GOOD, |bytes| read(bytes).map_err(|e| e.to_string()));
//! ```
//!
//! Each copy is read on a thread that is named after it, so a stack overflow names it too; one that never ends or takes
//! gigabytes ends the test program, named first. The printed `seed` and `case` bring one copy back:
//! `SF_DAMAGE=<seed>:<case> cargo test -p sf_x <test>`.
//!
//! spec: none (a tool that only tests link: damaged files for the readers that already exist)

mod make;
mod memory;

use std::sync::mpsc;
use std::time::Duration;

use make::Dice;

/// The stack a reader gets, as a thread of a task pool has it.
const STACK: usize = 2 << 20; // tunables: const (what std gives a thread)
/// More failures than this say nothing new.
const ENOUGH: usize = 12; // tunables: const (a limit of the report)

/// A reader under test and what it may use.
#[derive(Clone, Copy, Debug)]
pub struct Broken {
    reader: &'static str,
    seed: u64,
    cases: u64,
    /// Bytes for any file, and more for each byte of it.
    memory: (usize, usize),
    longest: Duration,
}

impl Broken {
    pub fn new(reader: &'static str) -> Self {
        Self { reader, seed: 1, cases: 1500, memory: (8 << 20, 256), longest: Duration::from_secs(20) }
    }

    #[must_use]
    pub fn seed(self, seed: u64) -> Self {
        Self { seed, ..self }
    }

    #[must_use]
    pub fn cases(self, cases: u64) -> Self {
        Self { cases, ..self }
    }

    /// Bytes the reader may hold at once: `any` for a file of any size, and `each` for every byte of it.
    #[must_use]
    pub fn memory(self, any: usize, each: usize) -> Self {
        Self { memory: (any, each), ..self }
    }

    /// Seconds after which a case counts as endless.
    #[must_use]
    pub fn longest(self, seconds: u64) -> Self {
        Self { longest: Duration::from_secs(seconds), ..self }
    }

    /// Reads `good`, which must work, then its damaged copies.
    pub fn bytes(&self, good: &[u8], read: impl Fn(&[u8]) -> Result<(), String> + Sync) {
        self.check(good, make::bytes, &read);
    }

    /// As [`Self::bytes`], damaged as a text.
    pub fn text(&self, good: &str, read: impl Fn(&[u8]) -> Result<(), String> + Sync) {
        self.check(good.as_bytes(), make::text, &read);
    }

    fn check(&self, good: &[u8], make: Make, read: &Read<'_>) {
        let failures = self.failures(good, make, read);
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    fn failures(&self, good: &[u8], make: Make, read: &Read<'_>) -> Vec<String> {
        let only = std::env::var("SF_DAMAGE").ok();
        let only = only.as_deref().and_then(|v| v.split_once(':')).and_then(|(s, c)| Some((s.parse().ok()?, c.parse().ok()?)));
        let (seed, cases) = only.map_or((self.seed, 0..self.cases), |(s, c): (u64, u64)| (s, c..c + 1));
        if let Err(e) = self.run(format!("{}, the good file", self.reader), good, read) {
            return vec![e];
        }
        let (mut out, mut refused) = (Vec::new(), 0);
        for case in cases {
            let mut dice = Dice(Dice(seed ^ case.rotate_left(32)).roll());
            // The first is the empty file.
            let (file, what) = if case == 0 { (Vec::new(), "empty".to_owned()) } else { make(good, &mut dice) };
            match self.run(format!("{}, SF_DAMAGE={seed}:{case}, {what}", self.reader), &file, read) {
                Ok(fine) => refused += u32::from(!fine),
                Err(e) => out.push(e),
            }
            if out.len() >= ENOUGH {
                break;
            }
        }
        if refused == 0 && out.is_empty() && only.is_none() {
            out.push(format!("{}: took every damaged file for a good one", self.reader));
        }
        out
    }

    /// One file on a thread of its own: whether the reader took it, or what went wrong.
    fn run(&self, name: String, file: &[u8], read: &Read<'_>) -> Result<bool, String> {
        let most = self.memory.0 + self.memory.1 * file.len();
        let (done, wait) = mpsc::channel();
        std::thread::scope(|s| {
            let case = name.clone();
            let thread = std::thread::Builder::new().name(name.clone()).stack_size(STACK).spawn_scoped(s, move || {
                memory::start(case);
                let read = read(file);
                let _ = done.send((read, memory::peak()));
            });
            let thread = thread.map_err(|e| format!("{name}: no thread: {e}"))?;
            let ended = wait.recv_timeout(self.longest);
            if matches!(ended, Err(mpsc::RecvTimeoutError::Timeout)) {
                // A thread cannot be stopped from outside.
                use std::io::Write as _;
                let _ = writeln!(std::io::stderr(), "\n{name}: not done after {:?}", self.longest);
                std::process::abort();
            }
            if let Err(panic) = thread.join() {
                let said = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied());
                return Err(format!("{name}: panicked: {}", said.unwrap_or("?")));
            }
            let Ok((read, peak)) = ended else { return Err(format!("{name}: ended without an answer")) };
            if peak > most {
                return Err(format!("{name}: held {peak} bytes for a file of {}", file.len()));
            }
            match read {
                Err(e) if e.trim().is_empty() => Err(format!("{name}: an error without a word")),
                Err(e) if name.ends_with("the good file") => Err(format!("{name}: {e}")),
                read => Ok(read.is_ok()),
            }
        })
    }
}

type Make = fn(&[u8], &mut Dice) -> (Vec<u8>, String);
type Read<'a> = dyn Fn(&[u8]) -> Result<(), String> + Sync + 'a;

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "(name: \"lamp\", count: 3, size: [1.0, 2.5])\n";

    fn failures(read: impl Fn(&[u8]) -> Result<(), String> + Sync) -> Vec<String> {
        Broken::new("test").cases(300).failures(GOOD.as_bytes(), make::text, &read)
    }

    fn careful(b: &[u8]) -> Result<(), String> {
        if b == GOOD.as_bytes() { Ok(()) } else { Err("not the same".into()) }
    }

    #[test]
    fn a_careful_reader_passes_and_the_copies_are_the_same_each_time() {
        assert_eq!(failures(careful), Vec::<String>::new());
        for case in 0..200 {
            assert_eq!(make::text(GOOD.as_bytes(), &mut Dice(case)), make::text(GOOD.as_bytes(), &mut Dice(case)));
            assert_eq!(make::bytes(GOOD.as_bytes(), &mut Dice(case)), make::bytes(GOOD.as_bytes(), &mut Dice(case)));
        }
    }

    #[test]
    fn a_panic_much_memory_and_a_reader_that_takes_everything_are_told() {
        let told = failures(|b| if b.contains(&b'(') { Ok(()) } else { panic!("no bracket") });
        assert!(told[0].starts_with("test, SF_DAMAGE=1:0, empty: panicked: no bracket"), "{told:?}");
        let told = failures(|b| {
            drop(careful(b).is_err().then(|| vec![0u8; 100 << 20]));
            careful(b)
        });
        assert!(told[0].contains("held 1048576") && told[0].contains("for a file of 0"), "{told:?}");
        assert!(failures(|_| Ok(()))[0].contains("took every damaged file"));
    }
}
