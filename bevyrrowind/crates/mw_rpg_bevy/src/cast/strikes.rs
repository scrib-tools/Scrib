//! A weapon that casts when it strikes (effects-adapter.md "As built (A6, weapons that cast when they strike)"): a landed
//! melee blow casts the "cast on strike" enchantment of the weapon that dealt it, for the player, NPCs and creatures alike.
//! Off (`magic.strikes.enabled`, the default until the owner has tried it) a blow is only a blow.
//!
//! - **What strikes**: every [`HitLanded`], a guarded one too; a miss and a dodge are none. Each body struck is one strike.
//! - **With what**: the player's [`Wielded`] weapon, so a swap during a blow changes nothing. Another fighter's: the one its
//!   store has in hand, else what it holds in the dark, else its record's own (the list its corpse is searched for).
//! - **Paid first** (the cast-on-use cost, by the attacker's own Enchant): too little charge casts nothing, and the player is
//!   told once per weapon. The player trains Enchant.
//! - **Lands** ([`lands`], one tick later): the self entries on the attacker, touch *and* target entries on the victim; no
//!   bolt flies. A victim the blow killed still gets them, which trapping a soul needs.
//! - **A living NPC's charge** ([`StrikeCharge`]) stays on its body until the corpse is searched, and is not saved: after an
//!   unload or a load its weapon is full.
//!
//! **Arrows, bolts and thrown weapons** are not here: whoever lands them calls [`lands`] with `ammunition` set and pays
//! nothing (the piece itself is the price); the bow's own enchantment is a strike like any other.
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` `apps/openmw/`: `mwmechanics/combat.cpp`
//! `applyOnStrikeEnchantment` 49-69 and `projectileHit` 293; `mwmechanics/spellcasting.cpp` `CastSpell::cast` (item) 221-313;
//! `mwclass/npc.cpp` `hit` 573-675 (cast before the block is looked at). Not as there: one blow can strike several bodies,
//! and pays for each; an entry with an area lands on the victim only.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::SystemParam;
use bevy_log::{info, warn};
use mw_actors::body::body_inventory;
use mw_effects::{EnchantTrigger, MwEnchantment};
use mw_player_bevy::combat::Wielded;
use mw_player_bevy::npc_fighters::Dressed;
use mw_player_bevy::vitals::CombatSheet;
use mw_rpg::MwSlot;
use sf_character_bevy::Character;
use sf_combat_bevy::{CombatSystems, HitLanded};
use sf_effects_bevy::EffectCommand;
use sf_effects_bevy::sf_effects::{CastFailReason, Delivery, EffectEntry, ItemKey, Range, RollSeed, SourceRef};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{Loadout, StackId};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatSystems, StatTableRes, StatTick};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_tunables_bevy::rest::when;
use sf_ui_bevy::{Toasts, UiLocalizer};
use tes3::esp::Weapon;

use super::items::{magic_of, spend_charge};
use super::readied::{Plans, reason_key, say};
use crate::breakable::charge_left;
use crate::dialogue::{Rpg, RpgState};
use crate::inventory::ItemRecords;
use crate::worn::Enchantments;

pub const ENABLED: Def<bool> = def!(bool "magic.strikes.enabled" = false)
    .help("A landed melee blow casts its weapon's cast-on-strike enchantment and spends its charge; off: a blow is only a blow")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The strikes' tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// `Enchant_CastOnStrike`, the SKIL use kind of a strike that cast (`components/esm3/loadskil.hpp`).
// tunables: const (record format fact)
pub const CAST_ON_STRIKE: u8 = 3;

/// Salt bit of a strike's seed, so a strike, a cast and an item on the same tick roll apart.
const STRIKE_SEED_SALT: u64 = 1 << 29;

/// The live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrikeSettings {
    pub enabled: bool,
}

impl Default for StrikeSettings {
    fn default() -> Self {
        Self { enabled: ENABLED.default_value() }
    }
}

/// What strikes have left of the weapon of a fighter without a store, on its dressed character (module docs).
#[derive(Component, Clone, Debug, PartialEq)]
pub struct StrikeCharge {
    pub item: RecordId,
    pub left: f32,
    pub max: f32,
}

impl StrikeCharge {
    /// The weapon in `loadout`, the store of the corpse, has this charge; one that has its own keeps it.
    pub(crate) fn leave_in(&self, loadout: &mut Loadout) {
        let Some(stack) = stack_of(loadout, &self.item) else { return };
        if loadout.inventory().get(stack).is_some_and(|s| charge_left(&s.attrs).is_none())
            && let Err(e) = spend_charge(loadout, stack, self.max - self.left, self.max)
        {
            warn!("strike: {} of a corpse stays full: {e:?}", self.item);
        }
    }
}

/// Registers the strikes ([`super::add`] calls it). After the stats step, so what they cast lands on the next tick, when
/// the blow's own damage is on the sheet.
pub(super) fn add(app: &mut App) {
    app.init_resource::<StrikeSettings>()
        .register_tunables(TUNABLES)
        .add_message::<HitLanded>()
        .add_systems(FixedUpdate, cast_strikes.after(CombatSystems::Apply).after(StatSystems::Apply).run_if(when(on_message::<HitLanded>)));
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut StrikeSettings, v| s.enabled = v);
}

/// What `magic` does to whom when a blow of `attacker` lands on `victim`: self entries on the attacker, the rest on the
/// victim. `ammunition`: the thing that struck flew there, and its self entries land on the victim too. Paying is the
/// caller's.
#[must_use]
pub fn lands(magic: &MwEnchantment, item: ItemKey, attacker: StatOwner, victim: StatOwner, rolls: RollSeed, ammunition: bool) -> Vec<EffectCommand> {
    let on_attacker = |e: &&EffectEntry| e.range == Range::OnSelf && !ammunition;
    let entries = &magic.source.effects;
    let landing = |on: StatOwner, entries: Vec<EffectEntry>| {
        let source = SourceRef { record: magic.source.id.clone(), item: Some(item) };
        let delivery = Delivery { source, class: magic.source.class, caster: attacker, entries: entries.into(), rolls, aim: None, depth: 0 };
        (!delivery.entries.is_empty()).then(|| EffectCommand::new(on, vec![delivery.inflict()]))
    };
    let own = landing(attacker, entries.iter().filter(on_attacker).cloned().collect());
    let theirs = landing(victim, entries.iter().filter(|e| !on_attacker(e)).cloned().collect());
    own.into_iter().chain(theirs).collect()
}

/// The first stack of `item`, the one in the weapon hand before any other.
fn stack_of(loadout: &Loadout, item: &RecordId) -> Option<StackId> {
    let is_it = |id: &StackId| loadout.inventory().get(*id).is_some_and(|s| s.item == *item);
    let held = loadout.slot(MwSlot::CarriedRight.id()).filter(is_it);
    held.or_else(|| loadout.inventory().stacks().iter().find(|s| s.item == *item).map(|s| s.id))
}

/// The bag or store of `owner`, if it has one.
pub(super) fn loadout_of(state: &mut RpgState, owner: StatOwner) -> Option<&mut Loadout> {
    match owner {
        StatOwner::Player(_) => Some(&mut state.pc.loadout),
        StatOwner::Actor(key) => Some(&mut state.inventories.get_mut(&key)?.loadout),
    }
}

/// The weapon in the hand of a fighter without a store: what it was given to hold, else its record's own.
fn record_weapon(db: &RecordDb, character: &Character) -> Option<RecordId> {
    let Character::Record { id, state, .. } = character else { return None };
    let mut held = if let Some(held) = &state.held {
        held.iter().filter_map(|h| Some(RecordId::new(h.item.as_str().split('#').next()?))).collect()
    } else {
        let (kind, id) = mw_actors::leveled_pick(db, id)?;
        body_inventory(db, kind, &id)?.held
    };
    held.retain(|item| db.get::<Weapon>(item).is_some());
    (!held.is_empty()).then(|| held.swap_remove(0))
}

/// What struck.
struct Struck {
    item: RecordId,
    kept: Kept,
    /// The charge left; `None`: full.
    left: Option<f32>,
}

/// Where its charge is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kept {
    Stack(StackId),
    /// On the dressed character ([`StrikeCharge`]).
    Body(Entity),
}

/// The fighters and what is in their hands.
#[derive(SystemParam)]
struct Arms<'w, 's> {
    fighters: Query<'w, 's, (&'static CombatSheet, Option<&'static Wielded>)>,
    dressed: Dressed<'w, 's>,
    charges: Query<'w, 's, &'static StrikeCharge>,
    records: Option<Res<'w, ItemRecords>>,
}

impl Arms<'_, '_> {
    /// The weapon `fighter` struck with.
    fn weapon(&self, fighter: Entity, state: &RpgState) -> Option<Struck> {
        let (sheet, wielded) = self.fighters.get(fighter).ok()?;
        let kept = |loadout: &Loadout, stack| {
            let s = loadout.inventory().get(stack)?;
            Some(Struck { item: s.item.clone(), kept: Kept::Stack(stack), left: charge_left(&s.attrs) })
        };
        if let StatOwner::Actor(key) = sheet.owner {
            let store = state.inventories.get(&key).map(|s| &s.loadout);
            return store.and_then(|l| kept(l, l.slot(MwSlot::CarriedRight.id())?)).or_else(|| {
                let (body, character) = self.dressed.of(fighter)?;
                let item = record_weapon(&self.records.as_ref()?.0, character)?;
                let left = self.charges.get(body).ok().filter(|c| c.item == item).map(|c| c.left);
                Some(Struck { item, kept: Kept::Body(body), left })
            });
        }
        let bag = &state.pc.loadout;
        kept(bag, stack_of(bag, wielded?.weapon.as_ref()?)?)
    }
}

/// This tick's landed blows cast what their weapons carry (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn cast_strikes(
    mut hits: MessageReader<HitLanded>,
    (settings, table, tick): (Res<StrikeSettings>, Option<Res<Enchantments>>, Option<Res<StatTick>>),
    (arms, plans, stats): (Arms, Plans, Option<Res<StatTableRes>>),
    rpg: Option<ResMut<Rpg>>,
    mut told: Local<Option<StackId>>,
    (localizer, mut toasts): (Option<Res<UiLocalizer>>, Option<ResMut<Toasts>>),
    mut commands: Commands,
    mut effects: MessageWriter<EffectCommand>,
    mut uses: MessageWriter<StatCommand>,
) {
    let (true, Some(table), Some(mut rpg)) = (settings.enabled, table, rpg) else {
        hits.clear();
        return;
    };
    // The bodies' charges as this tick's strikes leave them: the next strike of the same tick reads them here.
    let mut bodies: Vec<(Entity, StrikeCharge)> = Vec::new();
    for (n, hit) in hits.read().enumerate() {
        let sheet = |e| arms.fighters.get(e).ok().map(|(s, _)| s.owner);
        let (Some(attacker), Some(victim), Some(records)) = (sheet(hit.attacker), sheet(hit.defender), &arms.records) else { continue };
        let Some(Struck { item, kept, left }) = arms.weapon(hit.attacker, &rpg.state) else { continue };
        let magic = magic_of(&records.0, &table.0, &item).filter(|m| m.trigger == EnchantTrigger::OnStrike);
        let Some((magic, cost)) = magic.and_then(|m| Some((m, plans.charge_cost(attacker, m)?))) else { continue };
        let player = matches!(attacker, StatOwner::Player(_));
        let max = magic.max_charge;
        let earlier = bodies.iter().find(|(b, _)| kept == Kept::Body(*b)).map(|(_, c)| c.left);
        let left = earlier.or(left).unwrap_or(max);
        if left < cost {
            if let Kept::Stack(stack) = kept
                && player
                && told.replace(stack) != Some(stack)
                && let Some(toasts) = toasts.as_mut()
            {
                toasts.push(say(localizer.as_deref(), reason_key(CastFailReason::NoCharge), None));
            }
            continue;
        }
        let key = match kept {
            Kept::Stack(stack) => {
                if let Some(Err(e)) = loadout_of(&mut rpg.state, attacker).map(|l| spend_charge(l, stack, cost, max)) {
                    warn!("strike: {item} costs nothing: {e:?}");
                }
                ItemKey(u64::from(stack.0))
            }
            Kept::Body(body) => {
                bodies.retain(|(b, _)| *b != body);
                bodies.push((body, StrikeCharge { item: item.clone(), left: left - cost, max }));
                ItemKey(0)
            }
        };
        info!("strike: {item} of {attacker:?} casts on {victim:?}, {cost} charge");
        let rolls = RollSeed((u64::from(tick.as_ref().map_or(0, |t| t.0)) << 32) | STRIKE_SEED_SALT | n as u64);
        effects.write_batch(lands(magic, key, attacker, victim, rolls, false));
        if player {
            *told = None;
            if let Some(skill) = stats.as_ref().and_then(|t| t.0.find("enchant")) {
                let op = StatOp::UseSkill { skill, use_kind: CAST_ON_STRIKE, scale: 1.0 };
                uses.write(StatCommand::new(attacker, CauseKind::Rules, vec![op]));
            }
        }
    }
    for (body, charge) in bodies {
        commands.entity(body).try_insert(charge);
    }
}
