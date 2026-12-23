//! From one playthrough to the next in one life of a game.

use std::path::Path;

use bevy_app::App;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::state::State;
use sf_save_bevy::{LeaveRequest, LeaveTo, SaveConfig, SaveOnExit};

/// Updates until the game is at its main menu.
const MOST: u32 = 600; // tunables: const (a stop for a run nobody watches)

/// Leaves the game that is played for its main menu by the way the pause menu takes, without a save, and forgets every save of this user:
/// the next playthrough finds the menu a new player finds. What else a game keeps from one world to the next stays, its settings too.
/// For a [`crate::Host::back`]. `user`: the test's own folder; saves anywhere else are nobody's to delete.
///
/// # Errors
/// It is not in a game, stays in it, or saves elsewhere.
pub fn leave_unsaved(app: &mut App, user: &Path) -> Result<(), String> {
    let phase = |app: &App| app.world().get_resource::<State<AppPhase>>().map(|s| *s.get());
    if phase(app) != Some(AppPhase::InGame) {
        return Err("it did not end in a game".to_owned());
    }
    let (Some(config), Some(leaving)) = (app.world().get_resource::<SaveConfig>(), app.world().get_resource::<SaveOnExit>()) else { return Err("a game without saves".to_owned()) };
    let (saves, saved) = (config.root.join("saves"), leaving.on);
    if user.as_os_str().is_empty() || !saves.starts_with(user) {
        return Err(format!("it saves in {}, not in {}", saves.display(), user.display()));
    }
    app.world_mut().resource_mut::<SaveOnExit>().on = false;
    // Before the menu opens: it offers what it finds then.
    match std::fs::remove_dir_all(&saves) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", saves.display())),
        _ => {}
    }
    app.world_mut().write_message(LeaveRequest(LeaveTo::FrontEnd));
    let there = (0..MOST).any(|_| {
        app.update();
        phase(app) == Some(AppPhase::Frontend)
    });
    app.world_mut().resource_mut::<SaveOnExit>().on = saved;
    if there { Ok(()) } else { Err("it does not leave its world".to_owned()) }
}
