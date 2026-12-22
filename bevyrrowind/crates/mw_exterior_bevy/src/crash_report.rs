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

/// The app came back from its run. An error that is no panic ends it so: Bevy's answer to a lost GPU.
pub(crate) fn ended(exit: &AppExit) {
    if let (AppExit::Error(code), Some(crash)) = (exit, crash::current()) {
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
