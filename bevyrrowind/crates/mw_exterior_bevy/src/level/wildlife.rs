//! A level's wild animals: the file beside it (`levels/<name>.wildlife.toml`, `sf_wildlife::kinds`) over the level's own land and
//! water. They are there while `wildlife.enabled` is on, and notice the player's body as a `person`. **Kit value** `wildlife-load`.

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use sf_level::Level;
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_wildlife_bevy::{Noticed, Wildlife, WildlifeStats, level as animals};
use sf_world::WorldspaceId;

/// What animals know the player as.
const PERSON: &str = "person"; // content: code (the engine's word for a player's body; a wildlife file says who fears it)

/// The animals of the level `name`; `None`: it has no such file.
fn of(level: &Level, worldspace: &WorldspaceId, day_ms: u64) -> Option<Result<Wildlife, String>> {
    let (path, text) = super::file_text(&format!("{}.wildlife.toml", level.name))?;
    Some(animals::wildlife(level, worldspace, &text, day_ms).map_err(|e| format!("{}: {e}", path.display())))
}

/// Adds the animals to a run of `level`; nothing for a level without the file.
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId) {
    let day_ms = app.world().get_resource::<sf_sky_bevy::SkyConfig>().map_or_else(|| animals::day_ms(24.0), sf_sky_bevy::SkyConfig::day_ms);
    let wildlife = match of(level, worldspace, day_ms) {
        None => return,
        Some(Err(e)) => return error!("level: {e}"),
        Some(Ok(w)) => w,
    };
    info!("level: {} herds of wild animals", wildlife.file.herds.len());
    app.insert_resource(wildlife).add_systems(Update, mark).kit_value("wildlife-load", |w| w.get_resource::<WildlifeStats>().map(|s| KitValue::Text(load(s))));
}

fn mark(mut commands: Commands, bodies: Query<Entity, (With<PlayerBody>, Without<Noticed>)>) {
    for body in &bodies {
        commands.entity(body).insert(Noticed(vec![PERSON.to_owned()]));
    }
}

fn load(s: &WildlifeStats) -> String {
    let WildlifeStats { herds, animals, fleeing, hunting, drinking, warning, charging, dead } = s;
    format!("{animals} in {herds} herds; {fleeing} fleeing, {hunting} hunting, {drinking} drinking, {warning} warning, {charging} charging; {dead} dead")
}

#[cfg(test)]
#[path = "wildlife_tests.rs"]
mod tests;
