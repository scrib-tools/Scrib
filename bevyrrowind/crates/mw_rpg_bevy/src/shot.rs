//! Shots, the player's and the NPC fighters' (superfargoth combat-delivery.md "Ranged sheet", "Ranged fighters (C8e)"): from the
//! ammunition over the flight to the hit. The launcher's sheet draws and lets go (`sf_combat_bevy::ShotReleased`); this module does the rest.
//!
//! - **Switch**: `combat.ranged.enabled` ([`sf_combat::ranged::ENABLED`]), read where the weapon's class is chosen
//!   (`mw_player_bevy::combat`). A draw or a flight under way when it goes off is finished here.
//! - **Ammunition** ([`ready`]): the piece in the ammunition slot, when its type is one the held weapon's class shoots
//!   (`combat/weapon_classes.ron` `ammo`), is the player's [`ReadiedShot`]; without one the draw is withheld and the press says
//!   why ([`refuse`]). One piece leaves the stack as the shot does, never earlier.
//! - **Thrown**: a class with `own_ammo` shoots the weapon in the main hand itself, from that very stack. It is offered only while it
//!   is the weapon the draw began with ([`Wielded`]): one swapped in meanwhile is not thrown by the old draw. The last piece of
//!   the stack leaves the hand bare, whatever else the inventory holds of it; the default class plays once the throw has ended.
//! - **Fighters**: an NPC's ammunition is its [`Quiver`], never the player's pack, and the other way round. For somebody placed in the
//!   world that is only the count of what its store holds ([`body_store`], which is saved and which a search opens): a shot takes the
//!   piece from there, as `OpenMW` does (apps/openmw/mwrender/weaponanimation.cpp 127-181, openmw-0.48.0), and [`sync_quivers`] reads
//!   the count again whatever else changed it. Without a place (a level's partner) the quiver is all there is. [`write_launchers`] keeps its
//!   `Launcher` (how its full shot flies), which its brain draws and aims by, while both switches, launcher and ammunition are there.
//! - **Launch, land**: the engine's ([`sf_shots_bevy::flight`]); it asks [`shoot`] what leaves. How that flies: the
//!   `sf.combat.projectile` record named after the ammunition, else after its type. What it is worth is fixed as it leaves
//!   ([`mw_combat::ranged`]). A peaceful walker it struck becomes a fighter a tick later, a creature as soon as its rig's sheet is built
//!   (`mw_player_bevy::npc_fighters`).
//! - **Sound**: the `sf.audio.flight` record found as its flight's is. A body hit is hit feel's (`mw_player_bevy::hit_feel`).
//! - **Clear**: another place or a load ends every flight ([`crate::cast::bolts`] sends it), and with them what waits to land.


use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_actors::equip::gmst;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_combat::ranged;
use mw_combat::weapon_classes::WeaponClass;
use mw_game_core::player::PlayerBody;
use mw_interaction::LooseItem;
use mw_player_bevy::combat::{ArmedClass, CombatTuning, ModernRules, PlayerCombat, ReadiedShot, Stance, Wielded, withhold_shot};
use mw_player_bevy::defense::{DefenseRecords, HeldCondition, attack_stats, type_word, weapon_stats};
use mw_player_bevy::fighter_arms::{self, Quiver};
use mw_player_bevy::skill_use::shot_note;
use mw_player_bevy::vitals::CombatSheet;
use mw_rpg::MwSlot;
use sf_action::ActionClass;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems};
use sf_audio_bevy::sf_audio::FlightSounds;
use sf_character_bevy::{Character, CharacterPlacement};
use sf_combat::lead::Ballistics;
use sf_combat::projectile::ProjectileSpec;
use sf_combat::Shot;
use sf_combat_bevy::npc_shot::Launcher;
use sf_combat_bevy::{CombatData, CombatSystems, Combatant, ShotReleased};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, Attrs, InventoryError, Loadout, StackId};
use sf_shots_bevy::flight::Loosed;
pub use sf_shots_bevy::flight::{Flying, ShotsInFlight, land};
use sf_shots_bevy::{ShotSettings, ShotSystems};
use sf_stats_bevy::{StatIndex, StatTableRes, Stats};
use sf_ui_bevy::Toasts;
use tes3::esp::Weapon;

use crate::body_loot::body_store;
use crate::breakable::{loose_attrs, loose_of};
use crate::dialogue::Rpg;
use crate::inventory::ItemRecords;

