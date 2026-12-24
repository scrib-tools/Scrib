//! A report file for a run that died (diag.md "Crash report"): what a player can send us, with nothing in it about them.
//!
//! - [`install`] sets the process's panic hook and, for a run the player started ([`CrashConfig::marked`]), opens a
//!   [`run marker`](Crash::open) and streams the scrubbed log beside it.
//! - A panic on any thread writes `crash-<run>.txt`; later panics of the run join it.
//! - [`end`] is the clean end. A marker nobody holds any more is a run that never got there: [`untold`] finds it at the
//!   next start and, when no hook ran (a native crash, a kill), makes the report from the marker and the streamed log.
//!
//! The hook takes locks only for a bounded time, ignores every i/o error and calls nothing of the host's.

mod scrub;
#[cfg(test)]
mod tests;

use std::backtrace::Backtrace;
use std::cell::Cell;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write as _;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError as Busy};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub use scrub::{Scrub, Tail};

/// What the host decides once.
pub struct CrashConfig {
    /// Where the files go; made when needed.
    pub dir: PathBuf,
    /// Program name, version and commit, as the report shows them.
    pub app: String,
    pub scrub: Scrub,
    /// A run whose end the next start is told about: a marker and a streamed log. Off: only the hook.
    pub marked: bool,
    pub settings: CrashSettings,
}

/// What can change while running (`diag.crash.*`, `sf_diag_bevy::crash`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrashSettings {
    pub enabled: bool,
    /// Report files kept.
    pub keep: usize,
    /// Last log lines in a report.
    pub log_lines: usize,
    /// Panics written into one report.
    pub max_panics: usize,
}

/// A run that did not end cleanly and that nobody has been told about.
#[derive(Clone, Debug)]
pub struct Untold {
    pub report: PathBuf,
    markers: Vec<PathBuf>,
}

impl Untold {
    /// The player has been told: the next start says nothing.
    pub fn told(&self) {
        for marker in &self.markers {
            let _ = fs::remove_file(marker);
        }
    }
}

#[derive(Default)]
struct Log {
    lines: VecDeque<Arc<str>>,
    /// Lines ever pushed: the last of `lines` is number `seen - 1`.
    seen: usize,
    keep: usize,
    ended: bool,
}

struct State {
    settings: CrashSettings,
    /// Lines of [`Crash::note`], after the header.
    notes: String,
    marker: Option<File>,
    writer: Option<JoinHandle<()>>,
    panics: usize,
    failed: bool,
    ended: bool,
}

/// One run's crash files. The process has one ([`install`]); tests make their own.
pub struct Crash {
    dir: PathBuf,
    run: String,
    header: String,
    marked: bool,
    scrub: Arc<Mutex<Scrub>>,
    log: Arc<(Mutex<Log>, Condvar)>,
    state: Mutex<State>,
}

/// How long the hook waits for a lock another thread holds before it goes on without.
// tunables: const (external contract: the hook must end, whoever holds the lock)
const LOCK_WAIT: Duration = Duration::from_secs(2);

