//! A walker whose path leads over a navmesh link borrows an action body, crosses with the player's own moves
//! (`sf_ai_bevy::link_cross`) and gives it back (nav.md "Links").
//!
//! - **Who may** ([`opt_in`], `ai.nav.link.walkers`): only a walker with a move of its own (`sf.ai.moves_of`) and what an
//!   action body needs ([`Moveset`]: a creature's rig sheet is built, a weapon rig never is) routes over links.
//! - **The loan** (`npc_fighters::promote`): standing at a link it gets the fighter's components under a [`LentBody`],
//!   which keeps its [`Mover`]. To the AI it stays a walker: not hostile, no engagement, no token. Its corridor, its
//!   `Walker` and what it is at stay on it.
//! - **Back** ([`settle`]): as soon as it stands again after the link, whatever `mw.combat.npc.demote_s` says. A fight that
//!   starts meanwhile keeps the body: the loan ends, a move under way is finished, a wait at the ledge is not.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::info;
use mw_actors::{CREATURE_KIND, LEVELED_CREATURE_KIND, NPC_KIND};
use mw_walkers_bevy::physics::Dead;
use sf_action::RuleKey;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_ai_bevy::link_cross::{Crossing, LentBody, LinkCrossSettings};
use sf_anim_bevy::AnimLod;
use sf_character_bevy::{Character, CharacterBody};
use sf_combat::{CompiledSheet, Vitals};
use sf_combat_bevy::npc::NpcEngage;
use sf_combat_bevy::Combatant;
use sf_controller_bevy::Mover;
use sf_nav::{LinkLimits, PolyFlags};
use sf_nav_bevy::{LinkAnswer, LinkFailure, NavCorridor};
use sf_stats_bevy::{StatTableRes, Stats};

use crate::combat::{CombatTuning, PlayerCombat, Stance};
use crate::creature_fighters::CreatureRigs;
use crate::npc_fighters::{ActionSet, Dying, IDLE_MOVE, NpcFighter, nearest, weapons_out};
use crate::takeover::Downed;

/// How far the drawn body may be off its own when a walker takes it back, m.
// tunables: const (below what an eye sees of a correction that is dying out)
const SETTLED_M: f32 = 0.01;

/// What a dressed record needs to become an action character: a sheet of moves and a living body.
#[derive(SystemParam)]
pub(crate) struct Moveset<'w> {
    combat: Option<Res<'w, PlayerCombat>>,
    table: Option<Res<'w, StatTableRes>>,
    rigs: Res<'w, CreatureRigs>,
}

impl Moveset<'_> {
    /// The sheet (a creature's own, C6f; the player's for a person) and the vitals it starts with.
    pub(crate) fn of(&self, character: &Character, body: &CharacterBody, stats: &Stats) -> Option<(&CompiledSheet, Vitals)> {
        let Character::Record { kind, .. } = character else { return None };
        let person = self.combat.as_ref()?.sheet.as_ref()?;
        let sheet = match &**kind {
            NPC_KIND => person,
            // Built off the frame (`creature_fighters::start_rig_builds`): until then it waits as a walker.
            CREATURE_KIND | LEVELED_CREATURE_KIND => self.rigs.ready(&body.skeleton)?,
            _ => return None,
        };
        let table = &self.table.as_ref()?.0;
        let vitals = crate::vitals::vitals_of(&stats.view(table), crate::vitals::roles(table)?, None);
        (vitals.health.cur > 0.0).then_some((sheet, vitals))
    }
}

type Walkers = (&'static Character, &'static CharacterBody, &'static Stats, &'static mut NavCorridor);

/// Who routes over links, live (module docs, "Who may").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn opt_in(settings: Res<LinkCrossSettings>, moveset: Moveset, mut walkers: Query<Walkers, (With<Mover>, Without<Dead>)>) {
    for (character, body, stats, mut nav) in &mut walkers {
        let may = settings.walkers && nav.filter.links.limits != Some(LinkLimits::NONE) && moveset.of(character, body, stats).is_some();
        if may == nav.filter.uses_links() {
            continue;
        }
        let filter = nav.filter.clone();
        nav.filter = if may { filter.with_links() } else { filter.excluding(PolyFlags::LINK) };
        if nav.at_link().is_none() {
            // The path under way was asked for by the other rule.
            nav.corridor = None;
        }
    }
}

type Lent = (
    Entity,
    &'static LentBody,
    &'static ActionBody,
    &'static ActionCharacter,
    &'static Combatant,
    &'static CharacterBody,
    &'static NavCorridor,
    Has<Crossing>,
    Option<&'static NpcEngage>,
);

/// Loans that end (module docs, "Back"), and fighters that no longer wait at a ledge.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn settle(
    mut commands: Commands,
    tuning: Option<Res<CombatTuning>>,
    weapons: Query<(&ActionBody, &Stance)>,
    lent: Query<Lent, (Without<Downed>, Without<Dying>)>,
    mut fighters: Query<(&mut NavCorridor, Option<&Crossing>), (With<NpcFighter>, Without<LentBody>)>,
    mut lods: Query<&mut AnimLod>,
) {
    for (mut nav, crossing) in &mut fighters {
        if nav.at_link().is_some() && !crossing.is_some_and(Crossing::under_way) {
            nav.answer_link(LinkAnswer::Failed(LinkFailure::Interrupted));
        }
    }
    if lent.is_empty() {
        return;
    }
    let params = tuning.map_or_else(mw_combat::npc::NpcParams::default, |t| t.npc);
    let weapons = weapons_out(&weapons);
    let idle = RuleKey::of(IDLE_MOVE);
    for (root, loan, body, character, combatant, dressed, nav, crossing, engage) in &lent {
        if engage.is_some_and(|e| e.target.is_some()) || params.promotes(nearest(body.loco.position, &weapons)) {
            commands.entity(root).remove::<LentBody>();
            info!("combat: {root} keeps its lent body, a fight began");
            continue;
        }
        let stands = character.state.mov == idle && body.loco.grounded.is_some() && body.correction.offset.length() < SETTLED_M;
        if crossing || nav.at_link().is_some() || combatant.fighter.dead() || !stands {
            continue;
        }
        let mut mover = loan.0.clone();
        mover.loco = body.loco.clone();
        mover.frame_origin = body.frame_origin;
        mover.snap();
        // The mover first: a loan that ends without one is a body lost to a fight (`mw_walkers_bevy` `body_lost.rs`).
        commands.entity(root).insert(mover).remove::<(ActionSet, LentBody)>();
        if let Ok(mut lod) = lods.get_mut(dressed.body) {
            lod.forced = None;
        }
    }
}

#[cfg(test)]
#[path = "link_bodies_tests.rs"]
mod tests;