/// Registers the arrows ([`crate::item_use::add`] calls it). They fly where `SfProjectilePlugin` runs.
pub(crate) fn add(app: &mut App) {
    crate::shot_items::add(app);
    app.add_systems(FixedUpdate, (sync_quivers, ready, write_launchers).chain().before(withhold_shot).before(ActionSystems::Command))
        .add_systems(FixedUpdate, refuse.after(CombatSystems::Step).before(ShotSystems::Loose));
}

/// The class of the weapon in hand, when it is one that shoots.
fn launcher<'a>(combat: Option<&'a PlayerCombat>, wielded: &Wielded) -> Option<&'a ArmedClass> {
    combat?.classes.get(wielded.class).filter(|c| c.shoots())
}

/// Where `class` takes its ammunition from.
fn supply(class: &WeaponClass) -> MwSlot {
    if class.own_ammo { MwSlot::CarriedRight } else { MwSlot::Ammunition }
}

/// The record in `slot`.
fn equipped<'a>(rpg: &Rpg, records: &'a ItemRecords, slot: MwSlot) -> Option<(RecordId, &'a Weapon)> {
    let loadout = &rpg.state.pc.loadout;
    let item = &loadout.inventory().get(loadout.slot(slot.id())?)?.item;
    Some((item.clone(), records.0.get::<Weapon>(item)?))
}

/// Keeps the [`Quiver`] of somebody placed in the world at what its store holds, once it has one (module docs, "Fighters").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn sync_quivers(rpg: Option<Res<Rpg>>, mut people: Query<(&CharacterPlacement, &mut Quiver)>) {
    let Some(rpg) = rpg else { return };
    for (placement, mut quiver) in &mut people {
        let Some(store) = rpg.state.inventories.get(&ActorKey(placement.0.0)) else { continue };
        let left = u32::try_from(store.loadout.count(&quiver.ammo)).unwrap_or(u32::MAX);
        if quiver.left != left {
            quiver.left = left;
        }
    }
}

/// The shooters [`ready`] serves; only an NPC has a [`Quiver`].
type Holders = (Entity, &'static Wielded, Option<&'static mut ReadiedShot>, Has<PlayerBody>, Option<&'static Quiver>);

/// Keeps every shooter's [`ReadiedShot`] (module docs, "Ammunition").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn ready(
    mut commands: Commands,
    (combat, rpg, records): (Option<Res<PlayerCombat>>, Option<Res<Rpg>>, Res<ItemRecords>),
    mut bodies: Query<Holders>,
) {
    for (body, wielded, readied, player, quiver) in &mut bodies {
        let ammo = launcher(combat.as_deref(), wielded).and_then(|class| {
            if !player {
                return fighter_arms::supply(&records.0, &class.row, wielded.weapon.as_ref(), quiver).cloned();
            }
            let rpg = rpg.as_ref()?;
            let (id, ammo) = equipped(rpg, &records, supply(&class.row))?;
            let fits = if class.row.own_ammo { wielded.weapon.as_ref() == Some(&id) } else { class.row.ammo.iter().any(|t| t == type_word(ammo.data.weapon_type)) };
            fits.then_some(id)
        });
        let next = ReadiedShot { ammo };
        match readied {
            Some(mut r) => _ = r.set_if_neq(next),
            None => _ = commands.entity(body).insert(next),
        }
    }
}

/// Keeps each NPC fighter's [`Launcher`] (module docs, "Fighters"): from the ammunition and settings of now.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn write_launchers(
    mut commands: Commands,
    (combat, tuning): (Option<Res<PlayerCombat>>, Option<Res<CombatTuning>>),
    flights: Flights,
    mut bodies: Query<(Entity, &Wielded, Option<&ReadiedShot>, &ActionBody, Option<&mut Launcher>), Without<PlayerBody>>,
) {
    let on = tuning.is_some_and(|t| t.npcs_shoot());
    for (body, wielded, readied, stands, written) in &mut bodies {
        let next = launcher(combat.as_deref(), wielded).filter(|_| on).and_then(|class| {
            let (spec, speed) = flights.of(&class.row, readied?.ammo.as_ref()?, 1.0).ok()?;
            let spec = flights.settings.flown(spec);
            Some(Launcher { flight: Ballistics::of(&spec, speed), muzzle_m: flights.settings.muzzle_m(stands), radius: spec.radius })
        });
        match (next, written) {
            (Some(next), Some(mut l)) => _ = l.set_if_neq(next),
            (Some(next), None) => _ = commands.entity(body).insert(next),
            (None, Some(_)) => _ = commands.entity(body).remove::<Launcher>(),
            (None, None) => {}
        }
    }
}

