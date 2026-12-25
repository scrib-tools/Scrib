//! Items whose magic is cast by hand (effects-adapter.md "As built (A6, items cast by hand)"): an enchantment "cast on
//! use", and a scroll's "cast once". Off (`magic.items.enabled`, the default until the owner has tried it) none can be
//! chosen.
//!
//! - **Chosen** ([`PickItem`], and the next-spell key): it takes the spell's place in [`Readied`]. One that can be worn
//!   is put on first and stays chosen only while worn. Not saved: after a load the book's selected spell is ready.
//! - **Cast** at the cast move's release, as a spell: [`ItemCastRequest`] becomes `EffectOp::UseItem` on the next fixed
//!   tick, which weighs the charge ([`mw_effects::cast_charge`]) and delivers the entries as a cast's.
//! - **Spent** ([`spend`]): the outcome takes the charge off that one piece (`mw.charge` on its stack, absent = full;
//!   the rest of the stack splits off), or uses up the scroll, and trains Enchant, never a school.
//! - **Refilled** ([`refill`]): every item in the player's bag, worn or not, by `fMagicItemRechargePerSecond` per second
//!   of play, while this switch or the strikes' ([`super::strikes`]) is on. Read off the game clock at its own speed, so rest, waiting and travel count as `OpenMW` counts them.
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` `apps/openmw/`: `mwmechanics/spellcasting.cpp`
//! `CastSpell::cast` (item) 221-320; `mwmechanics/recharge.cpp` `rechargeItem` 23-37, called for the player's bag by
//! `World::rechargeItems` (`mwworld/worldimp.cpp` 3307) every unpaused frame (`engine.cpp` 296) and for skipped hours
//! divided by the time scale (`World::advanceTime` 802-814); `mwgui/spellmodel.cpp` 108-165 (what is listed);
//! `mwgui/spellwindow.cpp` `onEnchantedItemSelected` 120-153 (choosing wears it); `mwworld/inventorystore.cpp` 633 (taken
//! off, it is no longer chosen). Not as there: the cast move plays (theirs casts at once), the next-spell key passes
//! over what is not worn, a spent piece leaves its stack, and items in containers or on the ground do not refill.

use std::collections::BTreeMap;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_ecs::system::SystemParam;
use bevy_log::{info, warn};
use mw_effects::{EnchantTrigger, MwEnchantment};
use mw_game_core::player::HOST_KEY;
use mw_rpg::ATTR_CHARGE;
use sf_effects_bevy::sf_effects::{EffectEvent, EffectOp, GameMinutes, ItemKey, RollSeed};
use sf_effects_bevy::{EffectClock, EffectCommand, EffectMessage, EffectSystems};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{AttrValue, Attrs, EquipRules, InventoryError, ItemStack, Loadout, PlayerId, StackId};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatIndex, StatTableRes, StatTick, Stats};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_tunables_bevy::rest::when;
use tes3::esp::{Armor, Book, Clothing, Weapon};

use super::readied::{Readied, keep_ready, leaves_by};
use super::strikes::StrikeSettings;
use crate::breakable::charge_left;
use crate::dialogue::Rpg;
use crate::inventory::ItemRecords;
use crate::item_use::{PcEquip, UseItemRequest, apply_item_use};
use crate::worn::Enchantments;

pub const ENABLED: Def<bool> = def!(bool "magic.items.enabled" = false)
    .help("Items with a cast-on-use enchantment and scrolls can be chosen and cast like a spell; off: none can")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The tunables of items cast by hand (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// `Enchant_UseMagicItem`, the SKIL use kind of an item cast by hand (`components/esm3/loadskil.hpp`).
// tunables: const (record format fact)
pub const USE_MAGIC_ITEM: u8 = 1;

/// Salt bit of an item cast's seed, so a cast and an item on the same tick roll apart.
const ITEM_SEED_SALT: u64 = 1 << 30;

/// The live values of [`TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemSettings {
    pub enabled: bool,
}

impl Default for ItemSettings {
    fn default() -> Self {
        Self { enabled: ENABLED.default_value() }
    }
}

/// Makes this stack of the player's bag the one the cast press uses; one that can be worn is put on. One that cannot be
/// cast is left out.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickItem(pub StackId);

/// A player casts the magic of an item they hold, at the release moment. `target` as in [`super::CastRequest`].
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemCastRequest {
    pub player: PlayerId,
    pub stack: StackId,
    pub target: Option<StatOwner>,
}

