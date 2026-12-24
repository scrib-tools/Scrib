//! The world's changes become NPC concerns in the game (`AI19c`; world-reactions.md "Pipeline" 1-3):
//! `sf_ai_bevy`'s [`AiConcernPlugin`] on the walkers' ground, fed with each tick's
//! `sf_interaction_bevy` [`WorldChanged`] (doors, lights, breaks, rule changes). The interaction shell
//! never depends on the AI; this module is the game reading its changes for the AI.
//!
//! - **Order**: `FixedUpdate`, after [`WorldChangeSystems`] and before [`AiConcernSystems`] (which runs
//!   after the sight step): a change becomes a concern on the tick it is reported, its witnesses asked then.
//! - **Space**: every change the shell makes today is in the active worldspace (`None`).
//! - **Data**: the feed table is the record db's (`sf.ai.concern_kind` / `sf.ai.concern_feed`; the framework
//!   rows ride in the builtin mod, `bevyrrowind/base/records/`), loaded by [`crate::walkers::add`], and so are the
//!   drives the notice arbiter runs (`sf.ai.drive`, `sf_ai::DEFAULT_DRIVES` in the same table; `AI21b`).
//! - **Discovery** (`AI21b`): [`discover`], `FixedUpdate` in [`AiDiscoverySystems`], runs
//!   `sf_ai_bevy::AiDiscovery::step` at the game clock under Morrowind's stack rules ([`Renewing`], as the
//!   schedule edges): NPCs find the board's concerns at their tier and a winning `Notice` pushes a `Reaction`
//!   investigation the directive drive walks ([`crate::directive_drive`]). Record repeats renewed by the push
//!   move their extras ([`follow_renewed`]). Who is owner, guard or faction-mate to a concern: the game hook
//!   ([`crate::relations`], `AI21c`).

use bevy_app::{App, FixedUpdate};
use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use bevy_log::debug;
use sf_ai_bevy::{AiActor, AiConcernInbox, AiConcernPlugin, AiConcernSystems, AiDiscovery, AiDiscoverySystems};
use sf_controller::GroundProbe;
use sf_interaction_bevy::{WorldChangeSystems, WorldChanged};
use sf_sky_bevy::GameClock;

use crate::directive_drive::DirectiveDrive;
use crate::directives::{AiPackageExtras, Renewing};
use crate::logical::follow_renewed;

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
    app.add_systems(FixedUpdate, discover.in_set(AiDiscoverySystems).run_if(resource_exists::<GameClock>));
    crate::relations::add(app);
    crate::reactions::add(app);
}

/// `FixedUpdate`, [`AiDiscoverySystems`]: one tick of concern discovery and noticing (module docs).
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn discover(
    clock: Res<GameClock>,
    mut disc: AiDiscovery,
    mut actors: Query<(&AiActor, Option<&mut DirectiveDrive>, Option<&mut AiPackageExtras>)>,
) {
    let policy = Renewing::default();
    let mut events = Vec::new();
    let stats = disc.step(clock.now, &policy, &mut events);
    if stats.investigations > 0 {
        debug!("concerns: {} noticed, {} investigation(s) pushed", stats.noticed, stats.investigations);
    }
    follow_renewed(&policy.take(), &events, disc.directives(), &mut actors);
}

/// This tick's world changes, into the AI's inbox.
fn forward_changes(mut changes: MessageReader<WorldChanged>, mut inbox: ResMut<AiConcernInbox>, thinking: Option<Res<sf_ai_bevy::AiThinking>>) {
    if thinking.is_some_and(|t| !t.0) {
        // Nobody notices what happens meanwhile, nor later.
        changes.clear();
        return;
    }
    for c in changes.read() {
        inbox.push(c.0, None);
    }
}
