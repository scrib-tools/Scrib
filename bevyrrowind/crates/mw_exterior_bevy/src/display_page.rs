//! The options menu's Display page in the game: the framework's rows (`superfargoth/base/framework/ui/display.ron`, or a
//! mod's file over it), run by `sf_ui_bevy` `DisplaySettingsPlugin`; words `set-window-mode`, `set-resolution`, `set-vsync`.

use sf_ui::display::{DISPLAY_PATH, read_display};
use sf_ui_bevy::DisplaySettingsPlugin;
use sf_vfs::{Vfs, VfsPath};

/// The page from the content's file. `apply_saved`: open the window as the player left it (the release start only: a dev
/// run, a bench or a screenshot has the window its flags say).
///
/// # Errors
/// The file is missing or wrong; the message names it.
pub fn plugin(vfs: &Vfs, apply_saved: bool) -> Result<DisplaySettingsPlugin, String> {
    let path = VfsPath::new(DISPLAY_PATH).map_err(|e| format!("{DISPLAY_PATH}: {e}"))?;
    let bytes = vfs.read(&path).map_err(|e| format!("{DISPLAY_PATH}: {e}"))?;
    let (rows, sizes) = String::from_utf8(bytes).map_err(|e| e.to_string()).and_then(|t| read_display(&t)).map_err(|e| format!("{DISPLAY_PATH}: {e}"))?;
    Ok(DisplaySettingsPlugin { rows, sizes, apply_saved })
}

#[cfg(test)]
#[path = "display_page_tests.rs"]
mod tests;
