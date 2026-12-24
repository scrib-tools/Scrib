//! NPC fighters (C17a; combat-adapter.md "NPC fighters (C17a)"): a world NPC near a drawn weapon becomes an action
//! character on its own entity, so it takes hits, reacts and dies like the dummies; without AI it never strikes back.
//!
//! - **Promotion** ([`promote`], fixed tick, before `ActionSystems::Command`): a living, non-`Dormant` `NPC_` walker
//!   (a dressed root with a `Mover`, no `ActionDriven`) within `mw.combat.npc.promote_radius_m` of a body whose
//!   [`Stance`] is drawn or drawing, or one the AI engaged with a target (`sf_combat_bevy::npc::NpcEngage`, written by
//!   `sf_ai_bevy::fighter`, `AI15c`: an NPC that chose to fight). In one command its `Mover` (same `Locomotion`, `MoverParams`, `frame_origin`)
//!   becomes an `ActionBody`, with `ActionCharacter` (the player's sheet as moveset), a `Combatant` (its own sheet's
//!   health and fatigue, **not hostile**: the AI sets that), `walkers::ActionDriven` (so `walkers::attach` doesn't
//!   rebuild a walker), [`NpcFighter`] and a `PlayerFeed` on its own animator. Order: by placement key. Ids: from
//!   [`NPC_FIGHTER_IDS`], never reused. A walker a shot struck ([`StruckByShot`]) is promoted too, however far the weapon. Every walker system queries `Mover`, so they skip it; what it was at (a seat, a
//!   cup in the hand) ends with the `Mover` (`mw_walkers_bevy` `body_lost.rs`), a turn clip too (`sf_controller_bevy`
//!   `end_turn`; the body is drawn on from where it was, `ActionBody::drawn_at`). One in a slot's pose stands up beside it.
//!   Who follows or leads somebody walks on as a fighter while it has no fight (`sf_ai_bevy::fighter`, `AiWalks`).
//! - **Demotion** ([`demote`]): alive, not `Downed`, not engaged with a target, in its idle move, with no drawn weapon within the radius +
//!   `mw.combat.npc.demote_margin_m` for `mw.combat.npc.demote_s`: the action components and `ActionDriven` go, and
//!   `walkers::attach` rebuilds the walker where it stands (the wander restarts).
//! - **The weapon** ([`bring_out`]): in the hand from the first tick it is engaged with a target until its demotion; a corpse keeps
//!   holding it. A bystander promoted by somebody else's drawn weapon leaves its own away. It appears there: no draw clip plays.
//! - **A loan** for a navmesh link takes the same components and gives them back at once: [`crate::link_bodies`].
//! - **Death** ([`bury`], the tick after its `CombatantDied`, after the takeover asked the physics hook): taken by the
//!   layer (Delirium's dying window and fall, BG-168), the root is only marked `Dead`; else a `walkers::physics::Kill`
//!   with the killing blow (the death move's push, else none), which the walkers answer with the `dead` clip and the
//!   limp ragdoll (`Dead`). Either way the corpse loses its action components but keeps `ActionDriven` (`attach`
//!   doesn't filter `Dead`), and gets a `CorpseShape` (its feet and capsule at death) so the focus ray finds it to
//!   search (`mw_rpg_bevy::body_loot`).
//!   One killed in the middle of a mantle or vault falls clear of it first.
//! - **The dressed character** ([`Dressed`]): a combatant's own `Character` (a promoted NPC) or its avatar child's
//!   (the player, the dummies), the one lookup of the sheet link, armour, poise outfit, hit materials and feed.
//!
//! Not saved as fighters: a save during a fight loads walkers (gap).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::SystemParam;
use bevy_log::prelude::*;
use bevy_math::prelude::*;
use bevy_time::prelude::*;
use mw_walkers_bevy::performer::WalkerBody;
use mw_walkers_bevy::physics::{Dead, Kill};
use mw_walkers_bevy::slot_use::WalkerSlotUse;
use mw_walkers_bevy::walkers::ActionDriven;
use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick, PhysicsHandBack};
use sf_ai::Pin;
use sf_ai_bevy::AiPin;
use sf_ai_bevy::link_cross::{LentBody, LinkCrossPlugin};
use sf_anim_bevy::{AnimLod, AnimTier};
use sf_character::Readiness;
use sf_character_bevy::{Character, CharacterBody, CharacterPlacement, CharacterReadiness};
use sf_combat_bevy::lock::Lockable;
use sf_combat_bevy::npc::NpcEngage;
use sf_combat_bevy::{CombatSystems, Combatant, CombatantDied};
use sf_controller_bevy::{Dormant, Held, Mover};
use sf_coords::WorldPos;
use sf_nav_bevy::NavCorridor;
use sf_stats_bevy::Stats;

