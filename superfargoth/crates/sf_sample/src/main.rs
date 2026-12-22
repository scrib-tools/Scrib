//! `cargo run -p sf_sample [level]`: plays `levels/<level>.ron`, `start` when none is named.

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
    let level = std::env::args().nth(1).unwrap_or_else(|| "start".to_owned());
    let content = Content::load(&level)?;
    App::new().add_plugins((content.styles(), DefaultPlugins, SamplePlugin::new(content)?.saving_in(user_folder()), ViewPlugin)).run();
    Ok(())
}
