//! Which moves a walker may make on a navmesh link (nav.md "Links"): the `sf.ai.moves_of` row of its record
//! (`bevyrrowind/base/records/moves.ron`, keys [`mw_ai::moves`]), less a mantle or vault its own body has no
//! root-motion clip for. [`crate::walkers`] puts them in the corridor's filter at spawn; reloaded records
//! ([`load`]) and move rules reach everybody already there.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_action::{ObstacleClass, Owner, Phase, ProbeNeed, RuleSet};
use sf_action_bevy::ActionRules;
use sf_ai::MovesOf;
use sf_anim_bevy::{AnimAsset, Animator};
use sf_character_bevy::{Character, CharacterBody};
use sf_nav::LinkLimits;
use sf_nav_bevy::{NavCorridor, NavSystems};
use sf_records::{RecordDb, RecordId};
use tes3::esp::{Creature, CreatureFlags, Npc};

use crate::walkers::WalkerContent;

/// The loaded rows.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct LinkMoves(pub MovesOf);

/// Reads `db`'s rows into [`LinkMoves`]; a refused one is logged.
pub fn load(world: &mut World, db: &RecordDb) {
    let (moves, errors) = MovesOf::from_db(db);
    for e in errors {
        warn!("walkers: {e}");
    }
    world.insert_resource(LinkMoves(moves));
}

/// Whether the rows or the move rules are new.
#[allow(clippy::needless_pass_by_value)]
fn changed(moves: Option<Res<LinkMoves>>, rules: Option<Res<ActionRules>>) -> bool {
    moves.is_some_and(|m| m.is_changed()) || rules.is_some_and(|r| r.is_changed())
}

pub(crate) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, refresh.run_if(changed).before(NavSystems::Corridor));
}

/// The row of the record `id` shows (a leveled list as the one it picks).
#[must_use]
pub fn of_record(moves: &MovesOf, db: &RecordDb, id: &RecordId) -> LinkLimits {
    let picked = mw_actors::leveled_pick(db, id).map(|(_, picked)| picked);
    let id = picked.as_ref().unwrap_or(id);
    let keys = if let Some(npc) = db.get::<Npc>(id) {
        mw_ai::moves::npc_keys(id.as_str(), &npc.class)
    } else if let Some(c) = db.get::<Creature>(id) {
        mw_ai::moves::creature_keys(id.as_str(), c.creature_flags.contains(CreatureFlags::BIPED))
    } else {
        return LinkLimits::NONE;
    };
    moves.pick(keys.iter().map(String::as_str))
}

/// Whether `body` has a root-motion clip for every grounded move of `rules` over `class` (at least one).
fn plays(rules: &RuleSet, class: ObstacleClass, body: &AnimAsset) -> bool {
    let root = |slot: &String| {
        let clip = body.graph.slot_clip(slot).and_then(|i| body.clips.get(usize::from(i)));
        clip.is_some_and(|c| c.root_motion.is_some())
    };
    let mut moves = rules.iter().map(|r| &r.rule).filter(|r| {
        matches!(&r.entry.probe, Some(ProbeNeed::Obstacle { classes, .. }) if classes.contains(&class))
            && r.entry.states.contains(&Phase::Grounded)
            && matches!(r.owner, Owner::Warp { .. })
    });
    let mut any = false;
    moves.all(|r| {
        any = true;
        !r.slots.is_empty() && r.slots.iter().all(root)
    }) && any
}

/// `limits` less the mantle and the vault `body` cannot play; without a body or rules it has neither.
#[must_use]
pub fn playable(mut limits: LinkLimits, rules: Option<&RuleSet>, body: Option<&AnimAsset>) -> LinkLimits {
    let has = |class| rules.zip(body).is_some_and(|(r, b)| plays(r, class, b));
    if limits.mantle_m > 0.0 && !has(ObstacleClass::Mantle) {
        limits.mantle_m = 0.0;
    }
    limits.vault = limits.vault && has(ObstacleClass::Vault);
    limits
}

/// What [`limits`](Self::limits) reads.
#[derive(bevy_ecs::system::SystemParam)]
pub(crate) struct MoveSource<'w, 's> {
    moves: Option<Res<'w, LinkMoves>>,
    rules: Option<Res<'w, ActionRules>>,
    animators: Query<'w, 's, &'static Animator>,
}

impl MoveSource<'_, '_> {
    pub(crate) fn limits(&self, db: &RecordDb, id: &RecordId, body: &CharacterBody) -> LinkLimits {
        let row = self.moves.as_ref().map_or(LinkLimits::NONE, |m| of_record(&m.0, db, id));
        let asset = self.animators.get(body.body).ok().map(|a| &*a.asset);
        playable(row, self.rules.as_ref().map(|r| &r.rules), asset)
    }
}

/// The rows or the move rules changed (they may load after the first walkers): everybody's limits again.
#[allow(clippy::needless_pass_by_value)]
fn refresh(content: Option<Res<WalkerContent>>, source: MoveSource, mut walkers: Query<(&Character, &CharacterBody, &mut NavCorridor)>) {
    let Some(content) = content else { return };
    for (character, body, mut nav) in &mut walkers {
        if let Character::Record { id, .. } = character {
            let mut filter = nav.filter.clone();
            filter.links.limits = Some(source.limits(&content.db, id, body));
            nav.set_filter(filter);
        }
    }
}

#[cfg(test)]
#[path = "moves_tests.rs"]
mod tests;
