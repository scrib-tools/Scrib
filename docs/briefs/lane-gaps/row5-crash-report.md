# Row 5: a crash leaves a report; the next start says where
Read, nothing compiled. (G) = guess. Wiki `engine/app-and-dev-tools.md`; spec `superfargoth/docs/specs/diag.md` (nothing on crashes: add a section).

## What exists
- **No panic hook**: no `set_hook`, `take_hook` or device-lost handler in `superfargoth/crates` or `bevyrrowind/crates`.
- **No logs folder**: the game adds `LogPlugin::default()` (`mw_exterior_bevy/src/exterior.rs:250`; later `.disable::<LogPlugin>()` at `:419`), which I take to print to the terminal only. I found no `custom_layer` or log file in the game. We make the place.
- User folder: `mw_mods/src/lib.rs:186` `detect`: explicit path, else an environment variable, else `dirs::data_local_dir()/bevyrrowind`.
- Start of the program: `bevyrrowind/apps/bevyrrowind/src/main.rs`. Toast: `sf_ui_bevy::Toasts::push` with Fluent text (pattern: `tell_bounty`, `mw_crime_bevy/src/witness.rs`). Leaving: `mw_exterior_bevy/src/leave.rs`.
- `[profile.dist]` strips symbols: a release backtrace is addresses, not names. No panic mode set in the root manifest: unwinding.

## Change, engine: new Bevy-free crate or module `sf_diag::crash` (no new dependency)
1. `install(CrashConfig { dir, app, version, scrub, log_tail })`, called first in `main`, before any thread. Calls the previous hook too. `std::panic::set_hook` is process-wide: it runs on the thread that panics, so task-pool threads are covered.
2. The hook must not panic or deadlock: a re-entrancy flag per thread, `try_lock` on shared data, every IO error ignored, file written in one go and flushed. No Bevy calls. Payload as `&str` or `String`, else "unknown".
3. **Report:** time (UTC), app version and commit, OS and architecture, thread name, message, `file:line`, `Backtrace::force_capture()`, GPU name and driver when known (set once by the host through a `OnceLock`), last N log lines. A second panic in the same run appends to the same file, capped.
4. **Log tail:** a ring of the last lines, filled by a `tracing` layer through `LogPlugin::custom_layer` at `exterior.rs:250`. Lines are scrubbed when written to the file.
5. **Marker:** `run.marker` made at start, removed on a clean end (after `App::run` returns, and before any `process::exit`: grep them in `main.rs`). At start: a report not yet told = say where it is; a marker without a report = "ended without a report" in one line. Hold the marker with the process id, so that a second running copy is not called a crash. Told reports are renamed or listed as seen; keep the newest `diag.crash.keep`.
6. A caught panic: the report is written; the marker decides whether the run crashed.

## Scrubbing: allow-list first, replacement second
- Never write the command line or environment. Write only the names of known flags, never their values.
- Collect at install: home folder, user folder, install folder, current folder, exe folder, temp folder, user name, host name (`USERPROFILE`, `HOME`, `USERNAME`, `USER`, `COMPUTERNAME`, `HOSTNAME`).
- Order: longest path first, both `/` and `\`, doubled `\\` as in `{:?}` text, `\\?\` prefix, ignoring case. Replace with `<home>`, `<game data>`, `<install>`.
- Then a general rule for absolute paths left over (`X:\...`, `/home/x/...`, `/Users/x/...`, `\\server\share`): keep only the last two parts, or from `src/` on. Backtrace source paths of the build machine go the same way (`<registry>/crate-version/src/..`).
- Then the user name as a whole word (3 letters or more). A character's or save's name is the player's text: drop log lines of a `private` target (G: check what the saves log).
- The toast may show the real path; the file must not hold it.

## Morrowind side
- `main.rs`: install with the user folder + `crashes/`, before the arguments are used. Use `detect(None)`, then update it once an explicit folder is known.
- Dev and headless runs, benches and screenshots: write reports, but no toast; tests never install the hook.
- Text in Fluent (`crash-report-found = The game stopped last time. A report is at { $path }.`) in `bevyrrowind/base/l10n/en/bevyrrowind.ftl`. Shown when the main menu, or the first scene with `Toasts`, is up.
- Tunables: `diag.crash.enabled`, `keep` (5), `log_lines` (200): defaults until the store is loaded, then pushed into the shared config.

## Be honest in the spec
- **Native crashes** (access violation, stack overflow, a driver's fault, out of memory, an abort): a Rust hook sees nothing. Only the marker tells; the log tail is lost unless a scrubbed `last.log` is streamed too (do it).
- Real native reports need a second process. From memory, **not opened: check version and licence first**: `minidumper` + `crash-handler` (Embark, MIT or Apache-2.0). A minidump holds memory, so private text too. Not in this row.
- **GPU device loss:** wgpu reports it through a callback (`Device::set_device_lost_callback`), and errors may panic in the render thread. When it comes as a panic we catch it; otherwise the marker tells. What Bevy 0.20 does is not checked: read `docs/wiki/bevy/` first.

## Tests (`sf_diag`, except the last two)
- `a_panic_on_a_worker_thread_leaves_a_report`: hook tests run in a child process (the test binary starts itself with an environment variable), since the hook is global.
- `a_report_names_no_user_and_no_folder_of_theirs`: a made-up user "Tolvane" in message, backtrace, log lines, both slashes, escaped, other case.
- `a_second_panic_in_one_run_joins_the_first_report`, `a_clean_end_leaves_no_marker`, `a_marker_of_a_running_copy_is_no_crash`, `only_the_newest_reports_are_kept`, `a_folder_that_cannot_be_written_never_panics`.
- `mw_exterior_bevy` `the_next_start_tells_where_the_report_is_once` (a report in a temp folder, the toast, then none on the second start).
**To try it:** a dev console command that panics on a task thread (`crash.test`, dev builds only), then start again.

## Risks
Scrubbing misses a form of the path (the biggest: test on Windows-style strings on Linux); a hook that locks what the panicking thread holds.

## Other branches
`git grep` for `set_hook` / `crash_report` finds nothing on lane-solid, life, screens, menu. lane-solid fixes crashes; lane-menu owns the main menu: only push a toast there.
