//! Whether NPCs react to world changes and to what the player shows at all (`MWR1a`; ai-adapter.md "Reactions"):
//! the Modern/Classic switch over the concern tables.
//!
//! - **On** (Modern, default): the record db's concern kinds, feeds and rules (`sf_ai_bevy::load_concern_feeds`):
//!   the framework's rows with Morrowind's answers over them (`mw_mods` `records/reactions.ron`).
//! - **Off** (Classic): empty tables, so no change and no actor state raises a concern and nothing already on the
//!   board is answered (every rung `Ignore`): vanilla NPCs answer crimes only (the crime rules), never an opened door,
//!   a snuffed lamp or a drawn weapon.
//! - **Loading**: the walkers' boot and the live reload (`mw_exterior_bevy::ai_concerns`) both call [`load`], which
//!   keeps the db it loaded ([`ReactionRecords`]) so flipping the switch rebuilds from the latest records.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_ai::{ConcernFeeds, ConcernRules};
use sf_ai_bevy::{AiConcernFeeds, AiConcernRules, AiConcernSystems};
use sf_records::RecordDb;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

pub const REACTIONS: Def<bool> = def!(bool "mw.rules.ai.reactions" = true)
    .help("NPCs notice and answer world changes and what the player shows (an opened door, a snuffed lamp, a drawn weapon, crowding); off = vanilla, where NPCs answer crimes only")
    .source(Source::Owner("owner 2026-10-20: players choose Classic or Modern; 2026-11-11 world reactions are Modern"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The switch's tunables (the game's catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&REACTIONS];

/// Whether the concern tables are loaded, bound from [`REACTIONS`].
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReactionRule(pub bool);

impl Default for ReactionRule {
    fn default() -> Self {
        Self(REACTIONS.default_value())
    }
}

/// The record db the tables were last loaded from (module docs).
#[derive(Resource, Clone)]
pub struct ReactionRecords(pub Arc<RecordDb>);

/// Loads the concern tables from `db`, or empty ones when [`ReactionRule`] is off; returns the refused rows.
pub fn load(world: &mut World, db: Arc<RecordDb>) -> usize {
    let on = world.get_resource::<ReactionRule>().map_or(REACTIONS.default_value(), |r| r.0);
    let refused = if on {
        sf_ai_bevy::load_concern_feeds(world, &db)
    } else {
        world.insert_resource(AiConcernFeeds::new(ConcernFeeds::default()));
        world.insert_resource(AiConcernRules(ConcernRules::default()));
        0
    };
    world.insert_resource(ReactionRecords(db));
    refused
}

/// Installs the switch and the rebuild when it flips.
pub fn add(app: &mut App) {
    app.init_resource::<ReactionRule>();
    let _ = app.add_tunable(&REACTIONS).bind_resource(|r: &mut ReactionRule, v| r.0 = v);
    app.add_systems(FixedUpdate, apply_switch.run_if(resource_changed::<ReactionRule>).before(AiConcernSystems));
}

/// `FixedUpdate`: the switch changed, so the tables are rebuilt from the last records.
#[allow(clippy::needless_pass_by_value)]
fn apply_switch(mut commands: Commands, records: Option<Res<ReactionRecords>>) {
    let Some(records) = records else { return };
    let db = records.0.clone();
    commands.queue(move |world: &mut World| {
        let _ = load(world, db);
    });
}