/// How ammunition flies.
#[derive(SystemParam)]
struct Flights<'w> {
    settings: Res<'w, ShotSettings>,
    records: Res<'w, ItemRecords>,
    live: Option<Res<'w, LiveRecords>>,
}

impl Flights<'_> {
    /// The records as they were last saved.
    fn db(&self) -> &RecordDb {
        self.live.as_ref().map_or(&self.records.0, |l| &l.0)
    }

    /// What the records say of `ammo`: the one named after itself, else after its type.
    fn record<T: Send + Sync + 'static>(&self, ammo: &RecordId) -> Option<&T> {
        let kind = || Some(RecordId::new(type_word(self.records.0.get::<Weapon>(ammo)?.data.weapon_type)));
        self.db().get(ammo).or_else(|| self.db().get(&kind()?))
    }

    /// How `ammo` sounds; `None`: not at all.
    fn sounds(&self, ammo: &RecordId) -> Option<FlightSounds> {
        self.record::<FlightSounds>(ammo).filter(|s| !s.is_silent()).cloned()
    }

    /// `ammo` shot by `class`, drawn to `strength`: its record, and its speed, m/s; the reason when there is none.
    fn of(&self, class: &WeaponClass, ammo: &RecordId, strength: f32) -> Result<(ProjectileSpec, f32), &'static str> {
        let db = self.db();
        self.records.0.get::<Weapon>(ammo).ok_or("no record of its ammunition")?;
        let spec = self.record::<ProjectileSpec>(ammo).ok_or("no record says how it flies")?;
        let units = || ranged::speed_units(ranged::speed_gmsts(class.own_ammo).map(|(name, default)| gmst(db, name, default)), strength);
        let speed = spec.own_speed_at(strength).unwrap_or_else(|| mw_world::convert::meters(units()));
        if speed <= 0.0 {
            return Err("its speed is 0");
        }
        Ok((spec.clone(), speed))
    }
}

/// A press of an attack that has nothing to shoot says why. A thrown weapon has no words: the hand is empty, or changing.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn refuse(
    (combat, rpg, records): (Option<Res<PlayerCombat>>, Option<Res<Rpg>>, Res<ItemRecords>),
    localizer: Option<Res<sf_ui_bevy::UiLocalizer>>,
    toasts: Option<ResMut<Toasts>>,
    bodies: Query<(&ActionCharacter, &Stance, &Wielded, &ReadiedShot), With<PlayerBody>>,
) {
    let (Some(rpg), Some(mut toasts)) = (rpg, toasts) else { return };
    for (character, stance, wielded, readied) in &bodies {
        let pressed = [ActionClass::Light, ActionClass::Heavy].iter().any(|c| character.command.pressed(*c));
        if pressed && *stance == Stance::Drawn && readied.ammo.is_none() && launcher(combat.as_deref(), wielded).is_some_and(|c| !c.row.own_ammo) {
            let key = if equipped(&rpg, &records, MwSlot::Ammunition).is_some() { "shot-wrong-ammo" } else { "shot-no-ammo" };
            toasts.push(crate::level_up::tr(localizer.as_deref().map(|l| &l.0), key, &[]));
        }
    }
}

/// Whose shot it is.
type Shooter = (
    &'static Combatant,
    &'static Wielded,
    &'static ReadiedShot,
    Option<&'static CombatSheet>,
    Option<&'static HeldCondition>,
    Has<PlayerBody>,
);

/// What a shot is made of.
#[derive(SystemParam)]
struct Making<'w, 's> {
    flights: Flights<'w>,
    combat: Option<Res<'w, PlayerCombat>>,
    defense: Option<Res<'w, DefenseRecords>>,
    rules: Option<Res<'w, ModernRules>>,
    data: Option<Res<'w, CombatData>>,
    stats: Option<Res<'w, StatTableRes>>,
    index: Option<Res<'w, StatIndex>>,
    sheets: Query<'w, 's, &'static Stats>,
    shooters: Query<'w, 's, Shooter>,
}

impl Making<'_, '_> {
    fn is_player(&self, who: Entity) -> bool {
        self.shooters.get(who).is_ok_and(|s| s.5)
    }

