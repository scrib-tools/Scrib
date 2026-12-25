//! `mw/waiting`: what was asked of a player's sheet and effects and no fixed tick carried out before the save. The tick stands
//! while a screen is open, so a potion drunk in the bag and saved there is out of the bag and not in the effects yet; its
//! command is in the save and runs on the first tick after the load. A loaded actor may not be there yet to take a command, so
//! what waits for its sheet is saved as done (`mw_rpg_bevy::stats::persist_actor_stats`); for its effects it is not kept.

use bevy_ecs::prelude::*;
use bevy_log::warn;
use serde::{Deserialize, Serialize};
use sf_effects_bevy::EffectCommand;
use sf_effects_bevy::sf_effects::EffectOp;
use sf_save_bevy::SaveSection;
use sf_save_bevy::sf_save::SectionKey;
use sf_stats_bevy::sf_stats::{CauseKind, SourceId, StatKey, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTableRes};

use crate::OWNER;

pub const WAITING: &str = "waiting";
pub const WAITING_VERSION: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct WaitingSave {
    effects: Vec<(StatOwner, Vec<EffectOp>)>,
    stats: Vec<StatSave>,
    /// The stats of the table the ops of `stats` count in: another set of mods has another table.
    keys: Vec<StatKey>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct StatSave {
    owner: StatOwner,
    cause: CauseKind,
    source: Option<SourceId>,
    ops: Vec<StatOp>,
}

/// The section; left out while nothing waits.
pub(crate) fn section() -> SaveSection {
    SaveSection::value(SectionKey::new(OWNER, WAITING).expect("valid key"), WAITING_VERSION, capture, apply)
}

fn capture(world: &World) -> Option<WaitingSave> {
    let player = |owner: StatOwner| matches!(owner, StatOwner::Player(_));
    let effects: Vec<_> = EffectCommand::waiting(world).into_iter().filter(|c| player(c.target)).map(|c| (c.target, c.ops)).collect();
    let stats: Vec<_> = StatCommand::waiting(world)
        .into_iter()
        .filter(|c| player(c.owner))
        .map(|StatCommand { owner, cause, source, ops }| StatSave { owner, cause, source, ops })
        .collect();
    if effects.is_empty() && stats.is_empty() {
        return None;
    }
    let keys = if stats.is_empty() { Vec::new() } else { world.get_resource::<StatTableRes>()?.0.defs().map(|(_, d)| d.key.clone()).collect() };
    Some(WaitingSave { effects, stats, keys })
}

fn apply(world: &mut World, save: WaitingSave) {
    for (target, ops) in save.effects {
        world.write_message(EffectCommand::new(target, ops));
    }
    let Some(table) = world.get_resource::<StatTableRes>().map(|t| t.0.clone()) else { return };
    for StatSave { owner, cause, source, ops } in save.stats {
        let asked = ops.len();
        let ops: Vec<StatOp> = ops.into_iter().filter_map(|op| op.map_stats(|i| table.idx(save.keys.get(usize::from(i.0))?))).collect();
        if ops.len() < asked {
            warn!("load: {} waiting stat changes name a stat this game has not; dropped", asked - ops.len());
        }
        world.write_message(StatCommand { owner, cause, source, ops });
    }
}
