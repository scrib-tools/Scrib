//! The quest the host player follows (superfargoth quests.md "Tracked quest"): [`Rpg::quests`] kept with the world.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use sf_rpg::tracked::TrackCommand;
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::{ScreenLabels, ScreenSystems, TrackAsked};

use crate::dialogue::Rpg;

/// `Update`: an open journal pauses virtual time, and the quest is chosen there.
pub(crate) fn add(app: &mut App) {
    app.add_message::<TrackAsked>()
        .add_systems(Update, (localize_labels.before(ScreenSystems::Spawn), (track_asked, follow).chain().after(ScreenSystems::Sync)));
}

/// The journal's track button.
fn track_asked(mut asked: MessageReader<TrackAsked>, mut rpg: ResMut<Rpg>) {
    for TrackAsked(command) in asked.read() {
        rpg.track(command.clone());
    }
}

/// The button's words (English fallbacks in `ScreenLabels::default`).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn localize_labels(localizer: Option<Res<UiLocalizer>>, labels: Option<ResMut<ScreenLabels>>) {
    let (Some(localizer), Some(mut labels)) = (localizer.filter(DetectChanges::is_changed), labels) else { return };
    let labels = &mut *labels;
    for (field, key, args) in [
        (&mut labels.track, "journal-track", &[] as &[&str]),
        (&mut labels.untrack, "journal-untrack", &[]),
        (&mut labels.tracked, "journal-tracked", &["quest"]),
    ] {
        if let Some(words) = localizer.0.template(key, args) {
            *field = words;
        }
    }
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
