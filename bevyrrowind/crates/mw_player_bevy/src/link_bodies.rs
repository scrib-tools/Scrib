//! A walker whose path leads over a navmesh link borrows an action body, crosses with the player's own moves
//! (`sf_ai_bevy::link_cross`) and gives it back (nav.md "Links").
//!
//! - **Who may** ([`opt_in`], `ai.nav.link.walkers`): only a walker with a move of its own (`sf.ai.moves_of`) and what an
//!   action body needs ([`Moveset`]: a creature's rig sheet is built, a weapon rig never is) routes over links. A fighter
//!   has its own switch, `ai.nav.link.fighters`, and crosses in its own body while it chases a target (`sf_ai_bevy::chase`).
//!   Nobody who runs away ([`AiFlight`]) does: the flight's way was found over no link, and a shorter one over a ledge
//!   was never checked to keep clear of the threat.
//! - **The loan** (`npc_fighters::promote`): standing at a link it gets the fighter's components under a [`LentBody`],
//!   which keeps its [`Mover`]. To the AI it stays a walker: not hostile, no engagement, no token. Its corridor, its
//!   `Walker` and what it is at stay on it.
//! - **Back** ([`settle`]): as soon as it stands (or swims) again after the link, whatever `mw.combat.npc.demote_s` says. A
//!   fight that starts meanwhile keeps the body: the loan ends, a move under way is finished, a wait at the ledge is not.
//! - **Back early**: when the walkers' processing range puts it to sleep (`Dormant`: the player left its space), and when
//!   it found no place to stand for `ai.nav.link.loan_s`. In the air or inside the edge it goes back to the link's start.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::info;
use bevy_time::prelude::*;
use mw_actors::{CREATURE_KIND, LEVELED_CREATURE_KIND, NPC_KIND};
use mw_walkers_bevy::physics::Dead;
use sf_action::MoveKind;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules};
use sf_ai_bevy::AiFlight;
use sf_ai_bevy::chase::AiChase;
use sf_ai_bevy::link_cross::{Crossing, LentBody, LinkCrossSettings, rests};
use sf_anim_bevy::AnimLod;
use sf_character::Readiness;
use sf_character_bevy::{Character, CharacterBody, CharacterReadiness};
use sf_combat::{CompiledSheet, Vitals};
use sf_combat_bevy::npc::NpcEngage;
use sf_combat_bevy::Combatant;
use sf_controller_bevy::{Dormant, Mover};
use sf_nav::{LinkLimits, PolyFlags};
use sf_nav_bevy::{LinkAnswer, LinkFailure, NavCorridor};
use sf_stats_bevy::{StatTableRes, Stats};

use crate::combat::{CombatTuning, PlayerCombat, Stance};
use crate::creature_fighters::CreatureRigs;
use crate::fighter_arms::{self, PutAway};
use crate::npc_fighters::{ActionSet, Dying, NpcFighter, nearest, weapons_out};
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
    /// The sheet of its moves: a creature's own (C6f), the player's for a person.
    fn moves(&self, character: &Character, body: &CharacterBody) -> Option<&CompiledSheet> {
        let Character::Record { kind, .. } = character else { return None };
        let person = self.combat.as_ref()?.sheet.as_ref()?;
        match &**kind {
            NPC_KIND => Some(person),
            // Built off the frame (`creature_fighters::start_rig_builds`): until then it waits as a walker.
            CREATURE_KIND | LEVELED_CREATURE_KIND => self.rigs.ready(&body.skeleton),
            _ => None,
        }
    }

    /// Its moves and the vitals it starts with.
    pub(crate) fn of(&self, character: &Character, body: &CharacterBody, stats: &Stats) -> Option<(&CompiledSheet, Vitals)> {
        let sheet = self.moves(character, body)?;
        let table = &self.table.as_ref()?.0;
        let vitals = crate::vitals::vitals_of(&stats.view(table), crate::vitals::roles(table)?, None);
        (vitals.health.cur > 0.0).then_some((sheet, vitals))
    }
}

