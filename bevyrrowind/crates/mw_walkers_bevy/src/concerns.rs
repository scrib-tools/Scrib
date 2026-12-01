//! The world's changes become NPC concerns in the game (`AI19c`; world-reactions.md "Pipeline" 1-3):
//! `sf_ai_bevy`'s [`AiConcernPlugin`] on the walkers' ground, fed with each tick's
//! `sf_interaction_bevy` [`WorldChanged`] (doors, lights, breaks, rule changes). The interaction shell
//! never depends on the AI; this module is the game reading its changes for the AI.
//!
//! - **Order**: `FixedUpdate`, after [`WorldChangeSystems`] and before [`AiConcernSystems`] (which runs
//!   after the sight step): a change becomes a concern on the tick it is reported, its witnesses asked then.
//! - **Space**: every change the shell makes today is in the active worldspace (`None`).
//! - **Data**: the feed table is the record db's (`sf.ai.concern_kind` / `sf.ai.concern_feed`; the framework
//!   rows ride in the builtin mod, `mw_mods::BASE_RECORDS`), loaded by [`crate::walkers::add`].

use bevy_app::{App, FixedUpdate};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use sf_ai_bevy::{AiConcernInbox, AiConcernPlugin, AiConcernSystems};
use sf_controller::GroundProbe;
use sf_interaction_bevy::{WorldChangeSystems, WorldChanged};

/// Adds the concern board on ground `G` and the forwarder (needs the sight plugin, [`crate::sight::add`]).
pub fn add<G: GroundProbe + Resource>(app: &mut App) {
    if !app.is_plugin_added::<AiConcernPlugin<G>>() {
        app.add_plugins(AiConcernPlugin::<G>::default());
    }
    app.configure_sets(FixedUpdate, AiConcernSystems.after(WorldChangeSystems)).add_systems(
        FixedUpdate,
        forward_changes
            .after(WorldChangeSystems)
            .before(AiConcernSystems)
            .run_if(resource_exists::<Messages<WorldChanged>>),
    );
}

/// This tick's world changes, into the AI's inbox.
fn forward_changes(mut changes: MessageReader<WorldChanged>, mut inbox: ResMut<AiConcernInbox>) {
    for c in changes.read() {
        inbox.push(c.0, None);
    }
}