/// The refill's rate and the clock up to which it was given; `None`: nothing yet (a start, a load, the switch off).
#[derive(Resource, Clone, Copy, Debug)]
struct Refill {
    per_second: f32,
    since: Option<GameMinutes>,
}

/// Registers the choosing, the cast and the charge ([`super::add`] calls it).
pub(super) fn add(app: &mut App) {
    let per_second = app.world().get_resource::<crate::stats::MwStats>().map(|s| mw_effects::recharge_per_second(&s.db));
    app.init_resource::<ItemSettings>()
        .insert_resource(Refill { per_second: per_second.unwrap_or_default(), since: None })
        .register_tunables(TUNABLES)
        .add_message::<PickItem>()
        .add_message::<ItemCastRequest>()
        .add_message::<UseItemRequest>()
        .add_systems(Update, (wear_picked.before(apply_item_use), hold_choice.after(apply_item_use)).chain().before(keep_ready))
        .add_systems(Update, apply_item_casts.run_if(when(on_message::<ItemCastRequest>)))
        .add_systems(FixedUpdate, spend.in_set(super::HearsEffects))
        .add_systems(FixedUpdate, refill.after(crate::effects::feed_clock).before(EffectSystems::Commands));
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut ItemSettings, v| s.enabled = v);
}

/// Another character's bag is in place (a load): its stacks are not the ones chosen, its clock is another, and
/// a spell switch still on its way was not for its book.
pub(crate) fn forget(world: &mut World) {
    if let Some(mut readied) = world.get_resource_mut::<Readied>() {
        readied.forget_item();
        readied.forget_switch();
    }
    if let Some(mut refill) = world.get_resource_mut::<Refill>() {
        refill.since = None;
    }
}

/// The player's bag as something to cast from.
#[derive(SystemParam)]
pub(crate) struct CastItems<'w> {
    settings: Res<'w, ItemSettings>,
    table: Option<Res<'w, Enchantments>>,
    records: Option<Res<'w, ItemRecords>>,
    rpg: Option<Res<'w, Rpg>>,
    equip: Option<Res<'w, PcEquip>>,
}

/// One stack that is cast by hand.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CastItem<'a> {
    pub stack: &'a ItemStack,
    pub magic: &'a MwEnchantment,
    /// It can be cast as it is: worn, or nothing to wear.
    pub at_hand: bool,
}

impl CastItem<'_> {
    /// The charge left; `None`: it keeps none and is used up instead.
    pub fn charge(&self) -> Option<f32> {
        charge_of(self.magic, &self.stack.attrs)
    }
}

impl CastItems<'_> {
    /// Every stack that is cast by hand, in bag order; none while the switch is off.
    pub fn iter(&self) -> impl Iterator<Item = CastItem<'_>> {
        let on = self.settings.enabled;
        self.rpg.iter().filter(move |_| on).flat_map(|rpg| rpg.state.pc.loadout.inventory().stacks()).filter_map(|s| self.of(s))
    }

    /// `stack`, when it is one of [`Self::iter`]'s.
    pub fn get(&self, stack: StackId) -> Option<CastItem<'_>> {
        let rpg = self.rpg.as_ref().filter(|_| self.settings.enabled)?;
        self.of(rpg.state.pc.loadout.inventory().get(stack)?)
    }

    fn of<'a>(&'a self, stack: &'a ItemStack) -> Option<CastItem<'a>> {
        let magic = magic_of(&self.records.as_ref()?.0, &self.table.as_ref()?.0, &stack.item)?;
        if !matches!(magic.trigger, EnchantTrigger::Once | EnchantTrigger::OnUse) {
            return None;
        }
        let worn_only = self.equip.as_ref().is_some_and(|e| e.0.placement(stack).is_some());
        Some(CastItem { stack, magic, at_hand: !worn_only || self.rpg.as_ref()?.state.pc.loadout.is_equipped(stack.id) })
    }

    /// `stack` itself or one just like it that can be cast as it is.
    fn at_hand(&self, stack: &ItemStack) -> Option<CastItem<'_>> {
        self.get(stack.id).filter(|i| i.at_hand).or_else(|| self.iter().find(|i| i.at_hand && i.stack.is_same_kind(&stack.item, &stack.attrs)))
    }

    /// The spell `id` for the player, one made in play too; `None` without a record.
    pub fn spell_name(&self, id: &RecordId) -> Option<String> {
        self.records.as_ref()?.0.get::<tes3::esp::Spell>(id).map(|s| s.name.clone())
    }

    /// Its name for the player.
    pub fn name(&self, item: &RecordId) -> String {
        self.records.as_ref().and_then(|r| item_name(&r.0, item)).unwrap_or_else(|| item.to_string())
    }
}

