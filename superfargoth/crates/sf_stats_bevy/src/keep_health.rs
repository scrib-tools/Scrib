//! `god [on|off]`: a [`StatOwner`]'s health does not fall (console.md "God mode"). The command only asks ([`KeepHealth`]);
//! the next fixed tick turns it, before that tick's commands. Host state by owner, never saved: a loaded character is
//! set by its save, then kept. The rule itself is [`sf_stats::Sheet::set_keeps_health`].

use std::collections::HashSet;

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_console_bevy::ConsoleAppExt;
use sf_console_bevy::sf_console::{ArgKind, CommandSpec, Param};
use sf_stats::StatOwner;

use crate::{StatIndex, Stats};

/// Whose health does not fall.
#[derive(Resource, Clone, Debug, Default)]
pub struct HealthKeepers(HashSet<StatOwner>);

impl HealthKeepers {
    #[must_use]
    pub fn contains(&self, owner: StatOwner) -> bool {
        self.0.contains(&owner)
    }
}

/// Turns the keeping of `owner`'s health on or off, from the next fixed tick on.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeepHealth {
    pub owner: StatOwner,
    pub on: bool,
}

pub(crate) fn turn(mut asked: MessageReader<KeepHealth>, mut keepers: ResMut<HealthKeepers>, index: Res<StatIndex>, mut stats: Query<&mut Stats>) {
    for &KeepHealth { owner, on } in asked.read() {
        if on {
            keepers.0.insert(owner);
        } else {
            keepers.0.remove(&owner);
        }
        if let Some(mut s) = index.get(owner).and_then(|e| stats.get_mut(e).ok()) {
            s.sheet.set_keeps_health(on);
        }
    }
}

/// The `god [on|off]` console command for `player`, this machine's own character.
pub fn add_god_command(app: &mut App, player: StatOwner) {
    app.add_console_command(
        CommandSpec::new("god")
            .help("Your health does not fall: no hit, fall, spell or script kills you (not saved); without a word it flips")
            .param(Param::new("on", ArgKind::Bool).optional()),
        move |inv| {
            let world = &mut *inv.ctx;
            if world.get_resource::<StatIndex>().and_then(|i| i.get(player)).is_none() {
                return Err("no character with stats yet".into());
            }
            // The last word asked, a tick may not have turned it yet (two on one line, a paused game).
            let asked = world.resource::<Messages<KeepHealth>>();
            let asked = asked.get_cursor().read(asked).filter(|m| m.owner == player).last().map(|m| m.on);
            let now = asked.unwrap_or_else(|| world.resource::<HealthKeepers>().contains(player));
            let on = inv.args.flag("on").unwrap_or(!now);
            world.write_message(KeepHealth { owner: player, on });
            inv.log.info(if on { "god mode: on (your health does not fall)" } else { "god mode: off" });
            Ok(())
        },
    );
}
