use super::*;

const SETTINGS: CrashSettings = CrashSettings { enabled: true, keep: 5, log_lines: 20, max_panics: 4 };

fn config(dir: &Path) -> CrashConfig {
    CrashConfig { dir: dir.into(), app: "Game 1.0".into(), scrub: Scrub::default(), marked: true, settings: SETTINGS }
}

/// Runs `test` of this binary again as a process that installs the hook on `dir` (the hook is the process's).
fn child(test: &str, dir: &Path) {
    let exe = std::env::current_exe().unwrap();
    let _ = std::process::Command::new(exe).args([&format!("crash::tests::{test}"), "--exact"]).env("SF_CRASH_CHILD", dir).output().unwrap();
}

fn child_dir() -> Option<PathBuf> {
    std::env::var_os("SF_CRASH_CHILD").map(PathBuf::from)
}

fn panic_on_worker(text: &'static str) {
    let _ = std::thread::Builder::new().name("worker-7".into()).spawn(move || panic!("{text}")).unwrap().join();
}

#[test]
fn a_panic_on_a_worker_thread_leaves_a_report() {
    if let Some(dir) = child_dir() {
        install(config(&dir));
        current().unwrap().note("GPU: a card");
        (0..50).for_each(|i| current().unwrap().log_line(&format!("line {i}")));
        current().unwrap().log_line("the last line");
        hook(); // twice in front: still written once
        let mut counted = vec![panics()];
        for text in ["first", "second"] {
            panic_on_worker(text);
            counted.push(panics());
        }
        fs::write(dir.join("grew"), format!("{}", counted.is_sorted_by(|a, b| a < b))).unwrap();
        std::process::abort();
    }
    let dir = tempfile::tempdir().unwrap();
    child("a_panic_on_a_worker_thread_leaves_a_report", dir.path());
    assert_eq!(fs::read_to_string(dir.path().join("grew")).unwrap(), "true", "a runner sees each of them by the count");
    let last = untold(dir.path(), 20).expect("the run died");
    // The compiler names the source file with the build machine's own slashes.
    let text = fs::read_to_string(&last.report).unwrap().replace('\\', "/");
    for want in ["Game 1.0", "GPU: a card", "worker-7", "first", "crash/tests.rs", "the last line", "Backtrace:", "number 2 of this run", "second"] {
        assert!(text.contains(want), "{want}: {text}");
    }
    assert_eq!(text.matches("first\n").count(), 1);
    assert_eq!(files(dir.path(), "crash", "txt").len(), 1, "the second panic joins the first report");
    last.told();
    assert!(untold(dir.path(), 20).is_none(), "told once");
}

#[test]
fn a_run_that_dies_without_a_panic_leaves_its_last_lines() {
    if let Some(dir) = child_dir() {
        install(config(&dir));
        current().unwrap().note("GPU: a card");
        (0..200).for_each(|i| current().unwrap().log_line(&format!("line {i}")));
        std::thread::sleep(Duration::from_millis(300));
        std::process::abort();
    }
    let dir = tempfile::tempdir().unwrap();
    child("a_run_that_dies_without_a_panic_leaves_its_last_lines", dir.path());
    let text = fs::read_to_string(untold(dir.path(), 3).unwrap().report).unwrap();
    assert!(text.ends_with("line 197\nline 198\nline 199\n") && text.contains("GPU: a card"), "{text}");
    assert!(dir.path().join("last.log").exists());
}

#[test]
fn a_clean_end_leaves_no_marker_and_a_running_copy_is_no_crash() {
    let dir = tempfile::tempdir().unwrap();
    let run = Crash::open(config(dir.path()));
    assert_eq!(files(dir.path(), "run", "marker").len(), 1);
    assert!(untold(dir.path(), 20).is_none(), "it still runs");
    run.end();
    assert!(files(dir.path(), "run", "marker").is_empty() && untold(dir.path(), 20).is_none());
}

#[test]
fn an_error_end_is_told_and_settings_change_what_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let run = Crash::open(config(dir.path()));
    run.configure(CrashSettings { enabled: false, ..SETTINGS });
    assert!(run.fail("off").is_none() && files(dir.path(), "run", "marker").is_empty());
    run.configure(CrashSettings { log_lines: 2, ..SETTINGS });
    (0..5).for_each(|i| run.log_line(&format!("line {i}")));
    let text = fs::read_to_string(run.fail("device lost").unwrap()).unwrap();
    assert!(text.contains("device lost") && text.contains("line 3\nline 4\n") && !text.contains("line 2"), "{text}");
    run.end();
    assert!(untold(dir.path(), 20).is_some());
}

