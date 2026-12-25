//! The game's half of the world that reacts (superfargoth `docs/specs/magic.md` "The world reacts"; the framework's:
//! [`sf_reactions_bevy`], off in the game: `magic.world.enabled`).
//!
//! - **What arrives** ([`strike`]): where a bolt strikes a body or the world, the tags of its effects' definitions, as wide as its
//!   area. A bolt that runs out in the air tells nobody.
//! - **Bodies** ([`bodies`]): everyone alive whose stats are known is a carrier of the one tag [`BODY`]; what a state does to them
//!   lands on those stats, also when they stand on another entity than the body.
//! - **Rules**: `crate::effects` reads the records, together with the words.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::vitals::CombatSheet;
use mw_walkers_bevy::physics::Dead;
use sf_action_bevy::ActionBody;
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::{Delivery, EffectTable, Tag};
use sf_physics_bevy::Physics;
use sf_reactions_bevy::{Awake, ReactionSettings, ReactionSystems, Reacts, SfReactionsPlugin, Stimulus};
use sf_stats_bevy::Stats;

use super::bolts::{land, land_fields, owner_of};

/// What a body is to the reactions: a word between the code and the records.
pub const BODY: &str = "body.living";

pub(super) fn add(app: &mut App) {
    // A run over another ground probe has added its own before.
    if !app.world().contains_resource::<Awake>() {
        app.add_plugins(SfReactionsPlugin::<Physics>::default());
    }
    app.configure_sets(FixedUpdate, ReactionSystems.after(land).after(land_fields))
        .add_systems(FixedUpdate, bodies.before(ReactionSystems).run_if(|s: Res<ReactionSettings>| s.enabled));
}

/// What arrives where `d` strikes, `radius` m wide; `None`: its effects carry no tags.
pub(super) fn strike(defs: &EffectTable, d: &Delivery, at: WorldPos, radius: f32) -> Option<Stimulus> {
    let mut tags: Vec<Tag> = d.entries.iter().filter_map(|e| defs.get(&e.effect)).flat_map(|def| def.tags.iter().cloned()).collect();
    tags.sort_unstable();
    tags.dedup();
    (!tags.is_empty()).then_some(Stimulus { tags, at, radius })
}

/// Who may be a carrier: where it stands, and whose stats it has.
type Body = (Entity, Option<&'static ActionBody>, Option<&'static Mover>, Option<&'static Stats>, Option<&'static CombatSheet>, Has<PlayerBody>);

/// The living come, the dead go.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn bodies(
    mut commands: Commands,
    new: Query<Body, (Or<(With<ActionBody>, With<Mover>)>, Without<Reacts>, Without<Dead>)>,
    dead: Query<Entity, (With<Reacts>, With<Dead>)>,
) {
    for (entity, action, mover, stats, sheet, player) in &new {
        let Some(owner) = owner_of(stats, sheet, player) else { continue };
        let Some(params) = action.map(|a| &a.params).or_else(|| mover.map(|m| &m.params)) else { continue };
        commands.entity(entity).insert(Reacts { own: vec![Tag::new(BODY)], radius: params.radius, height: params.height, foot: Vec3::ZERO, owner: Some(owner) });
    }
    for entity in &dead {
        commands.entity(entity).remove::<Reacts>();
    }
}
