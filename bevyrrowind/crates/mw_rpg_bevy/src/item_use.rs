//! Using an item from the player's inventory (effects-adapter.md "Potion use", slice A2):
//! drinking a potion, eating an ingredient (INV5), or equipping (U-P2, ui-adapter.md "Parity audit
//! 2026-11-29"). Reading books comes later.
//!
//! - **Eat** (INV5): Use on an INGR stack eats one piece. Only the first effect counts; with none (or one the runtime has
//!   no MGEF record for) nothing happens and nothing is used up. Else the piece is used up; `mw_effects::map_ingredient`
//!   rolls the effect from the eater's Alchemy, Intelligence, Luck and fatigue term and a 0 to 99 draw from the seeded
//!   rolls; a draw above the chance has no effect ([`IngredientFizzled`], `sNotifyMessage50`). The sound is `Swallow`.
//!   There is no Alchemy experience from eating: `OpenMW` has no such path either.
//!
//! - **A soul gem** opens the list of items it can recharge (`crate::recharge`, while that is switched on).
//! - **Brew** (`crate::alchemy`): Use on an alchemy tool opens the brewing session, while it is switched on.
//!
//! - **Repair** (`crate::self_repair`): Use on a hammer or prongs opens a repair session, while it is switched on.
//!
//! - **Equip** (U-P2): Use on a weapon, armour, clothing or tool stack equips it with
//!   Morrowind's slot choice ([`MwEquipRules::equip`], `OpenMW` `ActionEquip`: Use = drop on the
//!   paper doll, `mwgui/inventorywindow.cpp:463-483, 705-720` @ 4e718b5); Use on an equipped
//!   stack takes it off (modern toggle, SkyUI/Cyberpunk; `OpenMW` takes off by picking it up).
//!   A broken weapon or piece of armour is refused (`sInventoryMessage1`, `crate::wear::is_broken`).
//!   What the player holds in the hands (carried right, then left) is written to the avatar's
//!   `EquippedHeld` ([`hold_equipped`]), the seam `mw_actors_bevy::held` reads, so a drawn
//!   weapon is the equipped one. What is worn everywhere else goes to the avatar's
//!   `CharacterState::worn` ([`wear_equipped`]), the list an NPC's outfit is built from: the body
//!   shows exactly that, undressed when nothing is worn.
//!
//! - **Its script** hears the use, or keeps it for itself: `OnPCEquip`, `PCSkipEquip` ([`crate::dialogue::item_flags`]).
//!
//! - **Request, then host** (net.md "Net-ready rules"): the inventory screen's `Use` intent on
//!   the player's own inventory becomes a [`UseItemRequest`] (player id, stack id: no entity, no
//!   record lookup on the client side) in [`request_item_use`]; [`apply_item_use`] is the host
//!   side. It checks the stack is in the player's loadout and is an ALCH record, takes one piece
//!   off it (`Loadout::take`: the last piece removes the stack), and sends the potion's effects
//!   to the player's [`Effects`] as an [`EffectCommand`] (`mw_effects::map_potion` then
//!   `MwSource::inflict` with the player as caster and target, class `Consumable`); then
//!   [`ItemUsed`] goes out. The screen re-syncs from the RPG state (`inventory_ui::sync_open`),
//!   it never changes it. The effects land on the next fixed tick.
//! - **Stacking**: a second drink of the same potion is a new instance beside the first, both
//!   running out on their own (`Consumable` is `StackPolicy::Stack`).
//! - **Not a potion**: nothing happens (books: later); a co-op client's request for another
//!   player's inventory is refused (only the host player has a loadout here).
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` (behaviour, no code):
//! `apps/openmw/mwgui/inventorywindow.cpp` `InventoryWindow::useItem` 610-702 (drag onto the
//! avatar, a quick key or the use button: the class's `use` action runs on the player; potions
//! and ingredients are "consumables"), `apps/openmw/mwclass/potion.cpp` `Potion::use` 122-131
//! (an `ActionApply` with sound `Drink`), `apps/openmw/mwworld/actionapply.cpp` 13-16 and
//! `apps/openmw/mwclass/actor.cpp` `Actor::consume` 79-92 (one piece removed from the
//! container store, then `CastSpell(actor, actor).cast(id)`; a success breaks invisibility),
//! `apps/openmw/mwmechanics/spellcasting.cpp` `CastSpell::cast(const ESM::Potion*)` 315-328
//! (flags `Temporary | Stackable`, every range inflicted on the drinker, no area) and
//! `apps/openmw/mwmechanics/activespells.cpp` `ActiveSpells::addToSpells` 484-501 (a stackable
//! spell skips the same-source search: always a new instance). There is no "you cannot drink
//! while ..." rule in that path (the inventory itself is closed to werewolves).
//!
//! Not yet (leftovers): the `Drink` sound ([`ItemUsed::sound`] names it; audio routing is
//! TODO(audio) as for dialogue sounds), breaking Invisibility (with that effect, adapter A7),
//! quick keys.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use mw_effects::{IngredientUse, ingredient_chance, map_ingredient, map_potion};
use mw_game_core::player::PlayerCharacter;
use mw_stats::attr;
use mw_game_core::player::HOST_KEY;
use sf_effects_bevy::EffectCommand;
use sf_effects_bevy::sf_effects::RollSeed;
use sf_records::RecordId;
use sf_rpg::{Holder, PlayerId, StackId};
use sf_stats_bevy::{StatTick, Stats};
use sf_stats_bevy::sf_stats::StatOwner;
use sf_tunables_bevy::rest::when;
use sf_ui_screens::{InventoryEvent, InventoryIntent, InventoryOutcome, InventoryScreen, ScreenSystems};
use mw_actors_bevy::held::EquippedHeld;
use mw_game_core::player::PlayerAvatar;
use sf_character_bevy::{Character, CharacterSystems};
use mw_rpg::{MwEquipRules, MwSlot};
use sf_rpg::Loadout;
use tes3::esp::{Alchemy, Apparatus, Book, Ingredient, RepairItem};

use crate::alchemy::{AlchemyDoor, AlchemyOpen};
use crate::dialogue::Rpg;
use crate::dialogue::item_flags::Heard;
use crate::effects::MwEffectsRes;
use crate::inventory::ItemRecords;
use crate::reading::{ReadFrom, ReadOpen};
use crate::recharge::{RechargeDoor, RechargeOpen};
use crate::self_repair::{RepairDoor, RepairOpen};
use crate::stats::MwStats;

/// Morrowind's equip rules over the item records, those made in play too (`crate::created` builds it again).
#[derive(Resource)]
pub struct PcEquip(pub MwEquipRules);

/// The sound a drink plays (`Potion::use`: a SOUN record id).
pub const DRINK_SOUND: &str = "Drink";

/// The sound an ingredient plays (`Ingredient::use`: a SOUN record id).
pub const SWALLOW_SOUND: &str = "Swallow";

/// Salt bit of an ingredient's seed, so an ingredient and a drink on the same tick roll apart.
const EAT_SEED_SALT: u64 = 1 << 62;

/// The ESM index of the Alchemy skill.
const ALCHEMY: usize = 16; // tunables: const (ESM skill order, `mw_stats::SKILLS`)

/// A player asks to use one piece of a stack of their own inventory.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct UseItemRequest {
    pub player: PlayerId,
    pub stack: StackId,
    /// The equipment slot the player picked for it; `None`: the rules choose.
    pub slot: Option<RecordId>,
}

/// An ingredient the host used up had no effect on its eater (`sNotifyMessage50`: "X has no effect on you").
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct IngredientFizzled {
    pub player: PlayerId,
    pub item: RecordId,
}

/// The host used (consumed) an item for a player: for audio, notifications, quest hooks.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ItemUsed {
    pub player: PlayerId,
    pub item: RecordId,
    /// The sound record to play (`Drink`).
    pub sound: Option<RecordId>,
}

/// The request and the host side, in `Update` before the open screens re-sync. Needs the item
/// records and the RPG host (`inventory_ui::add` calls it).
pub fn add(app: &mut App) {
    if let Some(records) = app.world().get_resource::<ItemRecords>() {
        let rules = MwEquipRules::from_records(&records.0);
        app.insert_resource(PcEquip(rules));
    }
    crate::item_drop::add(app);
    crate::shot::add(app);
    app.add_message::<InventoryEvent>()
        .add_message::<UseItemRequest>()
        .add_message::<ItemUsed>()
        .add_message::<IngredientFizzled>()
        .add_message::<RepairOpen>()
        .add_message::<ReadOpen>()
        .add_message::<RechargeOpen>()
        .add_message::<AlchemyOpen>()
        // Registered by the effects plugin; here too for an app without stats (nothing drinks).
        .add_message::<EffectCommand>()
        .add_systems(
            Update,
            (request_item_use, apply_item_use, show_fizzle_message, crate::item_drop::request_item_drop, crate::item_drop::apply_item_drops.run_if(when(crate::item_drop::drops_due)), hold_equipped)
                .chain()
                // The same frame as the input, before the screen draws.
                .after(ScreenSystems::Input)
                .before(crate::inventory_ui::sync_open),
        )
        .add_systems(Update, crate::chargen::show_identity.before(CharacterSystems))
        .add_systems(Update, wear_equipped.after(crate::item_drop::apply_item_drops).before(CharacterSystems));
}

/// The inventory screen's `Use` on the player's own inventory → [`UseItemRequest`].
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn request_item_use(
    mut events: MessageReader<InventoryEvent>,
    screens: Query<&InventoryScreen>,
    mut out: MessageWriter<UseItemRequest>,
) {
    for event in events.read() {
        let (stack, slot) = match &event.intent {
            InventoryIntent::Use(stack) => (*stack, None),
            InventoryIntent::Wear { stack, slot } => (*stack, Some(slot.clone())),
            _ => continue,
        };
        let Ok(screen) = screens.get(event.screen) else {
            continue;
        };
        if let Holder::Player(player) = screen.view.holder() {
            out.write(UseItemRequest { player, stack, slot });
        }
    }
}

/// What the game says of an ingredient that did nothing: its own `sNotifyMessage50` with the ingredient's name in it.
#[must_use]
pub fn fizzle_text(db: &sf_records::RecordDb, item: &RecordId) -> String {
    let name = db.get::<Ingredient>(item).map_or_else(|| item.as_str().to_owned(), |i| i.name.clone());
    crate::dialogue::gmst_text(db, "sNotifyMessage50", "%s has no effect on you.").replace("%s", &name)
}

/// A meal with no effect: the game's notification, over the open inventory (toasts sit above every screen).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn show_fizzle_message(mut fizzled: MessageReader<IngredientFizzled>, records: Res<ItemRecords>, toasts: Option<ResMut<sf_ui_bevy::Toasts>>) {
    let Some(mut toasts) = toasts else {
        fizzled.clear();
        return;
    };
    for event in fizzled.read() {
        toasts.push(fizzle_text(&records.0, &event.item));
    }
}

/// Host side of [`UseItemRequest`] (see the module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines)] // system parameters
pub fn apply_item_use(
    mut requests: MessageReader<UseItemRequest>,
    records: Res<ItemRecords>,
    effects: Option<Res<MwEffectsRes>>,
    tick: Option<Res<StatTick>>,
    equip: Option<Res<PcEquip>>,
    mut rpg: ResMut<Rpg>,
    mut commands: MessageWriter<EffectCommand>,
    mut used: MessageWriter<ItemUsed>,
    mut fizzled: MessageWriter<IngredientFizzled>,
    mut reads: MessageWriter<ReadOpen>,
    mut door: AlchemyDoor,
    stats: Option<Res<MwStats>>,
    sheets: Query<(&PlayerCharacter, &Stats)>,
    mut repairs: RepairDoor,
    mut screens: Query<&mut InventoryScreen>,
    mut recharge: RechargeDoor,
) {
    let tick = tick.map_or(0, |t| t.0);
    let mut answer = |request: &UseItemRequest, outcome: InventoryOutcome| {
        for mut screen in screens.iter_mut().filter(|s| s.view.holder() == Holder::Player(request.player)) {
            screen.answer(request.stack, outcome.clone());
        }
    };
    let refused = || InventoryOutcome::Refused("inventory-refuse-cannot".to_owned());
    for (n, request) in requests.read().enumerate() {
        if request.player != PlayerId::HOST {
            warn!(
                "use: player {:?} has no inventory on this host",
                request.player
            );
            continue;
        }
        let Some(held) = rpg
            .state
            .pc
            .loadout
            .inventory()
            .get(request.stack)
            .cloned()
        else {
            warn!(
                "use: no stack {:?} in the player's inventory",
                request.stack
            );
            continue;
        };
        let item = held.item.clone();
        // Its script hears a use, or keeps it for itself (`dialogue/item_flags.rs`); taking a thing off is none.
        let heard = if worn_at(&rpg.state.pc.loadout, request).is_some() { Heard::Nothing } else { rpg.item_hears_use(request.stack) };
        if heard == Heard::Kept {
            debug!("use {item}: its script keeps it (PCSkipEquip)");
            answer(request, InventoryOutcome::Used);
            continue;
        }
        if let Some(ingredient) = records.0.get::<Ingredient>(&item) {
            let (Some(fx), Some(stats)) = (&effects, &stats) else {
                warn!("use {item}: no effect table or stats, not eaten");
                answer(request, refused());
                continue;
            };
            let Some(sheet) = sheets.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, s)| s) else {
                warn!("use {item}: no player sheet, not eaten");
                answer(request, refused());
                continue;
            };
            let rolls = RollSeed((u64::from(tick) << 32) | EAT_SEED_SALT | n as u64);
            let chance = eater_chance(stats, sheet);
            let eaten = map_ingredient(&fx.0, ingredient, chance, eat_roll(rolls));
            if matches!(eaten, IngredientUse::NoEffect | IngredientUse::Unknown(_)) {
                debug!("use {item}: {eaten:?}, nothing used up");
                answer(request, refused());
                continue;
            }
            if let Err(e) = rpg.state.pc.loadout.take(request.stack, 1) {
                warn!("use {item}: {e:?}");
                continue;
            }
            if let IngredientUse::Effect(source, notes) = eaten {
                if !notes.is_empty() {
                    debug!("use {item}: mapped with {notes:?}");
                }
                let owner = StatOwner::Player(HOST_KEY);
                commands.write(EffectCommand::new(owner, vec![source.inflict(Some(owner), rolls)]));
                info!("use {item}: eaten");
            } else {
                info!("use {item}: eaten, no effect on the eater");
                fizzled.write(IngredientFizzled { player: request.player, item: item.clone() });
            }
            answer(request, InventoryOutcome::Used);
            used.write(ItemUsed { player: request.player, item, sound: Some(RecordId::new(SWALLOW_SOUND)) });
            continue;
        }
        if repairs.enabled() && records.0.get::<RepairItem>(&item).is_some() {
            let outcome = repairs.open(&records.0, request.player, request.stack);
            answer(request, outcome);
            continue;
        }
        if records.0.get::<Book>(&item).is_some() {
            answer(request, InventoryOutcome::Used);
            reads.write(ReadOpen { item, from: ReadFrom::Bag });
            continue;
        }
        if recharge.takes(&records.0, &held) {
            answer(request, recharge.open(&records.0, request.player, &held));
            continue;
        }
        if door.enabled() && records.0.get::<Apparatus>(&item).is_some() {
            let outcome = door.open(request.player);
            answer(request, outcome);
            continue;
        }
        let Some(potion) = records.0.get::<Alchemy>(&item) else {
            let loadout = &rpg.state.pc.loadout;
            // Taking a broken piece off stays allowed.
            if !loadout.is_equipped(request.stack) && loadout.inventory().get(request.stack).is_some_and(|s| crate::wear::is_broken(&records.0, s)) {
                debug!("use {item}: broken, not equipped");
                let why = crate::dialogue::gmst_text(&records.0, "sInventoryMessage1", "inventory-refuse-broken");
                answer(request, InventoryOutcome::Refused(why));
                continue;
            }
            let before = rpg.worn_stacks();
            match equip.as_deref().map(|e| toggle_equip(&e.0, &mut rpg.state.pc.loadout, request)) {
                Some(Ok(on)) => {
                    rpg.items_hear_worn(&before, on.then_some(request.stack));
                    info!("use {item}: {}", if on { "equipped" } else { "taken off" });
                    answer(request, if on { InventoryOutcome::Equipped } else { InventoryOutcome::TakenOff });
                }
                Some(Err(_)) if heard == Heard::Used => answer(request, InventoryOutcome::Used),
                Some(Err(e)) => {
                    debug!("use {item}: {e:?}");
                    answer(request, refused());
                }
                None => warn!("use {item}: no equip rules"),
            }
            continue;
        };
        let Some(fx) = &effects else {
            warn!("use {item}: no effect table, not drunk");
            answer(request, refused());
            continue;
        };
        let (mut source, notes) = map_potion(&fx.0, potion);
        // A potion made in play holds no id of its own (`created.rs`).
        source.id = item.clone();
        if !notes.is_empty() {
            debug!("use {item}: mapped with {notes:?}");
        }
        if let Err(e) = rpg.state.pc.loadout.take(request.stack, 1) {
            warn!("use {item}: {e:?}");
            continue;
        }
        let owner = StatOwner::Player(HOST_KEY);
        // One seed per landing: the fixed tick and the request's place in this frame.
        let rolls = RollSeed((u64::from(tick) << 32) | n as u64);
        commands.write(EffectCommand::new(
            owner,
            vec![source.inflict(Some(owner), rolls)],
        ));
        info!("use {item}: drunk");
        answer(request, InventoryOutcome::Used);
        used.write(ItemUsed {
            player: request.player,
            item,
            sound: Some(RecordId::new(DRINK_SOUND)),
        });
    }
}

/// The chance an ingredient takes effect for the player with `sheet` ([`ingredient_chance`]).
fn eater_chance(stats: &MwStats, sheet: &Stats) -> f32 {
    let (table, idx) = (&stats.table.table, &stats.table.idx);
    let view = sheet.view(table);
    ingredient_chance(
        view.modified(idx.skills[ALCHEMY]),
        view.modified(idx.attributes[attr::INTELLIGENCE]),
        view.modified(idx.attributes[attr::LUCK]),
        view.modified(idx.fatigue_term),
    )
}

/// The draw 0 to 99 of an ingredient (`Misc::Rng::roll0to99`) from the game's own seeded rolls.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a roll in [0, 1) times 100")]
fn eat_roll(seed: RollSeed) -> u32 {
    ((sf_effects_bevy::sf_effects::roll(seed, 0, 0) * 100.0) as u32).min(99)
}

/// The slot the player picked for the request.
fn picked(request: &UseItemRequest) -> Option<sf_rpg::SlotId> {
    request.slot.as_ref().and_then(|s| mw_rpg::slot_table().id(s.as_str()))
}

/// Where the request's stack is worn, so a use takes it off: the picked slot only when one was picked.
fn worn_at(loadout: &Loadout, request: &UseItemRequest) -> Option<sf_rpg::SlotId> {
    let picked = picked(request);
    loadout.equipped().find(|(at, s)| *s == request.stack && picked.is_none_or(|p| p == *at)).map(|(slot, _)| slot)
}

/// Equips the request's stack, or takes it off when it is equipped. `Ok(true)`: now equipped.
fn toggle_equip(rules: &MwEquipRules, loadout: &mut Loadout, request: &UseItemRequest) -> Result<bool, sf_rpg::InventoryError> {
    if let Some(slot) = worn_at(loadout, request) {
        loadout.unequip(slot);
        return Ok(false);
    }
    match picked(request) {
        Some(slot) => rules.equip_in(loadout, request.stack, slot),
        None => rules.equip(loadout, request.stack),
    }
    .map(|_| true)
}

/// The record ids in the player's hands, carried right first.
fn hands(rpg: &Rpg) -> Vec<String> {
    let loadout = &rpg.state.pc.loadout;
    [MwSlot::CarriedRight, MwSlot::CarriedLeft]
        .into_iter()
        .filter_map(|slot| loadout.slot(slot.id()))
        .filter_map(|stack| loadout.inventory().get(stack))
        .map(|s| s.item.as_str().to_owned())
        .collect()
}

/// The avatar holds what the player equipped in the hands. Written only when the hands change, so
/// a level's `player_held` stays until the player equips something, and for an avatar that appears with something
/// already in the hands (a new game's weapon, a loaded save's: BG-309).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn hold_equipped(
    mut commands: Commands,
    rpg: Res<Rpg>,
    avatars: Query<(Entity, Option<&EquippedHeld>, Ref<PlayerAvatar>)>,
    mut last: Local<Vec<String>>,
) {
    let appeared = avatars.iter().any(|(_, _, a)| a.is_added());
    if !rpg.is_changed() && !appeared {
        return;
    }
    let now = hands(&rpg);
    let changed = now != *last;
    if !changed && (!appeared || now.is_empty()) {
        return;
    }
    for (avatar, held, body) in &avatars {
        if (changed || body.is_added()) && held.map(|h| &h.0) != Some(&now) {
            commands.entity(avatar).insert(EquippedHeld(now.clone()));
        }
    }
    *last = now;
}

/// The avatar's body wears what the player wears (every slot but the hands and ammunition; the
/// held items are [`hold_equipped`]'s). Written only when it differs, so the character rebuilds
/// once per change; an avatar spawned after the loadout gets it in its first frame.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn wear_equipped(rpg: Option<Res<Rpg>>, mut avatars: Query<&mut Character, With<PlayerAvatar>>) {
    let Some(rpg) = rpg else { return };
    let mut worn = None;
    for mut character in &mut avatars {
        if !rpg.is_changed() && !character.is_added() {
            continue;
        }
        let now = worn.get_or_insert_with(|| mw_rpg::worn_items(&rpg.state.pc.loadout));
        let differs = matches!(&*character, Character::Record { state, .. } if state.worn.as_ref() != Some(now));
        if differs && let Character::Record { state, .. } = &mut *character {
            state.worn = Some(now.clone());
        }
    }
}

#[cfg(test)]
mod tests;
