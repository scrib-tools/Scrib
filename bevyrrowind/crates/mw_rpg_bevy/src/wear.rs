//! Gear that wears in ordinary fights (combat-adapter.md "As built (BG-395, wear)"): the player's weapon by each hit it
//! lands, the shield by each blow it stops, the worn piece a blow meets by what the armour took off. At 0 the piece comes
//! off, stays in the bag and the player is told ([`ItemBroke`], Fluent `item-broken`); it can't be put on again until it
//! is repaired (`item_use`). Player only: an NPC's outfit comes from its record. Off by default ([`ENABLED`]).
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`:
//! - **Weapon**: `apps/openmw/mwmechanics/combat.cpp` `reduceWeaponCondition` 416-449 (the blow before armour, block and
//!   resistance, times `fWeaponDamageMult`, at least 1; [`wear_points`]). Not a missed roll's point: there is no such roll.
//! - **Shield**: `combat.cpp` `blockMeleeAttack` 150-156 (the whole blow; the armour then takes none of it).
//! - **Armour**: `files/data-mw/scripts/omw/combat/local.lua` `applyArmor` 20-36 (what the armour took off, rounded up,
//!   on one piece; not by a creature's own teeth and claws, the default of `unarmedCreatureAttacksDamageArmor`). The
//!   piece is the place that also sounds and trains ([`StruckMaterial::place`]).
//! - **At 0**: `files/data/scripts/omw/mechanics/globalcontroller.lua` `onModifyItemCondition` 25-33.
//!
//! Differs: no creature's blow wears armour, a skeleton's sword included. The toast is ours.
//!
//! How whole the weapon in the player's hand is counts in what it deals ([`hand_condition`]), switched on or not: bashing wears it and
//! found pieces are worn.

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_log::{debug, info};
use mw_actors::equip::EquipSlot;
use mw_actors::{CREATURE_KIND, LEVELED_CREATURE_KIND};
use mw_game_core::player::PlayerBody;
use mw_interaction::wear_points;
use mw_player_bevy::combat::Wielded;
use mw_player_bevy::defense::HeldCondition;
use mw_player_bevy::hit_feel::ARMOUR_SLOTS;
use mw_player_bevy::npc_fighters::Dressed;
use mw_rpg::{ATTR_HEALTH, MwEquipRules, MwItemClass, MwSlot, item_health, trade_item};
use mw_stats::MwGmst;
use sf_character_bevy::Character;
use sf_combat::GuardResult;
use sf_combat_bevy::{CombatSystems, HitLanded, StruckMaterial};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{AttrValue, Attrs, CharacterRpg, Holder, InventoryError, ItemStack, PlayerId, RpgCommand, StackId};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_tunables_bevy::rest::when;
use sf_ui::{FluentArgs, FluentValue};
use sf_ui_bevy::{Toasts, UiLocalizer};
use tes3::esp::Weapon;

use crate::dialogue::Rpg;
use crate::inventory_ui::item_info;
use crate::stats::MwStats;

/// `mw.rules.item_wear`: fights wear the player's gear. Bashing wears the weapon either way (`bash`).
pub const ENABLED: Def<bool> = def!(bool "mw.rules.item_wear" = false)
    .help("Fights wear the player's weapon, shield and armour; at 0 a piece comes off until it is repaired. Off: only bashing wears the weapon")
    .source(Source::Reference("OpenMW ca5e2576 mwmechanics/combat.cpp reduceWeaponCondition; off until the owner's look"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The wear's tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// The live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WearSettings {
    pub enabled: bool,
}

impl Default for WearSettings {
    fn default() -> Self {
        Self { enabled: ENABLED.default_value() }
    }
}

/// A piece of a player's gear reached condition 0 and came off.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ItemBroke {
    pub player: PlayerId,
    pub item: RecordId,
}

/// Registers the wear (the app calls it beside `bash::add`).
pub fn add(app: &mut App) {
    app.init_resource::<WearSettings>().register_tunables(TUNABLES);
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut WearSettings, v| s.enabled = v);
    app.add_systems(FixedUpdate, hand_condition.before(CombatSystems::Stats).run_if(resource_exists::<Rpg>));
    app.add_message::<ItemBroke>()
        .add_systems(
            FixedUpdate,
            player_wear
                .after(CombatSystems::Apply)
                .run_if(resource_exists::<Rpg>)
                .run_if(resource_exists::<MwStats>)
                .run_if(resource_exists::<Messages<HitLanded>>.and_then(when(on_message::<HitLanded>))),
        )
        .add_systems(Update, say_broken);
}

/// The condition of a weapon or a piece of armour with `attrs`; `None` for what has none (clothes, thrown weapons,
/// arrows and bolts, a record with a maximum of 0).
#[must_use]
pub fn condition(db: &RecordDb, item: &RecordId, attrs: &Attrs) -> Option<i32> {
    let facts = trade_item(db, item).filter(|t| matches!(t.class, MwItemClass::Weapon | MwItemClass::Armor))?;
    facts.max_health.filter(|max| *max > 0).map(|max| item_health(attrs, max))
}

/// A body with a weapon class, and how whole its weapon was.
type Armed = (Entity, Ref<'static, Wielded>, Option<&'static mut HeldCondition>);

/// Keeps the player's [`HeldCondition`] at the piece it fights with. A weapon that is not the one in the hand slot (a test level's, or
/// one changed during the swing) is whole.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn hand_condition(mut commands: Commands, rpg: Res<Rpg>, mut players: Query<Armed, With<PlayerBody>>) {
    for (body, wielded, now) in &mut players {
        if now.is_some() && !rpg.is_changed() && !wielded.is_changed() {
            continue;
        }
        let Some(weapon) = &wielded.weapon else { continue };
        let (pc, db) = (&rpg.state.pc, rpg.records());
        let piece = pc.loadout.slot(MwSlot::CarriedRight.id()).and_then(|s| pc.loadout.inventory().get(s)).filter(|held| held.item == *weapon);
        let best = trade_item(db, weapon).and_then(|t| t.max_health).filter(|max| *max > 0);
        #[allow(clippy::cast_precision_loss, reason = "condition points")]
        let share = piece.zip(best).map_or(1.0, |(p, best)| item_health(&p.attrs, best) as f32 / best as f32);
        let next = HeldCondition { weapon: weapon.clone(), share };
        match now {
            Some(mut now) => _ = now.set_if_neq(next),
            None => _ = commands.entity(body).insert(next),
        }
    }
}

/// Whether `stack` is a weapon or armour at condition 0: it can't be put on (`mwclass/weapon.cpp:293`, `armor.cpp:351`).
#[must_use]
pub fn is_broken(db: &RecordDb, stack: &ItemStack) -> bool {
    condition(db, &stack.item, &stack.attrs).is_some_and(|c| c <= 0)
}

/// What a slot holds that can wear.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    slot: MwSlot,
    stack: StackId,
    pub item: RecordId,
    pub condition: i32,
}

impl Piece {
    /// The piece `pc` has in `slot`, if it has a condition and any left.
    #[must_use]
    pub fn at(pc: &CharacterRpg, db: &RecordDb, slot: MwSlot) -> Option<Self> {
        let stack = pc.loadout.slot(slot.id())?;
        let held = pc.loadout.inventory().get(stack)?;
        let condition = condition(db, &held.item, &held.attrs).filter(|c| *c > 0)?;
        Some(Self { slot, stack, item: held.item.clone(), condition })
    }

    /// Takes `points` off the piece in the host player's hands or on their body; at 0 it comes off and stays in the bag,
    /// its script hears it, and the answer is what to send. The one place gear breaks.
    pub fn wear(self, rpg: &mut Rpg, points: i32) -> Option<ItemBroke> {
        let left = self.condition - points.clamp(0, self.condition);
        let set = RpgCommand::SetStackAttr {
            holder: Holder::Player(PlayerId::HOST),
            stack: self.stack,
            key: RecordId::new(ATTR_HEALTH),
            value: Some(AttrValue::Int(i64::from(left))),
        };
        if rpg.state.pc.apply(set).is_err() || left > 0 {
            return None;
        }
        let before = rpg.worn_stacks();
        let _ = rpg.state.pc.loadout.unequip(self.slot.id());
        rpg.items_hear_worn(&before, None);
        info!("{} broke", self.item);
        Some(ItemBroke { player: PlayerId::HOST, item: self.item })
    }
}

/// The equipment slot of a place on the body a hit can meet ([`ARMOUR_SLOTS`]).
fn slot_of(place: EquipSlot) -> Option<MwSlot> {
    Some(match place {
        EquipSlot::Helmet => MwSlot::Helmet,
        EquipSlot::Cuirass => MwSlot::Cuirass,
        EquipSlot::LeftPauldron => MwSlot::LeftPauldron,
        EquipSlot::RightPauldron => MwSlot::RightPauldron,
        EquipSlot::Greaves => MwSlot::Greaves,
        EquipSlot::Boots => MwSlot::Boots,
        EquipSlot::LeftGauntlet => MwSlot::LeftGauntlet,
        EquipSlot::RightGauntlet => MwSlot::RightGauntlet,
        _ => return None,
    })
}

/// Whether a fighter strikes with its own teeth and claws: every creature (module docs, "Differs").
fn bites(character: &Character) -> bool {
    matches!(character, Character::Record { kind, .. } if [CREATURE_KIND, LEVELED_CREATURE_KIND].contains(&&**kind))
}

/// The landed hits of the tick into the player's gear (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn player_wear(
    settings: Res<WearSettings>,
    stats: Res<MwStats>,
    mut hits: MessageReader<HitLanded>,
    struck: StruckMaterial,
    dressed: Dressed,
    players: Query<Option<&Wielded>, With<PlayerBody>>,
    mut rpg: ResMut<Rpg>,
    mut broke: MessageWriter<ItemBroke>,
) {
    if !settings.enabled {
        hits.clear();
        return;
    }
    for hit in hits.read() {
        let worn = if let Ok(wielded) = players.get(hit.attacker) {
            weapon_wear(&rpg.state.pc, rpg.records(), &stats.gmst, wielded, hit.raw)
        } else if let Ok(wielded) = players.get(hit.defender) {
            if hit.guard == GuardResult::Held {
                shield_wear(&rpg.state.pc, rpg.records(), wielded, hit.raw)
            } else if hit.damage.total() > 0.0 && !dressed.of(hit.attacker).is_some_and(|(_, c)| bites(c)) {
                let slot = struck.place(hit).and_then(|n| slot_of(*ARMOUR_SLOTS.get(n)?));
                slot.and_then(|slot| Piece::at(&rpg.state.pc, rpg.records(), slot)).map(|p| (p, points(hit.absorbed.ceil())))
            } else {
                None
            }
        } else {
            None
        };
        // Written only when something wears: a changed `Rpg` re-dresses the body and refreshes the open screens.
        if let Some((piece, points)) = worn.filter(|(_, points)| *points > 0) {
            debug!("{}: condition {} - {points}", piece.item, piece.condition);
            if let Some(event) = piece.wear(&mut rpg, points) {
                broke.write(event);
            }
        }
    }
}

/// Whole condition points of `amount`, none for less than one or not a number.
#[allow(clippy::cast_possible_truncation, reason = "`as` saturates, NaN is 0")]
fn points(amount: f32) -> i32 {
    (amount as i32).max(0)
}

/// The weapon in the bag that struck, and what a blow of `raw` costs it. A weapon that is not the one in the hand slot (a
/// test level's, or one changed during the swing) wears nothing.
fn weapon_wear(pc: &CharacterRpg, db: &RecordDb, gmst: &MwGmst, wielded: Option<&Wielded>, raw: f32) -> Option<(Piece, i32)> {
    let weapon = wielded?.weapon.as_ref()?;
    let piece = Piece::at(pc, db, MwSlot::CarriedRight).filter(|p| p.item == *weapon)?;
    let points = wear_points(raw * gmst.weapon_damage_mult, piece.condition);
    Some((piece, points))
}

/// The shield that stopped a blow of `raw`; none with a weapon in both hands (the shield is on the back then).
fn shield_wear(pc: &CharacterRpg, db: &RecordDb, wielded: Option<&Wielded>, raw: f32) -> Option<(Piece, i32)> {
    let weapon = wielded.and_then(|w| db.get::<Weapon>(w.weapon.as_ref()?));
    if weapon.is_some_and(|w| mw_actors::held::two_handed(w.data.weapon_type)) {
        return None;
    }
    Some((Piece::at(pc, db, MwSlot::CarriedLeft)?, points(raw)))
}

/// A broken piece's toast: "Iron Longsword is broken."
#[allow(clippy::needless_pass_by_value)] // system parameters
fn say_broken(mut broke: MessageReader<ItemBroke>, rpg: Option<Res<Rpg>>, localizer: Option<Res<UiLocalizer>>, toasts: Option<ResMut<Toasts>>) {
    let (Some(rpg), Some(mut toasts)) = (rpg, toasts) else {
        broke.clear();
        return;
    };
    for ItemBroke { item, .. } in broke.read() {
        let mut args = FluentArgs::new();
        args.set("name", FluentValue::from(item_info(rpg.records(), item).name));
        toasts.push(localizer.as_ref().map_or_else(|| "item-broken".to_owned(), |l| l.0.format("item-broken", Some(&args)).into_owned()));
    }
}

/// Puts one `item` in the host player's bag and on, at `condition` points (`None`: whole). A test level's outfit.
pub fn put_on(rpg: &mut Rpg, item: &str, condition: Option<u32>) -> Result<(), InventoryError> {
    let rules = MwEquipRules::from_records(rpg.records());
    let attrs = condition.map_or_else(Attrs::new, |c| Attrs::new().with(RecordId::new(ATTR_HEALTH), AttrValue::Int(i64::from(c))));
    let loadout = &mut rpg.state.pc.loadout;
    let stack = loadout.add(RecordId::new(item), 1, attrs)?;
    rules.equip(loadout, stack).map(|_| ())
}

#[cfg(test)]
#[path = "wear_tests.rs"]
mod tests;
