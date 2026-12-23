//! Whom and what scripts hide and show, handed to the loaded world (`mw_walkers_bevy::hidden`, DQ-7): the overlay flag is
//! set by the call itself (`Rpg::set_enabled`), the body follows at the end of the next fixed tick. Whoever the player is
//! talking to stays until the talk is over, as in `OpenMW`, where the window outlives the body: here a talk whose speaker
//! is gone closes (`dialogue::walk_away`), and the last reply would never be read.

use std::sync::Arc;

use bevy_app::{App, FixedLast};
use bevy_ecs::prelude::*;
use mw_walkers_bevy::hidden::{HideWaits, Toggled, settle_toggled};

use crate::dialogue::{Rpg, talks_with};

pub(crate) fn add(app: &mut App) {
    app.init_resource::<Toggled>()
        .insert_resource(HideWaits(Arc::new(talks_with)))
        .add_systems(FixedLast, hand_over.before(settle_toggled).run_if(resource_exists::<Rpg>));
}

fn hand_over(mut rpg: ResMut<Rpg>, mut toggled: ResMut<Toggled>) {
    // Checked before taking: `Rpg` counts as changed otherwise.
    if rpg.toggled.is_empty() {
        return;
    }
    for id in std::mem::take(&mut rpg.toggled) {
        toggled.push(id);
    }
}