/// The enchantment of `item`, mapped.
pub(crate) fn magic_of<'a>(db: &RecordDb, table: &'a BTreeMap<RecordId, MwEnchantment>, item: &RecordId) -> Option<&'a MwEnchantment> {
    table.get(&mw_effects::item_enchantment(db, item)?)
}

/// The charge left in a piece with `attrs`; `None`: this magic keeps none (used up at once, or on while worn).
pub(crate) fn charge_of(magic: &MwEnchantment, attrs: &Attrs) -> Option<f32> {
    matches!(magic.trigger, EnchantTrigger::OnStrike | EnchantTrigger::OnUse).then(|| charge_left(attrs).unwrap_or(magic.max_charge))
}

/// The name of an item that can carry an enchantment.
pub(crate) fn item_name(db: &RecordDb, item: &RecordId) -> Option<String> {
    let name = (db.get::<Weapon>(item).map(|i| &i.name))
        .or_else(|| db.get::<Armor>(item).map(|i| &i.name))
        .or_else(|| db.get::<Clothing>(item).map(|i| &i.name))
        .or_else(|| db.get::<Book>(item).map(|i| &i.name))?;
    (!name.is_empty()).then(|| name.clone())
}

/// A pick asks for what is not worn to be put on, before the bag is used this frame; [`hold_choice`] sees what came of it.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn wear_picked(mut picks: MessageReader<PickItem>, items: CastItems, mut readied: ResMut<Readied>, mut wear: MessageWriter<UseItemRequest>) {
    let Some(item) = picks.read().last().and_then(|p| items.get(p.0)) else { return };
    if items.at_hand(item.stack).is_none() {
        wear.write(UseItemRequest { player: PlayerId::HOST, stack: item.stack.id, slot: None });
    }
    readied.asked = Some(item.stack.clone());
}

/// The chosen item follows the pick, and is forgotten when it is gone, taken off or switched off.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn hold_choice(items: CastItems, bolts: Res<super::bolts::BoltSettings>, mut readied: ResMut<Readied>) {
    if readied.asked.is_none() && readied.item.is_none() {
        return;
    }
    let castable = |i: &CastItem| i.at_hand && leaves_by(&i.magic.source.effects, bolts.enabled).is_some();
    // Written only on a change: who draws the readied thing watches the resource.
    if readied.asked.is_some()
        && let Some(asked) = readied.asked.take()
        && let Some(found) = items.at_hand(&asked).filter(castable)
    {
        readied.item = Some(found.stack.id);
    }
    if readied.item.is_some_and(|s| !items.get(s).is_some_and(|i| castable(&i))) {
        readied.item = None;
    }
}

/// Host side of [`ItemCastRequest`]: only the host player, only alive (BG-372), only what they still hold.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn apply_item_casts(
    mut requests: MessageReader<ItemCastRequest>,
    items: CastItems,
    tick: Option<Res<StatTick>>,
    table: Option<Res<StatTableRes>>,
    index: Option<Res<StatIndex>>,
    sheets: Query<&Stats>,
    mut commands: MessageWriter<EffectCommand>,
) {
    let owner = StatOwner::Player(HOST_KEY);
    for (n, request) in requests.read().enumerate() {
        let Some(item) = items.get(request.stack).filter(|i| i.at_hand && request.player == PlayerId::HOST) else {
            warn!("cast: no item {:?} at hand for {:?}", request.stack, request.player);
            continue;
        };
        if super::is_dead(owner, table.as_deref(), index.as_deref(), &sheets) {
            info!("cast: {} refused, the caster is dead", item.stack.item);
            continue;
        }
        let source = &item.magic.source;
        let op = EffectOp::UseItem {
            item: ItemKey(u64::from(request.stack.0)),
            source: source.id.clone(),
            entries: source.effects.clone(),
            cost: source.cost,
            charge: item.charge(),
            target: request.target,
            rolls: RollSeed((u64::from(tick.as_ref().map_or(0, |t| t.0)) << 32) | ITEM_SEED_SALT | n as u64),
        };
        commands.write(EffectCommand::new(owner, vec![op]));
    }
}