/// A lock that is never waited on for ever, and never poisoned.
fn lock_soon<T>(m: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    let start = std::time::Instant::now();
    loop {
        match m.try_lock() {
            Ok(g) => return Some(g),
            Err(Busy::Poisoned(p)) => return Some(p.into_inner()),
            Err(Busy::WouldBlock) if start.elapsed() > LOCK_WAIT => return None,
            Err(Busy::WouldBlock) => std::thread::sleep(Duration::from_millis(1)),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Crash {
    /// Opens the run: its marker and log when [`CrashConfig::marked`]. Nothing here can fail the start.
    pub fn open(config: CrashConfig) -> Self {
        let (year, month, day, h, m, s) = utc(SystemTime::now());
        let header = format!(
            "{}\nStarted: {year:04}-{month:02}-{day:02} {h:02}:{m:02}:{s:02} UTC\nSystem: {} {}\nRun: {}\n",
            config.app,
            std::env::consts::OS,
            std::env::consts::ARCH,
            if config.marked { "played" } else { "tool or test view" }
        );
        let crash = Self {
            dir: config.dir,
            run: format!("{year:04}{month:02}{day:02}-{h:02}{m:02}{s:02}-{}", std::process::id()),
            header: config.scrub.clean(&header),
            marked: config.marked,
            scrub: Arc::new(Mutex::new(config.scrub)),
            log: Arc::new((Mutex::new(Log { keep: config.settings.log_lines, ..Log::default() }), Condvar::new())),
            state: Mutex::new(State { settings: config.settings, notes: String::new(), marker: None, writer: None, panics: 0, failed: false, ended: false }),
        };
        crash.follow(&mut lock(&crash.state));
        crash
    }

    fn file(&self, kind: &str, extension: &str) -> PathBuf {
        self.dir.join(format!("{kind}-{}.{extension}", self.run))
    }

    /// The report this run writes if it dies.
    pub fn report(&self) -> PathBuf {
        self.file("crash", "txt")
    }

    /// Marker and log writer as the settings want them.
    fn follow(&self, state: &mut State) {
        lock(&self.log.0).keep = state.settings.log_lines;
        let wanted = self.marked && state.settings.enabled && !state.ended;
        if wanted && state.marker.is_none() {
            state.marker = self.mark(&state.notes);
            lock(&self.log.0).ended = false;
            let (scrub, log, path) = (self.scrub.clone(), self.log.clone(), self.file("run", "log"));
            state.writer = std::thread::Builder::new().name("crash-log".into()).spawn(move || stream(&scrub, &log, &path)).ok();
        } else if !wanted && state.marker.is_some() {
            self.unmark(state);
        }
        if state.settings.enabled {
            prune(&self.dir, state.settings.keep);
        }
    }

    /// The marker, held by an OS lock: it goes with the process however that ends, so no process id has to be
    /// looked up (or be reused). Locked before it gets the name the next start looks for.
    fn mark(&self, notes: &str) -> Option<File> {
        fs::create_dir_all(&self.dir).ok()?;
        let new = self.file("run", "new");
        let mut file = OpenOptions::new().read(true).write(true).create_new(true).open(&new).ok()?;
        let _ = file.try_lock();
        let _ = file.write_all((self.header.clone() + notes).as_bytes());
        fs::rename(&new, self.file("run", "marker")).ok()?;
        Some(file)
    }

    fn unmark(&self, state: &mut State) {
        lock(&self.log.0).ended = true;
        self.log.1.notify_all();
        if let Some(writer) = state.writer.take() {
            let _ = writer.join();
        }
        let _ = fs::rename(self.file("run", "log"), self.dir.join("last.log"));
        if let Some(held) = state.marker.take()
            && !state.failed
        {
            // While it is still held: no other start may see it free.
            let _ = fs::remove_file(self.file("run", "marker"));
            drop(held);
        }
    }

    /// The clean end. After [`Crash::fail`] the marker stays for the next start.
    pub fn end(&self) {
        let mut state = lock(&self.state);
        state.ended = true;
        self.follow(&mut state);
    }

    pub fn configure(&self, settings: CrashSettings) {
        let mut state = lock(&self.state);
        if state.settings != settings {
            state.settings = settings;
            self.follow(&mut state);
        }
    }

    /// A fact found out later (the GPU), for the report's head.
    pub fn note(&self, line: &str) {
        let line = self.clean(line) + "\n";
        let mut state = lock(&self.state);
        state.notes.push_str(&line);
        if let Some(file) = &mut state.marker {
            let _ = file.write_all(line.as_bytes());
        }
    }

    /// A log line: kept for the report and handed to the writer thread. No file is touched here.
    pub fn log_line(&self, line: &str) {
        let (log, new) = &*self.log;
        let mut log = lock(log);
        log.seen += 1;
        log.lines.push_back(line.into());
        while log.lines.len() > log.keep {
            log.lines.pop_front();
        }
        new.notify_one();
    }

    /// Another folder to take out, known only after the start.
    pub fn name_folder(&self, path: &Path, label: &str, tail: Tail) {
        lock(&self.scrub).folder(path, label, tail);
    }

    fn clean(&self, text: &str) -> String {
        clean(lock_soon(&self.scrub).as_deref(), text)
    }

    /// The run is over because of an error that was no panic (a lost GPU).
    pub fn fail(&self, reason: &str) -> Option<PathBuf> {
        lock(&self.state).failed = true;
        self.write(&format!("Stopped by an error: {reason}\n"), None)
    }

    fn panicked(&self, info: &PanicHookInfo) -> Option<PathBuf> {
        let thread = std::thread::current();
        let place = info.location().map_or_else(|| "unknown".into(), ToString::to_string);
        let message = info.payload_as_str().unwrap_or("unknown");
        let text = format!("Panic on thread {:?} at {place}\n{message}\n", thread.name().unwrap_or("unnamed"));
        self.write(&text, Some(&Backtrace::force_capture()))
    }

    /// First what cannot fail, then the backtrace: naming its frames is the slow and fragile part.
    fn write(&self, what: &str, trace: Option<&Backtrace>) -> Option<PathBuf> {
        let mut state = lock_soon(&self.state)?;
        if !state.settings.enabled || state.panics >= state.settings.max_panics {
            return None;
        }
        state.panics += 1;
        // Once for the whole report: a wait per line would hold up the hook for minutes.
        let scrub = lock_soon(&self.scrub);
        let scrub = scrub.as_deref();
        let (_, _, _, h, m, s) = utc(SystemTime::now());
        let mut text = String::new();
        if state.panics == 1 {
            text.push_str(&self.header);
            text.push_str(&state.notes);
            let lines: Vec<Arc<str>> = lock_soon(&self.log.0).map(|l| l.lines.iter().cloned().collect()).unwrap_or_default();
            let _ = write!(text, "\n{h:02}:{m:02}:{s:02} UTC {}\nLast log lines:\n", clean(scrub, what));
            if scrub.is_none() {
                let _ = writeln!(text, "{LOCKED}");
            }
            for line in lines.iter().filter(|_| scrub.is_some()) {
                let _ = writeln!(text, "{}", clean(scrub, line));
            }
        } else {
            let _ = write!(text, "\n{h:02}:{m:02}:{s:02} UTC, number {} of this run: {}", state.panics, clean(scrub, what));
        }
        let path = self.report();
        fs::create_dir_all(&self.dir).ok()?;
        let mut file = OpenOptions::new().create(true).append(true).open(&path).ok()?;
        file.write_all(text.as_bytes()).ok()?;
        if let Some(trace) = trace {
            let _ = file.write_all(format!("\nBacktrace:\n{}\n", clean(scrub, &trace.to_string())).as_bytes());
        }
        let _ = file.sync_data();
        prune(&self.dir, state.settings.keep);
        Some(path)
    }
}

/// Stands for a text whose names could not be taken out.
const LOCKED: &str = "(not written: the names to take out were locked)";

/// `text` without the names; without the names to look for, nothing of it.
fn clean(scrub: Option<&Scrub>, text: &str) -> String {
    scrub.map_or_else(|| LOCKED.into(), |s| s.clean(text))
}

/// The log writer: woken by each line, so a process that dies without a word loses at most the lines of the last moment.
/// It appends what came since, and starts the file again from the kept lines once it holds four times as many.
fn stream(scrub: &Mutex<Scrub>, log: &(Mutex<Log>, Condvar), path: &Path) {
    let (mut done, mut in_file) = (0, usize::MAX);
    loop {
        let (new, keep, ended) = {
            let mut l = lock(&log.0);
            while l.seen == done && !l.ended {
                l = log.1.wait(l).unwrap_or_else(PoisonError::into_inner);
            }
            let fresh = if in_file > l.keep.saturating_mul(4) { l.lines.len() } else { (l.seen - done).min(l.lines.len()) };
            done = l.seen;
            (l.lines.iter().skip(l.lines.len() - fresh).cloned().collect::<Vec<_>>(), l.keep, l.ended)
        };
        let again = in_file > keep.saturating_mul(4);
        let text: String = new.iter().map(|line| lock(scrub).clean(line) + "\n").collect();
        if again {
            let whole = path.with_extension("part");
            if fs::write(&whole, text).is_ok() {
                let _ = fs::rename(&whole, path);
            }
            in_file = new.len();
        } else if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(text.as_bytes());
            in_file += new.len();
        }
        if ended {
            return;
        }
    }
}

/// The names in `dir` like `<kind>-<run>.<extension>`, oldest first, with their run.
fn files(dir: &Path, kind: &str, extension: &str) -> Vec<(String, PathBuf)> {
    let mut found: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let run = name.strip_prefix(kind)?.strip_prefix('-')?.strip_suffix(extension)?.strip_suffix('.')?;
            Some((run.to_owned(), e.path()))
        })
        .collect();
    found.sort();
    found
}

