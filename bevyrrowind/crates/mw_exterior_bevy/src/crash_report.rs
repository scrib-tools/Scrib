//! What the player gets of a crash (superfargoth diag.md "Crash report"): `main` installs the report, here the running
//! game keeps it current, and the release start after a run that died says once, over the main menu, where the file is.
//!
//! Dev builds have the console command `crash.test`, which dies the way a worker thread's bug does.

use bevy::prelude::*;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::condition::in_state;
use sf_diag_bevy::sf_diag::crash::{self, Untold};
use sf_ui::{FluentArgs, FluentValue};
use sf_ui_bevy::{Toasts, UiLocalizer};

/// The last run's report, until the player has been told.
#[derive(Resource)]
struct Found(Untold);

pub(crate) fn add(app: &mut App, release: bool) {
    app.add_plugins(sf_diag_bevy::crash::CrashPlugin);
    if mw_game_core::DEV {
        sf_console_bevy::ConsoleAppExt::add_console_command(
            app,
            sf_console_bevy::sf_console::CommandSpec::new("crash.test")
                .help("Ends the game at once with a panic on a worker thread, unsaved: start again to see what is said of it"),
            |_| {
                let died = std::thread::Builder::new().name("crash-test".into()).spawn(|| panic!("crash.test")).map(std::thread::JoinHandle::join);
                match died {
                    Ok(Err(payload)) => std::panic::resume_unwind(payload),
                    Ok(Ok(())) => Ok(()),
                    Err(e) => Err(e.to_string()),
                }
            },
        );
    }
    if release && let Some(last) = crash::last_run() {
        tell_of(app, last);
    }
}

fn tell_of(app: &mut App, last: Untold) {
    warn!("crash report: the last run did not end by itself: {}", last.report.display());
    app.insert_resource(Found(last)).add_systems(Update, tell.run_if(resource_exists::<Found>.and_then(in_state(AppPhase::Frontend))));
}

/// Once there is a menu to say it over; the marker goes only then, so a start that dies before still tells it later.
fn tell(mut commands: Commands, found: Res<Found>, l: Option<Res<UiLocalizer>>, toasts: Option<ResMut<Toasts>>) {
    let (Some(l), Some(mut toasts)) = (l, toasts) else { return };
    let mut args = FluentArgs::new();
    args.set("path", FluentValue::from(found.0.report.display().to_string()));
    toasts.push(l.0.format("crash-report-found", Some(&args)).into_owned());
    found.0.told();
    commands.remove_resource::<Found>();
}

/// The code of a first Ctrl+C in the terminal, where the player ends the game on purpose: Bevy's
/// `TerminalCtrlCHandlerPlugin::EXIT_CODE` (`bevy_app` 0.20.1 `terminal_ctrl_c_handler.rs`), private there.
// tunables: const (external contract: 128 + SIGINT)
const CTRL_C: u8 = 130;

/// The app came back from its run. An error that is no panic ends it so: Bevy's answer to a lost GPU.
pub(crate) fn ended(exit: &AppExit) {
    if let (AppExit::Error(code), Some(crash)) = (exit, crash::current())
        && code.get() != CTRL_C
    {
        crash.fail(&format!("the game ended itself with code {code}; the log says why"));
    }
}

#[cfg(test)]
mod tests {
    use sf_diag_bevy::sf_diag::crash::untold;

    use super::*;
    use crate::main_menu::tests::release_with;

    fn told(root: &std::path::Path, crashes: &std::path::Path) -> Vec<String> {
        let app = release_with(root, |app| {
            if let Some(last) = untold(crashes, 1) {
                tell_of(app, last);
            }
        });
        app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect()
    }

    /// This test again as its own process, which ends as `main` does: the report and Bevy's Ctrl+C flag are the process's.
    /// Whether the next start would call it a crash.
    fn told_after(end: &str) -> bool {
        let dir = tempfile::tempdir().unwrap();
        let test = "crash_report::tests::ctrl_c_is_no_crash_and_an_error_is";
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        let out = child.args([test, "--exact"]).env("MW_CRASH_CHILD", dir.path()).env("MW_CRASH_END", end).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        assert!(dir.path().join("last.log").exists(), "the child ran and ended by itself");
        untold(dir.path(), 1).is_some()
    }

    #[test]
    fn ctrl_c_is_no_crash_and_an_error_is() {
        use bevy::app::TerminalCtrlCHandlerPlugin as CtrlC;
        if let Some(dir) = std::env::var_os("MW_CRASH_CHILD") {
            crash::install(crash::CrashConfig {
                dir: dir.into(),
                app: "Game".into(),
                scrub: crash::Scrub::default(),
                marked: true,
                settings: sf_diag_bevy::crash::defaults(),
            });
            crash::current().unwrap().log_line("a line");
            let mut app = App::new();
            app.add_plugins(CtrlC);
            if std::env::var_os("MW_CRASH_END").is_some_and(|e| e == "ctrl+c") {
                CtrlC::gracefully_exit();
            } else {
                app.add_systems(Update, |mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::error());
                });
            }
            let exit = app.run();
            assert!(exit.is_error());
            ended(&exit);
            crash::end();
            return;
        }
        assert!(!told_after("ctrl+c"));
        assert!(told_after("error"));
    }

    #[test]
    fn the_next_start_tells_where_the_report_is_once() {
        let (root, crashes) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let report = crashes.path().join("crash-20200101-000000-1.txt");
        std::fs::write(&report, "it died").unwrap();
        std::fs::write(crashes.path().join("run-20200101-000000-1.marker"), "").unwrap();
        let first = told(root.path(), crashes.path());
        assert!(first.len() == 1 && first[0].contains(&*report.to_string_lossy()) && !first[0].contains("crash-report-found"), "{first:?}");
        assert!(told(root.path(), crashes.path()).is_empty(), "told once");
        assert!(report.exists(), "the file stays");
    }
}
