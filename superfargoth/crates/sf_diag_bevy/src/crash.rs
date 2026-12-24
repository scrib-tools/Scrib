//! The crash report ([`sf_diag::crash`]) in a Bevy app: its log lines, its GPU line and its tunables
//! (diag.md "Crash report"). The host installs the core first thing in `main`; without that all of this does nothing.
//!
//! - [`log_layer`] goes in `LogPlugin::custom_layer`: every line the log filter lets through is kept for the report.
//! - [`CrashPlugin`] follows `diag.crash.*`, names the GPU and puts the hook in front of Bevy's.

use std::io;

use bevy_app::{App, Plugin, PreUpdate};
use bevy_ecs::prelude::*;
use bevy_log::BoxedLayer;
use bevy_log::tracing_subscriber::fmt;
use sf_diag::crash::{self, CrashSettings};
use sf_tunables::{AnyDef, Def, Lifetime, Source, Unit, def};
use sf_tunables_bevy::{TunableSystems, TunablesAppExt};

/// `diag.crash.enabled`.
pub const ENABLED: Def<bool> = def!(bool "diag.crash.enabled" = true)
    .help("A run that dies leaves a report file (crashes/ in the user folder); off writes no file at all")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `diag.crash.keep`.
pub const KEEP: Def<u32> = def!(count "diag.crash.keep" = 5)
    .range(1, 100)
    .unit(Unit::Count)
    .help("Crash report files kept; the oldest go first")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `diag.crash.log_lines`.
pub const LOG_LINES: Def<u32> = def!(count "diag.crash.log_lines" = 200)
    .range(0, 5000)
    .unit(Unit::Count)
    .help("Last log lines in a crash report (the log file beside it holds up to four times as many)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `diag.crash.max_panics`.
pub const MAX_PANICS: Def<u32> = def!(count "diag.crash.max_panics" = 8)
    .range(1, 100)
    .unit(Unit::Count)
    .help("Panics one run writes into its report; later ones only reach the log")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &KEEP, &LOG_LINES, &MAX_PANICS];

/// The settings before any override is read: what `main` installs with.
pub fn defaults() -> CrashSettings {
    CrashSettings {
        enabled: ENABLED.default_value(),
        keep: KEEP.default_value() as usize,
        log_lines: LOG_LINES.default_value() as usize,
        max_panics: MAX_PANICS.default_value() as usize,
    }
}

/// `diag.crash.*` as they are now.
#[derive(Resource)]
struct Settings(CrashSettings);

/// The report's Bevy side. Add it after `DefaultPlugins`.
pub struct CrashPlugin;

impl Plugin for CrashPlugin {
    fn build(&self, app: &mut App) {
        app.register_tunables(TUNABLES).insert_resource(Settings(defaults()));
        let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut Settings, v| s.0.enabled = v);
        let _ = app.add_tunable(&KEEP).bind_resource(|s: &mut Settings, v| s.0.keep = v as usize);
        let _ = app.add_tunable(&LOG_LINES).bind_resource(|s: &mut Settings, v| s.0.log_lines = v as usize);
        let _ = app.add_tunable(&MAX_PANICS).bind_resource(|s: &mut Settings, v| s.0.max_panics = v as usize);
        app.add_systems(PreUpdate, follow.run_if(resource_changed::<Settings>).after(TunableSystems::Bind));
        #[cfg(feature = "render")]
        app.add_systems(bevy_app::Startup, name_gpu);
        crash::hook();
    }
}

fn follow(settings: Res<Settings>) {
    if let Some(crash) = crash::current() {
        crash.configure(settings.0);
    }
}

#[cfg(feature = "render")]
fn name_gpu(gpu: Option<Res<bevy_render::renderer::RenderAdapterInfo>>) {
    if let (Some(gpu), Some(crash)) = (gpu, crash::current()) {
        crash.note(&format!("GPU: {}, {:?}, driver {} {}", gpu.name, gpu.backend, gpu.driver, gpu.driver_info));
    }
}

/// `LogPlugin::custom_layer`: hands each line to the report. `None` when nothing is installed (tests, tools).
pub fn log_layer(_: &mut App) -> Option<BoxedLayer> {
    crash::current()?;
    Some(Box::new(fmt::layer().with_ansi(false).with_writer(|| Line)))
}

/// One formatted event: the layer writes each in one call.
struct Line;

impl io::Write for Line {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some(crash) = crash::current() {
            crash.log_line(String::from_utf8_lossy(bytes).trim_end());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sf_diag::crash::{CrashConfig, Scrub};
    use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

    use super::*;

    /// The one test of this binary that installs the process's crash files: each override is seen in what is on disk.
    #[test]
    fn an_override_changes_what_a_crash_leaves() {
        let dir = tempfile::tempdir().unwrap();
        let marked = || std::fs::read_dir(dir.path()).unwrap().flatten().any(|e| e.path().extension().is_some_and(|x| x == "marker"));
        crash::install(CrashConfig {
            dir: dir.path().into(),
            app: "Game".into(),
            scrub: Scrub::default(),
            marked: true,
            settings: defaults(),
        });
        let mut app = App::new();
        // This test's lines only: the log is the process's, and a line of a test beside it would push one of the two out.
        let filter = format!("off,{}=warn", module_path!());
        app.add_plugins((TunablesPlugin, CrashPlugin, bevy_log::LogPlugin { filter, custom_layer: log_layer, ..Default::default() }));
        let mut set = |name: &str, value: &str| {
            app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
            app.update();
        };
        assert!(marked());
        set("diag.crash.enabled", "false");
        assert!(!marked(), "off: no file at all");
        set("diag.crash.enabled", "true");
        assert!(marked());

        set("diag.crash.log_lines", "2");
        set("diag.crash.max_panics", "1");
        (0..4).for_each(|i| bevy_log::warn!("line {i}"));
        let run = crash::current().unwrap();
        let text = std::fs::read_to_string(run.fail("lost").unwrap()).unwrap();
        assert!(text.contains("line 2") && text.contains("line 3") && !text.contains("line 1"), "{text}");
        assert!(run.fail("again").is_none(), "one entry asked for");

        std::fs::write(dir.path().join("crash-20200101-000000-1.txt"), "old").unwrap();
        set("diag.crash.keep", "1");
        assert!(!dir.path().join("crash-20200101-000000-1.txt").exists());
        run.end();
    }
}