/// Deletes the oldest reports past `keep`; one with a marker is still to be told.
fn prune(dir: &Path, keep: usize) {
    let reports = files(dir, "crash", "txt");
    let past = reports.len().saturating_sub(keep);
    for (run, path) in reports.into_iter().take(past) {
        if !dir.join(format!("run-{run}.marker")).exists() {
            let _ = fs::remove_file(path);
        }
    }
}

/// The newest run in `dir` that never ended cleanly. A marker another copy holds is a running one. A run without a
/// report gets one here, from its marker and the log it streamed (`log_lines` of it).
pub fn untold(dir: &Path, log_lines: usize) -> Option<Untold> {
    let mut found: Option<Untold> = None;
    for (run, marker) in files(dir, "run", "marker") {
        let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&marker) else { continue };
        match file.try_lock() {
            Ok(()) if marker.exists() => {}
            Ok(()) | Err(TryLockError::WouldBlock | TryLockError::Error(_)) => continue,
        }
        let (report, log) = (dir.join(format!("crash-{run}.txt")), dir.join(format!("run-{run}.log")));
        if !report.exists() {
            let mut text = String::new();
            let _ = std::io::Read::read_to_string(&mut file, &mut text);
            text.push_str("\nEnded without a report of its own: a crash outside our code (driver, memory, stack), a kill or a power cut.\nLast log lines:\n");
            let lines = fs::read_to_string(&log).unwrap_or_default();
            let lines: Vec<&str> = lines.lines().collect();
            for line in lines.iter().skip(lines.len().saturating_sub(log_lines)) {
                let _ = writeln!(text, "{line}");
            }
            if fs::write(&report, text).is_err() {
                continue;
            }
        }
        let _ = fs::rename(&log, dir.join("last.log"));
        let mut markers = found.map(|f| f.markers).unwrap_or_default();
        markers.push(marker);
        found = Some(Untold { report, markers });
    }
    found
}

