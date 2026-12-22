//! The quest the host player follows (superfargoth quests.md "Tracked quest"): [`Rpg::quests`] kept with the world.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use sf_rpg::tracked::TrackCommand;
use sf_ui_screens::ScreenSystems;

use crate::dialogue::Rpg;

/// `Update`: an open journal pauses virtual time, and the quest is chosen there.
pub(crate) fn add(app: &mut App) {
    app.add_systems(Update, follow.after(ScreenSystems::Input));
}

impl Rpg {
    /// Applies the player's command; `false`: it changed nothing.
    pub fn track(&mut self, command: TrackCommand) -> bool {
        let mut next = self.quests.clone();
        let changed = next.apply(command, &self.state.world, self.journal_db());
        self.quests = next;
        changed
    }
}

/// After the world changed. Writes only what changed: a changed [`Rpg`] lays an open journal out again.
fn follow(mut rpg: ResMut<Rpg>) {
    if !rpg.is_changed() {
        return;
    }
    let mut next = rpg.quests.clone();
    if next.follow(&rpg.state.world, rpg.journal_db()) {
        rpg.quests = next;
    }
}

#[cfg(test)]
#[path = "quest_track_tests.rs"]
mod tests;