type Routed = (&'static Character, &'static CharacterBody, &'static Stats, &'static mut NavCorridor, Has<NpcFighter>, Option<&'static AiFlight>);

/// How often [`opt_in`] read somebody's health.
#[cfg(test)]
#[derive(Resource, Default)]
pub(crate) struct HealthReads(usize);

/// Who routes over links, live (module docs, "Who may"). The sheet comes last and only for its health: the stats layer
/// writes every sheet each tick, so its change says nothing.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn opt_in(
    settings: Res<LinkCrossSettings>,
    moveset: Moveset,
    mut bodies: Query<Routed, (Or<(With<Mover>, With<NpcFighter>)>, Without<LentBody>, Without<Dead>)>,
    #[cfg(test)] mut reads: Option<ResMut<HealthReads>>,
) {
    let any = settings.walkers || settings.fighters;
    let table = moveset.table.as_ref().filter(|_| any).and_then(|t| Some((&*t.0, crate::vitals::roles(&t.0)?.0)));
    let alive = |stats: &Stats| table.is_some_and(|(table, health)| crate::vitals::health_of(&stats.view(table), health).cur > 0.0);
    for (character, body, stats, mut nav, fighter, flight) in &mut bodies {
        let on = if fighter { settings.fighters } else { settings.walkers };
        let flees = flight.is_some_and(|f| !f.over);
        let able = on && !flees && nav.filter.links.limits != Some(LinkLimits::NONE) && moveset.moves(character, body).is_some();
        #[cfg(test)]
        if let Some(n) = reads.as_mut() {
            n.0 += usize::from(able);
        }
        let may = able && alive(stats);
        if may == nav.filter.uses_links() {
            continue;
        }
        let filter = nav.filter.clone();
        nav.set_filter(if may { filter.with_links() } else { filter.excluding(PolyFlags::LINK) });
    }
}

type Lent = (
    Entity,
    &'static LentBody,
    &'static mut NpcFighter,
    &'static ActionBody,
    &'static ActionCharacter,
    &'static Combatant,
    &'static CharacterBody,
    &'static mut NavCorridor,
    Has<Crossing>,
    Has<Dormant>,
    Option<&'static NpcEngage>,
    Option<&'static PutAway>,
);

/// Loans that end (module docs, "Back"), and fighters that wait at a ledge for a chase that is over.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments)] // system parameters
pub(crate) fn settle(
    mut commands: Commands,
    time: Res<Time>,
    settings: Res<LinkCrossSettings>,
    rules: Option<Res<ActionRules>>,
    tuning: Option<Res<CombatTuning>>,
    weapons: Query<(&ActionBody, &Stance)>,
    mut lent: Query<Lent, (Without<Downed>, Without<Dying>)>,
    mut fighters: Query<(&mut NavCorridor, Option<&Crossing>), (With<NpcFighter>, Without<LentBody>, Without<AiChase>)>,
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
    for (root, loan, mut npc, body, character, combatant, dressed, mut nav, crossing, asleep, engage, put_away) in &mut lent {
        // Asleep first: a weapon near it by its numbers alone is in another space.
        if !asleep && (engage.is_some_and(|e| e.target.is_some()) || params.promotes(nearest(body.loco.position, &weapons))) {
            commands.entity(root).remove::<LentBody>();
            info!("combat: {root} keeps its lent body, a fight began");
            continue;
        }
        // Walking, standing or swimming, in no other move.
        let free = rules.as_ref().and_then(|r| r.rules.get(character.state.mov)).is_some_and(|r| r.rule.kind == MoveKind::Locomotion);
        let stands = free && rests(&body.loco) && body.correction.offset.length() < SETTLED_M;
        npc.away_s = if stands { 0.0 } else { npc.away_s + time.delta_secs() };
        let late = npc.away_s > settings.loan_s;
        let over = stands && !crossing && nav.at_link().is_none();
        if combatant.fighter.dead() || !(over || asleep || late) {
            continue;
        }
        if nav.at_link().is_some() {
            nav.answer_link(LinkAnswer::Failed(if late { LinkFailure::Timeout } else { LinkFailure::Interrupted }));
        }
        if late {
            info!("combat: {root} found no place to stand, its lent body is taken back");
        }
        let mut mover = loan.0.clone();
        mover.loco = loan.place(body).clone();
        mover.frame_origin = body.frame_origin;
        mover.snap();
        // The mover first: a loan that ends without one is a body lost to a fight (`mw_walkers_bevy` `body_lost.rs`).
        commands.entity(root).insert(mover).remove::<(ActionSet, LentBody)>().insert(CharacterReadiness(Readiness::Sheathed));
        fighter_arms::lay_down(&mut commands, root, put_away);
        if let Ok(mut lod) = lods.get_mut(dressed.body) {
            lod.forced = None;
        }
    }
}

#[cfg(test)]
#[path = "link_bodies_tests.rs"]
mod tests;