use crate::avatar::PlayerFeed;
use crate::combat::{CombatTuning, Stance};
use crate::dummy::KnockdownPrimed;
use crate::fighter_arms::{self, FighterArms, PutAway};
use crate::link_bodies::{Moveset, opt_in, settle};
use crate::takeover::{Downed, take_over};
use crate::vitals::{CombatSheet, VitalsSystems};

/// The first promoted NPC's character id: above the player (1) and any level's dummies (2..).
pub const NPC_FIGHTER_IDS: u64 = 1 << 32;
/// The action rules' idle move (where a fighter may become a walker again).
pub(crate) const IDLE_MOVE: &str = "loco";
/// Height of a killing blow without a push of its own above the feet, m (the chest, as the console `kill`).
// tunables: const (where a zero push lands changes nothing: a marker point, as the console kill)
const CHEST_M: f32 = 1.0;

/// A world NPC promoted to an action character (module docs): `away_s` counts the seconds without a drawn weapon
/// in the keep band, on a lent body ([`crate::link_bodies`]) those since it last stood.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct NpcFighter {
    pub away_s: f32,
}

/// A promoted fighter that died at this action tick: buried the tick after ([`bury`]).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dying(pub u32);

/// Died in the middle of a mantle or vault: buried once it fell clear of what it was crossing, not inside it.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Falls;

/// Ticks after which a body that finds no ground ([`Falls`]) is buried where it is.
// tunables: const (a way out for a body that left the world, not a feel value)
const FALL_TICKS: u32 = 180;

/// A shot struck this walker: it becomes a fighter on the next tick, so the hit can land.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StruckByShot;

/// The next promoted NPC's character id.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NpcFighterIds(pub u64);

impl Default for NpcFighterIds {
    fn default() -> Self {
        Self(NPC_FIGHTER_IDS)
    }
}

/// A combatant's dressed character (module docs): its own when it has one, else its first child's.
#[derive(SystemParam)]
pub struct Dressed<'w, 's> {
    characters: Query<'w, 's, &'static Character>,
    children: Query<'w, 's, &'static Children>,
}

impl Dressed<'_, '_> {
    /// `body`'s dressed character entity and record.
    pub fn of(&self, body: Entity) -> Option<(Entity, &Character)> {
        if let Ok(c) = self.characters.get(body) {
            return Some((body, c));
        }
        self.children.get(body).ok()?.iter().find_map(|child| self.characters.get(child).ok().map(|c| (child, c)))
    }
}

/// The NPC fighter systems. Called from `combat::add`.
pub(crate) fn add(app: &mut App) {
    if !app.is_plugin_added::<LinkCrossPlugin>() {
        app.add_plugins(LinkCrossPlugin);
    }
    app.add_message::<Kill>()
        .init_resource::<NpcFighterIds>()
        .init_resource::<crate::creature_fighters::CreatureRigs>()
        .init_resource::<crate::creature_fighters::RigRules>()
        .add_systems(Update, (crate::creature_fighters::start_rig_builds, crate::creature_fighters::finish_rig_builds).chain())
        // The conditions are asked where their systems stand, so whoever `promote` made a fighter counts in the same tick. All
        // a fighter is given goes with it: there is nothing to clear once the last one is gone.
        .add_systems(
            FixedUpdate,
            (opt_in, promote, (bring_out, demote, settle).chain().run_if(any_with_component::<NpcFighter>)).chain().before(ActionSystems::Command),
        )
        .add_systems(FixedUpdate, mark_dying.in_set(CombatSystems::Apply).after(VitalsSystems::Deaths).run_if(any_with_component::<NpcFighter>))
        .add_systems(FixedUpdate, bury.after(take_over).before(ActionSystems::Move).run_if(any_with_component::<Dying>));
}

/// Whether a stance has the weapon out or coming out.
fn drawn(stance: Stance) -> bool {
    match stance {
        Stance::Drawn => true,
        Stance::Changing(change) => change.to == Readiness::Drawn,
        Stance::Sheathed => false,
    }
}

/// The feet of every body with a drawn (or drawing) weapon.
pub(crate) fn weapons_out(bodies: &Query<(&ActionBody, &Stance)>) -> Vec<WorldPos> {
    bodies.iter().filter(|(_, s)| drawn(**s)).map(|(b, _)| b.loco.position).collect()
}

/// The distance to the nearest of `weapons`, m.
pub(crate) fn nearest(at: WorldPos, weapons: &[WorldPos]) -> f32 {
    weapons.iter().map(|w| at.delta_f32(*w).length()).fold(f32::INFINITY, f32::min)
}

