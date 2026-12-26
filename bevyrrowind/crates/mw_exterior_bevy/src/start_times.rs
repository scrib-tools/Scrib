//! One log line on entering the game: what the player waited for (`superfargoth/docs/specs/menu-scene.md`, "What the time goes
//! into"): the app's start to the window, the window to a menu that can be used, the time in the menu with what the shader
//! warm-up did in it and to its frames, and from the choice to play, with the save's part.
//!
//! `start: window 3.90 s, menu usable +0.41 s, in the menu 12.3 s (shaders 9.1 s ahead, all done; frames meanwhile: median 7.1,
//! 99 % 12.0, worst 31.0 ms), to play 5.20 s (save 2.51 s, the rest 2.69 s)`
//!
//! The clock starts when the app is built, so what runs before (reading the arguments, the mods' list) is not in it. Coming
//! back to the menu starts a new line without the window.

use std::time::Instant;

use bevy::prelude::*;
use bevy::window::WindowCreated;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::{OnEnter, OnExit, in_state};
use sf_save_bevy::LoadDone;
use sf_ui_screens::MainMenuScreen;
use sf_world_bevy::CatalogWarmup;

/// The moments of one way into the game.
#[derive(Resource)]
struct StartTimes {
    /// The app was built, or the menu was entered again.
    begun: Instant,
    window: Option<Instant>,
    /// The menu shows entries to choose from.
    usable: Option<Instant>,
    /// The choice was made: the world loads.
    chosen: Option<Instant>,
    saved: Option<Instant>,
    /// Seconds the shader warm-up has run ahead.
    ahead_s: f32,
    /// It was through before the choice.
    through: bool,
    /// The menu's frames while it ran, milliseconds.
    frames_ms: Vec<f32>,
}

impl StartTimes {
    fn new() -> Self {
        Self { begun: Instant::now(), window: None, usable: None, chosen: None, saved: None, ahead_s: 0.0, through: false, frames_ms: Vec::new() }
    }

    /// The line, `now` being the first frame in the game; `None` without a menu before it.
    fn line(&self, now: Instant) -> Option<String> {
        let (usable, chosen) = (self.usable?, self.chosen?);
        let since = |from: Instant, to: Instant| to.saturating_duration_since(from).as_secs_f32();
        let from_window = self.window.map_or_else(
            || format!("menu usable {:.2} s", since(self.begun, usable)),
            |w| format!("window {:.2} s, menu usable +{:.2} s", since(self.begun, w), since(w, usable)),
        );
        let shaders = if self.ahead_s > 0.0 {
            let mut frames = self.frames_ms.clone();
            frames.sort_unstable_by(f32::total_cmp);
            let at = |percent: usize| frames.get((frames.len() * percent / 100).min(frames.len().saturating_sub(1))).copied().unwrap_or_default();
            let through = if self.through { "all done" } else { "not done" };
            format!("shaders {:.1} s ahead, {through}; frames meanwhile: median {:.1}, 99 % {:.1}, worst {:.1} ms", self.ahead_s, at(50), at(99), at(100))
        } else {
            "no shaders ahead".to_owned()
        };
        let save = self.saved.map(|s| format!(" (save {:.2} s, the rest {:.2} s)", since(chosen, s), since(s, now))).unwrap_or_default();
        Some(format!("start: {from_window}, in the menu {:.1} s ({shaders}), to play {:.2} s{save}", since(usable, chosen), since(chosen, now)))
    }
}

pub(crate) fn add(app: &mut App) {
    app.insert_resource(StartTimes::new())
        .add_systems(First, window_opened.run_if(on_message::<WindowCreated>))
        .add_systems(OnEnter(AppPhase::Frontend), menu_again)
        .add_systems(Update, follow_menu.run_if(in_state(AppPhase::Frontend)))
        .add_systems(OnExit(AppPhase::Frontend), chosen)
        .add_systems(Update, save_applied.run_if(in_state(AppPhase::Loading).and_then(on_message::<LoadDone>)))
        .add_systems(OnEnter(AppPhase::InGame), report);
}

fn window_opened(mut times: ResMut<StartTimes>) {
    times.window.get_or_insert_with(Instant::now);
}

/// A second menu: a game was played or a load failed since.
fn menu_again(mut times: ResMut<StartTimes>) {
    if times.chosen.is_some() {
        *times = StartTimes::new();
    }
}

fn follow_menu(mut times: ResMut<StartTimes>, menus: Query<&MainMenuScreen>, warmup: Option<Res<CatalogWarmup>>, time: Res<Time<Real>>) {
    if times.usable.is_none() && menus.iter().any(|m| !m.model.ids().is_empty()) {
        times.usable = Some(Instant::now());
    }
    let Some(warmup) = warmup else { return };
    if warmup.runs_ahead() {
        times.ahead_s += time.delta_secs();
        times.frames_ms.push(time.delta_secs() * 1000.0);
    } else {
        times.through = warmup.is_resolved();
    }
}

fn chosen(mut times: ResMut<StartTimes>) {
    times.chosen = Some(Instant::now());
}

fn save_applied(mut times: ResMut<StartTimes>) {
    times.saved.get_or_insert_with(Instant::now);
}

fn report(times: Res<StartTimes>) {
    if let Some(line) = times.line(Instant::now()) {
        info!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_line_tells_the_parts_apart() {
        let begun = Instant::now();
        let at = |s: f32| begun + Duration::from_secs_f32(s);
        let mut times = StartTimes { begun, ..StartTimes::new() };
        assert_eq!(times.line(at(9.0)), None, "a start without a menu has nothing to tell");
        times.window = Some(at(4.0));
        times.usable = Some(at(4.5));
        times.chosen = Some(at(10.5));
        times.saved = Some(at(13.0));
        times.ahead_s = 5.0;
        times.through = true;
        times.frames_ms = (1u8..=100).map(f32::from).collect();
        let line = times.line(at(14.0)).expect("a line");
        for part in ["window 4.00 s, menu usable +0.50 s", "in the menu 6.0 s", "shaders 5.0 s ahead, all done", "median 51.0, 99 % 100.0, worst 100.0 ms", "to play 3.50 s (save 2.50 s, the rest 1.00 s)"] {
            assert!(line.contains(part), "{part:?} in {line:?}");
        }
    }
}