#[test]
fn a_report_whose_names_are_locked_waits_once_and_names_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let mut scrub = Scrub::default();
    scrub.name("Tolvane");
    // No marker, so no log writer that wants the same lock.
    let run = Crash::open(CrashConfig { scrub, marked: false, ..config(dir.path()) });
    (0..20).for_each(|i| run.log_line(&format!("Tolvane's line {i}")));
    let held = lock(&run.scrub);
    let start = std::time::Instant::now();
    let report = run.write("Tolvane broke it", Some(&Backtrace::force_capture())).expect("still a report");
    let took = start.elapsed();
    drop(held);
    assert!(took < LOCK_WAIT * 3, "{took:?}");
    let text = fs::read_to_string(report).unwrap();
    assert!(text.contains("Game 1.0") && text.contains(LOCKED), "{text}");
    for secret in ["Tolvane", "broke it", "line 1", "crash.rs"] {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
    // The lock is free again: the next one is whole.
    let text = fs::read_to_string(run.write("Tolvane broke it", None).unwrap()).unwrap();
    assert!(text.contains("<user> broke it") && !text.contains("Tolvane"), "{text}");
}

#[test]
fn only_the_newest_reports_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    (1..=8).for_each(|i| fs::write(dir.path().join(format!("crash-2020010{i}-000000-1.txt")), "x").unwrap());
    Crash::open(config(dir.path())).end();
    let kept = files(dir.path(), "crash", "txt");
    assert_eq!((kept.len(), kept[0].0.as_str()), (5, "20200104-000000-1"));
}

#[test]
fn a_folder_that_cannot_be_written_never_panics() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("file"), "x").unwrap();
    let run = Crash::open(config(&dir.path().join("file/below")));
    run.log_line("x");
    assert!(run.fail("x").is_none());
    run.end();
}

#[test]
fn a_report_names_no_user_and_no_folder_of_theirs() {
    let mut s = Scrub::default();
    s.home(Path::new(r"C:\Users\Tolvane Rix"));
    s.name("Tolvane");
    s.folder(Path::new(r"D:\Mine\Game"), "<game data>", Tail::Whole);
    s.folder(Path::new(r"C:\Users\Tolvane Rix\AppData\Local\game\saves"), "<saves>", Tail::Nothing);
    for (text, want) in [
        (r"open C:\Users\Tolvane Rix\Secret\a\b.txt: no", "open <home>/a/b.txt: no"),
        (r#""c:\\users\\TOLVANE RIX\\a\\b.txt""#, r#""<home>/a/b.txt""#),
        (r"\\?\C:\Users\Tolvane Rix\x.txt", "<home>/x.txt"),
        ("C:/Users/tolvane rix/AppData/Local/game/saves/My Hero/1.sav", "<saves>"),
        (r"D:\Mine\Game\Data Files\a.esm!", "<game data>/Data Files/a.esm!"),
        (r"C:\Users\TOLVAN~1\AppData\Local\Temp\q", "<user folder>/Temp/q"),
        (r"at E:\Private\Deep\sf_x\one.txt:3", "at <path>/sf_x/one.txt:3"),
        (r"\\nas\share\deep\a.txt", "<path>/deep/a.txt"),
        ("at /home/tolvane/p/crates/sf_x/src/y.rs:12:3", "at <user folder>/sf_x/src/y.rs:12:3"),
        ("/Users/other/.cargo/registry/src/idx-1/bevy_app-0.20.1/src/app.rs:9", "<registry>/bevy_app-0.20.1/src/app.rs:9"),
        ("file:///C:/Users/Jane%20Doe/a.txt", "file:/<user folder>/a.txt"),
        ("hello TOLVANE, meshes/x/a.nif and/or https://a.b/c/d", "hello <user>, meshes/x/a.nif and/or https://a.b/c/d"),
    ] {
        assert_eq!(s.clean(text), want, "{text}");
    }
    // Any text at all: no panic, no name.
    let bits = ["/", "\\", "\\\\", "?", ":", "C:", " ", "'", "Tolvane", "tolvane rix", "Users", "é", "\n", "file:", ")", "src"];
    let mut n = 7_usize;
    for _ in 0..20_000 {
        let text: String = (0..12).map(|_| { n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31); bits[(n >> 8) % bits.len()] }).collect();
        s.clean(&text);
    }
}