/// Walkers [`promote`] reads.
type Walkers = (
    Entity,
    &'static Character,
    &'static CharacterBody,
    &'static Mover,
    &'static Stats,
    Option<&'static CharacterPlacement>,
    Option<&'static WalkerSlotUse>,
    Option<&'static NpcEngage>,
    Has<StruckByShot>,
    (Option<&'static NavCorridor>, Option<&'static WalkerBody>, Option<&'static AiPin>, Has<Held>),
);

/// Whether a walker stands at a link and nothing keeps it there.
fn crosses((nav, body, pin, held): (Option<&NavCorridor>, Option<&WalkerBody>, Option<&AiPin>, bool)) -> bool {
    nav.is_some_and(|n| n.at_link().is_some()) && !held && !body.is_some_and(WalkerBody::greets) && pin.is_none_or(|p| p.0 != Pin::Dialogue)
}

/// Promotes walkers near a drawn weapon, and lends one at a link its body ([`crate::link_bodies`]; module docs, "Promotion").
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments)] // system parameters
pub(crate) fn promote(
    mut commands: Commands,
    tuning: Option<Res<CombatTuning>>,
    moveset: Moveset,
    mut ids: ResMut<NpcFighterIds>,
    weapons: Query<(&ActionBody, &Stance)>,
    walkers: Query<Walkers, (Without<Dormant>, Without<Dead>, Without<ActionDriven>)>,
    mut lods: Query<&mut AnimLod>,
) {
    let weapons = weapons_out(&weapons);
    let params = tuning.map_or_else(mw_combat::npc::NpcParams::default, |t| t.npc);
    // Near a drawn weapon, or engaged by the AI with someone (AI15c: an NPC that chose to fight).
    let fights = |w: &<Walkers as QueryData>::Item<'_, '_>| w.7.is_some_and(|e| e.target.is_some()) || w.8 || params.promotes(nearest(w.3.loco.position, &weapons));
    let mut near: Vec<_> = walkers
        .iter()
        .filter_map(|w| {
            let lent = !fights(&w);
            (!lent || crosses(w.9)).then_some((w, lent))
        })
        .collect();
    near.sort_by_key(|(w, _)| w.5.map_or(u128::from(w.0.to_bits()), |p| p.0.0));
    for ((root, character, body, mover, stats, _, slot, ..), lent) in near {
        // Not built yet, or dead: it waits as a walker.
        let Some((sheet, vitals)) = moveset.of(character, body, stats) else { continue };
        let p = mover.params;
        let id = CharacterId(ids.0);
        ids.0 += 1;
        let measures = CharacterParams { gravity: p.gravity, height: p.height, radius: p.radius, ..CharacterParams::default() };
        let mut character = ActionCharacter::new(id, ActionState::new(RuleKey::of(IDLE_MOVE)), measures);
        character.state.mode.moveset = Some(sheet.key);
        let mut fighter = mw_combat::fighter(id, sheet, 1.0, 0.0, (p.radius, p.height), false);
        fighter.vitals = vitals;
        fighter.hurt.rig_scale = mover.body_scale.y;
        let mut feed = PlayerFeed::default();
        feed.animator = Some(body.body);
        let mut loco = mover.loco.clone();
        if let Some(beside) = slot.and_then(WalkerSlotUse::beside) {
            loco.position = beside;
        }
        let mut action = ActionBody::new(loco, p, mover.frame_origin);
        if mover.turning() {
            // Mid turn clip: the drawn body catches up from where it is.
            action = action.drawn_at(Mover::yaw_of(mover.drawn().rotation));
        }
        if lent {
            // Before the mover goes: what it was at stays (`mw_walkers_bevy` `body_lost.rs`).
            commands.entity(root).insert(LentBody(mover.clone()));
        }
        commands.entity(root).remove::<(Mover, StruckByShot)>().insert((
            action,
            character,
            Combatant::new(fighter),
            NpcFighter::default(),
            ActionDriven,
            feed,
            Lockable::of_height(p.height),
        ));
        if let Ok(mut lod) = lods.get_mut(body.body) {
            lod.forced = Some(AnimTier::A0);
        }
        info!("combat: {root} is {} (id {}, health {:.0})", if lent { "crossing a link" } else { "a fighter" }, id.0, vitals.health.cur);
    }
}

/// Fighters [`bring_out`] reads.
type Engaged = (Entity, &'static NpcEngage, Option<&'static CharacterReadiness>);

/// A fighter with somebody to fight has its weapon out (module docs, "The weapon").
pub(crate) fn bring_out(mut commands: Commands, fighters: Query<Engaged, (With<NpcFighter>, Without<Dying>)>) {
    for (root, engage, readiness) in &fighters {
        if engage.target.is_some() && readiness.is_none_or(|r| r.0 != Readiness::Drawn) {
            commands.entity(root).insert(CharacterReadiness(Readiness::Drawn));
        }
    }
}

/// Fighters [`demote`] reads.
type Fighters = (
    Entity,
    &'static mut NpcFighter,
    &'static ActionBody,
    &'static ActionCharacter,
    &'static Combatant,
    &'static CharacterBody,
    Option<&'static NpcEngage>,
    Option<&'static PutAway>,
);

