//! `cargo run -p sf_sample`: the main menu, for `levels/start.ron`; with a level named, straight into `levels/<level>.ron`.

use std::path::PathBuf;

use bevy::prelude::*;
use sf_sample::{Content, SamplePlugin, ViewPlugin};

/// Where this user's programs keep their data; beside the game when the system names no such place.
fn user_folder() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let data = var("APPDATA").or_else(|| var("XDG_DATA_HOME")).or_else(|| Some(var("HOME")?.join(".local/share")));
    data.map_or_else(|| PathBuf::from("userdata"), |d| d.join("sf_sample"))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let level = std::env::args().nth(1);
    let content = Content::load(level.as_deref().unwrap_or("start"))?;
    let styles = content.styles();
    let mut game = SamplePlugin::new(content)?.saving_in(user_folder());
    if level.is_none() {
        game = game.with_menu();
    }
    App::new().add_plugins((styles, DefaultPlugins, game, ViewPlugin)).run();
    Ok(())
}