    /// What flies, its piece not taken yet, and the class that shot it; the reason when there is none.
    fn shot(&self, r: &ShotReleased) -> Result<(Loosed, &WeaponClass), &'static str> {
        let (combatant, wielded, readied, link, condition, player) = self.shooters.get(r.who).map_err(|_| "its shooter holds nothing")?;
        let ammo = readied.ammo.as_ref().ok_or("no ammunition left")?;
        let class = &launcher(self.combat.as_deref(), wielded).ok_or("no launcher in hand")?.row;
        let (spec, speed) = self.flights.of(class, ammo, r.strength)?;
        let weapon = |id: &RecordId| self.flights.records.0.get::<Weapon>(id);
        let bow = wielded.weapon.as_ref().and_then(weapon).ok_or("no launcher in hand")?;
        let arrow = weapon(ammo).ok_or("no record of its ammunition")?;
        let (Some(defense), Some(rules), Some(data)) = (&self.defense, &self.rules, &self.data) else { return Err("no combat rules in this run") };
        let sheet = link.zip(self.index.as_ref()).and_then(|(l, i)| self.sheets.get(i.get(l.owner)?).ok()).zip(self.stats.as_ref().map(|t| &*t.0));
        let bow_stats = attack_stats(defense, (bow, condition), sheet, &rules.0.params);
        let power = rules.0.shot_power(&combatant.fighter, &bow_stats, &weapon_stats(arrow), r.strength);
        let mut shot = Shot::of(&data.movesets, &combatant.fighter, player, (r.mov, r.hit), r.strength, power).ok_or("its move has no such shot")?;
        shot.note = Some(shot_note(bow.data.weapon_type));
        let sounds = self.flights.sounds(ammo);
        Ok((Loosed { item: ammo.clone(), spec, speed, shot, piece: None, thrown: class.own_ammo, sounds }, class))
    }
}

/// An NPC's ammunition, and whose store it comes from if it has a place in the world.
type Supplied = (&'static mut Quiver, Option<(&'static CharacterPlacement, &'static Character)>);

/// Takes one `ammo` out of `loadout`: the piece as it lies in the world later, `None` when it cannot ([`loose_of`]).
pub(crate) fn take_piece(loadout: &mut Loadout, ammo: &RecordId) -> Result<Option<LooseItem>, InventoryError> {
    let said: Vec<(StackId, Attrs)> = loadout.inventory().stacks().iter().filter(|s| s.item == *ammo).map(|s| (s.id, s.attrs.clone())).collect();
    let taken = loadout.remove(ammo, 1)?;
    let from = said.iter().find(|(id, _)| taken.iter().any(|(t, _)| t == id));
    Ok(from.and_then(|(_, attrs)| loose_of(attrs, 1)))
}

/// What leaves for `released`, its piece spent ([`let_go`]).
pub(crate) fn shoot(world: &mut World, released: &ShotReleased) -> Result<Loosed, &'static str> {
    world.run_system_cached_with(let_go, *released).unwrap_or(Err("this run has no records of ammunition"))
}

/// What leaves for a release, and spends the piece (module docs, "Ammunition", "Thrown", "Fighters").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn let_go(
    In(r): In<ShotReleased>,
    making: Making,
    mut rpg: Option<ResMut<Rpg>>,
    mut quivers: Query<Supplied, Without<PlayerBody>>,
) -> Result<Loosed, &'static str> {
    let (mut loosed, class) = making.shot(&r)?;
    if making.is_player(r.who) {
        let rpg = rpg.as_mut().ok_or("the player carries nothing in this run")?;
        let stack = rpg.state.pc.loadout.slot(supply(class).id()).ok_or("nothing in its ammunition's slot")?;
        // What its script remembers has no place in a thing that was shot.
        let remembers = rpg.stack_memory(stack).is_some();
        let taken = rpg.state.pc.loadout.take(stack, 1).map_err(|_| "its ammunition cannot be taken")?;
        loosed.piece = loose_of(&taken.attrs, 1).filter(|_| !remembers).map(|piece| loose_attrs(&piece));
    } else {
        let (mut quiver, placed) = quivers.get_mut(r.who).map_err(|_| "it carries no ammunition")?;
        loosed.piece = if let (Some(rpg), Some((placement, Character::Record { kind, id, .. }))) = (rpg.as_mut(), placed) {
            let store = body_store(&mut rpg.state, &making.flights.records.0, ActorKey(placement.0.0), kind, id);
            take_piece(&mut store.loadout, &quiver.ammo).map_err(|_| "its store has no such ammunition")?.map(|piece| loose_attrs(&piece))
        } else {
            Some(Attrs::new())
        };
        quiver.left = quiver.left.saturating_sub(1);
    }
    Ok(loosed)
}
