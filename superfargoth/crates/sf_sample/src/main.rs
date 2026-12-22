//! `cargo run -p sf_sample [level]`: plays `levels/<level>.ron`, `start` when none is named.

use bevy::prelude::*;
use sf_sample::{Content, SamplePlugin, ViewPlugin};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let level = std::env::args().nth(1).unwrap_or_else(|| "start".to_owned());
    let content = Content::load(&level)?;
    App::new().add_plugins((content.styles(), DefaultPlugins, SamplePlugin::new(content)?, ViewPlugin)).run();
    Ok(())
}