/// Demotes fighters left alone long enough (module docs, "Demotion").
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn demote(
    mut commands: Commands,
    time: Res<Time>,
    tuning: Option<Res<CombatTuning>>,
    weapons: Query<(&ActionBody, &Stance)>,
    mut fighters: Query<Fighters, (Without<Downed>, Without<Dying>, Without<LentBody>)>,
    mut lods: Query<&mut AnimLod>,
) {
    let params = tuning.map_or_else(mw_combat::npc::NpcParams::default, |t| t.npc);
    let weapons = weapons_out(&weapons);
    let idle = RuleKey::of(IDLE_MOVE);
    for (root, mut npc, body, character, combatant, dressed, engage, put_away) in &mut fighters {
        // Engaged with someone (the AI's fight, AI15c): kept whatever the weapons.
        if engage.is_some_and(|e| e.target.is_some()) || params.keeps(nearest(body.loco.position, &weapons)) {
            npc.away_s = 0.0;
            continue;
        }
        npc.away_s += time.delta_secs();
        if npc.away_s < params.demote_s || combatant.fighter.dead() || character.state.mov != idle {
            continue;
        }
        commands.entity(root).remove::<ActionSet>().insert(CharacterReadiness(Readiness::Sheathed));
        fighter_arms::lay_down(&mut commands, root, put_away);
        if let Ok(mut lod) = lods.get_mut(dressed.body) {
            lod.forced = None;
        }
        info!("combat: {root} is a walker again");
    }
}

/// A promoted fighter's death (combat's own or its sheet's) marks it [`Dying`].
pub(crate) fn mark_dying(mut commands: Commands, tick: Res<ActionTick>, mut deaths: MessageReader<CombatantDied>, fighters: Query<&ActionBody, (With<NpcFighter>, Without<Dying>)>) {
    for died in deaths.read() {
        if let Ok(body) = fighters.get(died.who) {
            commands.entity(died.who).try_insert(Dying(tick.0.0));
            if body.traversing() {
                commands.entity(died.who).try_insert(Falls);
            }
        }
    }
}

/// What makes a walker an action character: all of it goes when it walks again.
pub(crate) type ActionSet = (ActionBody, ActionCharacter, Combatant, CombatSheet, NpcFighter, ActionDriven, PlayerFeed, PhysicsHandBack, KnockdownPrimed, Lockable, FighterArms);

/// What a dead fighter loses (it keeps `ActionDriven`, module docs).
type Corpse = (ActionBody, ActionCharacter, Combatant, CombatSheet, NpcFighter, (Dying, Falls), Downed, PlayerFeed, PhysicsHandBack, (KnockdownPrimed, Lockable), LentBody, FighterArms);

/// Fighters [`bury`] reads.
type ToBury = (Entity, &'static Dying, &'static ActionBody, &'static ActionCharacter, Option<&'static Downed>, Has<Falls>);

/// The tick after a fighter's death, once the takeover asked the physics hook: [`Kill`] it with the killing blow
/// and leave a corpse (module docs, "Death").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn bury(
    mut commands: Commands,
    tick: Res<ActionTick>,
    tuning: Option<Res<CombatTuning>>,
    dying: Query<ToBury>,
    mut kills: MessageWriter<Kill>,
) {
    let per_mv = tuning.map_or_else(|| mw_combat::react::KNOCKDOWN_IMPULSE_PER_MV.default_value(), |t| t.knockdown_impulse_per_mv);
    for (root, &Dying(at), body, character, downed, falls) in &dying {
        if tick.0.0 <= at {
            continue;
        }
        // The focus ray's shape of the corpse (the search prompt): combat's mover goes with the action components.
        let shape = crate::CorpseShape { feet: body.loco.position, radius: body.params.radius, height: body.params.height };
        if downed.is_some_and(|d| d.terminal && d.taken.is_some()) {
            // The physics layer has the death (its fall, then the frozen corpse): no limp ragdoll on top.
            commands.entity(root).insert((Dead, shape)).remove::<Corpse>();
            info!("combat: {root} died, its body the physics layer's");
            continue;
        }
        if falls && (body.traversing() || body.loco.grounded.is_none()) && tick.0.0.wrapping_sub(at) < FALL_TICKS {
            continue;
        }
        let feet = body.loco.position;
        let (point, impulse) = character
            .output
            .takeover
            .map_or((feet.offset(Vec3::Y * CHEST_M), Vec3::ZERO), |push| (feet.offset(push.point), crate::takeover::impulse(&push, per_mv)));
        kills.write(Kill { root, point, impulse });
        commands.entity(root).insert(shape).remove::<Corpse>();
        info!("combat: {root} died, a corpse ({:.0} N·s)", impulse.length());
    }
}