/// Takes `spent` off the charge of one piece of `stack`, which keeps its id and stays worn; the others split off full
/// as they were. Returns where the piece is now.
pub fn spend_charge(loadout: &mut Loadout, stack: StackId, spent: f32, max: f32) -> Result<StackId, InventoryError> {
    let held = loadout.inventory().get(stack).ok_or(InventoryError::NoStack(stack))?;
    let (count, had) = (held.count, charge_left(&held.attrs).unwrap_or(max));
    if count > 1 {
        loadout.split(stack, count - 1)?;
    }
    set_charge(loadout, stack, had - spent, max)
}

/// Full is no attribute at all, so a full piece joins its kind again.
fn set_charge(loadout: &mut Loadout, stack: StackId, charge: f32, max: f32) -> Result<StackId, InventoryError> {
    let value = (charge < max).then(|| AttrValue::Float(charge.max(0.0)));
    loadout.set_attr(stack, RecordId::new(ATTR_CHARGE), value)
}

/// What the player's used items cost them: charge or the piece itself, and what they learn from it (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn spend(
    mut events: MessageReader<EffectMessage>,
    magic: Option<Res<Enchantments>>,
    table: Option<Res<StatTableRes>>,
    rpg: Option<ResMut<Rpg>>,
    mut readied: ResMut<Readied>,
    mut out: MessageWriter<StatCommand>,
) {
    let (Some(magic), Some(mut rpg)) = (magic, rpg) else { return };
    let player = StatOwner::Player(HOST_KEY);
    for EffectMessage(event) in events.read() {
        let EffectEvent::ItemUsed { user, item, source, spent, .. } = event else { continue };
        let (Some(magic), Ok(stack)) = (magic.0.get(source), u32::try_from(item.0).map(StackId)) else { continue };
        if *user != player {
            continue;
        }
        let loadout = &mut rpg.state.pc.loadout;
        let done = if magic.trigger == EnchantTrigger::Once {
            loadout.take(stack, 1).map(|_| stack)
        } else {
            spend_charge(loadout, stack, *spent, magic.max_charge)
        };
        match done {
            Ok(now) => readied.item_moved(stack, now),
            Err(e) => warn!("cast: {source} of {stack:?} costs nothing: {e:?}"),
        }
        info!("cast: {source} from an item, {spent} charge");
        if magic.trigger == EnchantTrigger::OnUse
            && let Some(skill) = table.as_ref().and_then(|t| t.0.find("enchant"))
        {
            let op = StatOp::UseSkill { skill, use_kind: USE_MAGIC_ITEM, scale: 1.0 };
            out.write(StatCommand::new(player, CauseKind::Rules, vec![op]));
        }
    }
}

/// The seconds of play in `minutes` of game time; with the clock's speed at 0, skipped time counts as it is.
#[allow(clippy::cast_precision_loss, reason = "a refill is over long before 2^24 minutes")]
fn play_seconds(minutes: u64, time_scale: f32) -> f32 {
    let seconds = minutes as f32 * 60.0;
    if time_scale > 0.0 { seconds / time_scale } else { seconds }
}

/// Charge comes back, once per game minute (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn refill(
    (items, strikes): (Res<ItemSettings>, Res<StrikeSettings>),
    content: (Option<Res<Enchantments>>, Option<Res<ItemRecords>>),
    clock: Res<EffectClock>,
    game: Option<Res<sf_sky_bevy::GameClock>>,
    rpg: Option<ResMut<Rpg>>,
    mut refill: ResMut<Refill>,
    mut readied: ResMut<Readied>,
) {
    let (Some(table), Some(records)) = content else { return };
    let now = (items.enabled || strikes.enabled).then_some(clock.0);
    if refill.since == now {
        return;
    }
    let since = std::mem::replace(&mut refill.since, now);
    let (Some(since), Some(now), Some(mut rpg)) = (since, now, rpg) else { return };
    let scale = game.map_or_else(|| sf_sky_bevy::GameClock::default().time_scale, |g| g.time_scale);
    let gain = refill.per_second * play_seconds(now.0.saturating_sub(since.0), scale);
    let short: Vec<(StackId, f32, f32)> = (rpg.state.pc.loadout.inventory().stacks().iter())
        .filter_map(|s| Some((s.id, charge_left(&s.attrs)?, magic_of(&records.0, &table.0, &s.item)?.max_charge)))
        .collect();
    if gain <= 0.0 || short.is_empty() {
        return;
    }
    for (stack, had, max) in short {
        match set_charge(&mut rpg.state.pc.loadout, stack, had + gain, max) {
            Ok(into) => readied.item_moved(stack, into),
            Err(e) => warn!("refill {stack:?}: {e:?}"),
        }
    }
}
