//! A level's `player_known` (superfargoth test-levels.md): spells and powers the player knows there, the first one readied.
//!
//! - **Once**, when the player's book is there ([`teach`]): each is learned as in play (`EffectOp::Learn`), then the first
//!   that is a source of the records is selected. An id the records lack is warned and left out.
//! - **Kit row** `fill_pools` ([`fill_pools`], every level): health and magicka of everyone in the level to their maximum (magicka does
//!   not come back awake). The dead stay dead.
//! - **Kit row** `make_spell`: the window that puts a spell together from words (`mw_rpg_bevy::cast::make`).

use bevy::prelude::*;
use mw_game_core::player::HOST_KEY;
use sf_effects_bevy::sf_effects::EffectOp;
use sf_effects_bevy::{EffectCommand, EffectIndex, SourceTableRes};
use sf_level::Level;
use sf_records::RecordId;
use sf_scenekit_bevy::KitAppExt;
use sf_stats_bevy::sf_stats::{CauseKind, Role, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTableRes, Stats};

/// The level's `player_known`, until the player has learned them.
#[derive(Resource, Clone, Debug)]
struct ToLearn(Vec<RecordId>);

/// Adds the kit row to a run of `level`, and the teaching to one with `player_known`.
pub fn add(app: &mut App, level: &Level) {
    app.kit_action("fill_pools", |w, _| fill_pools(w))
        .kit_action("make_spell", |w, _| mw_rpg_bevy::cast::make::open(w).err().unwrap_or_else(|| "make a spell".to_owned()));
    if level.player_known.is_empty() {
        return;
    }
    app.insert_resource(ToLearn(level.player_known.iter().map(|id| RecordId::new(id)).collect()))
        .add_message::<EffectCommand>()
        .add_systems(Update, teach.run_if(resource_exists::<ToLearn>));
}

/// The level's sources into the player's book (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn teach(
    mut commands: Commands,
    known: Res<ToLearn>,
    index: Option<Res<EffectIndex>>,
    sources: Option<Res<SourceTableRes>>,
    mut out: MessageWriter<EffectCommand>,
) {
    let player = StatOwner::Player(HOST_KEY);
    let (Some(index), Some(sources)) = (index, sources) else { return };
    if index.get(player).is_none() {
        return;
    }
    commands.remove_resource::<ToLearn>();
    let (there, missing): (Vec<_>, Vec<_>) = known.0.iter().cloned().partition(|id| sources.0.get(id).is_some());
    if !missing.is_empty() {
        warn!("level: player_known without a record, left out: {missing:?}");
    }
    let Some(first) = there.first().cloned() else { return };
    info!("level: the player knows {there:?}, {first} is readied");
    let learn = there.into_iter().map(|source| EffectOp::Learn { source });
    out.write(EffectCommand::new(player, learn.chain([EffectOp::Select { source: Some(first) }]).collect()));
}

/// Everyone's health and magicka to their maximum; the row's toast.
fn fill_pools(world: &mut World) -> String {
    let Some(table) = world.get_resource::<StatTableRes>().map(|t| t.0.clone()) else { return "no stats in this run".to_owned() };
    let (Some(health), Some(magicka)) = (table.role(Role::Health), table.role(Role::Mana)) else { return "no health or magicka".to_owned() };
    let mut all = world.query::<&Stats>();
    let fills: Vec<StatCommand> = all
        .iter(world)
        .filter(|s| s.view(&table).current(health) > 0.0)
        .map(|s| {
            let view = s.view(&table);
            let fill = |pool| StatOp::PoolSetCurrent { pool, value: view.max(pool) };
            StatCommand::new(s.owner, CauseKind::Debug, vec![fill(health), fill(magicka)])
        })
        .collect();
    let n = fills.len();
    world.write_message_batch(fills);
    format!("filled {n}")
}

#[cfg(test)]
#[path = "known_tests.rs"]
mod tests;