/// Year, month, day, hour, minute, second (Howard Hinnant, `civil_from_days`).
fn utc(time: SystemTime) -> (i64, i64, i64, i64, i64, i64) {
    let secs = time.duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let (days, s) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, doy - (153 * mp + 2) / 5 + 1, s / 3600, s / 60 % 60, s % 60)
}

static CRASH: OnceLock<Crash> = OnceLock::new();
static LAST: OnceLock<Option<Untold>> = OnceLock::new();
static PANICS: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static IN_HOOK: Cell<bool> = const { Cell::new(false) };
}

/// The process's crash files, once [`install`]ed.
pub fn current() -> Option<&'static Crash> {
    CRASH.get()
}

/// First thing in `main`, before any thread: finds how the last run ended, opens this one and sets the hook.
pub fn install(config: CrashConfig) {
    let last = if config.marked { untold(&config.dir, config.settings.log_lines) } else { None };
    if LAST.set(last).is_ok() && CRASH.set(Crash::open(config)).is_ok() {
        hook();
    }
}

/// Grows with every panic since [`install`], on any thread, caught or not: a runner that goes on after one compares it.
pub fn panics() -> u64 {
    PANICS.load(Ordering::Relaxed)
}

/// The last run, if [`install`] found that it did not end cleanly.
pub fn last_run() -> Option<Untold> {
    LAST.get().cloned().flatten()
}

/// Puts our hook in front of the one set now, which still runs after it. Again after a library has set its own: one
/// that swallows a panic would otherwise hide it from us. A panic is written once however often this is called.
pub fn hook() {
    let Some(crash) = current() else { return };
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        PANICS.fetch_add(1, Ordering::Relaxed);
        if IN_HOOK.replace(true) {
            return before(info);
        }
        let report = crash.panicked(info);
        before(info);
        if let Some(path) = report {
            let _ = writeln!(std::io::stderr(), "crash report: {}", path.display());
        }
        IN_HOOK.set(false);
    }));
}

/// The clean end of the process's run.
pub fn end() {
    if let Some(crash) = current() {
        crash.end();
    }
}

/// `std::process::exit` for a run that ends on purpose.
pub fn exit(code: i32) -> ! {
    end();
    std::process::exit(code)
}
