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
//! - **Launch** ([`loose`]): from `combat.ranged.height_frac` of the body's height, on its axis, so no wall is ever between
//!   the shooter and the arrow; at the command's aim ([`mw_player_bevy::shot_aim`]), else along its view ([`sf_combat::shot_direction`]). How it flies: the
//!   `sf.combat.projectile` record named after the ammunition, else after its type. What it is worth is fixed here
//!   ([`mw_combat::ranged`]).
//! - **Land** ([`land`], [`deliver`]): a body hit takes the shot on the next combat step. A peaceful walker is a fighter first
//!   ([`StruckByShot`]), a tick later, a creature as soon as its rig's sheet is built. One that is none after
//!   `combat.ranged.promote_wait_s` never felt it (logged): a hit never lands long after its arrow. Every other end drops the shot;
//!   what the world stopped may stay there ([`crate::shot_stick`]), and what a body took in it ([`crate::shot_body`]).
//! - **Look**: [`crate::shot_look`].
//! - **Sound**: the `sf.audio.flight` record found as its flight's is, sent along with the launch; `sf_audio_bevy::flight` plays it. A body
//!   hit is hit feel's (`mw_player_bevy::hit_feel`).
//! - **Clear**: another place or a load ends every flight ([`crate::cast::bolts`] sends it), and with them what waits to land.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::{info, warn};
use bevy_math::Vec3;
use mw_actors::equip::gmst;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_combat::ranged;
use mw_combat::weapon_classes::WeaponClass;
use mw_game_core::player::PlayerBody;
use mw_interaction::LooseItem;
use mw_player_bevy::combat::{ArmedClass, CombatTuning, ModernRules, PlayerCombat, ReadiedShot, Stance, Wielded, withhold_shot};
use mw_player_bevy::defense::{DefenseRecords, attack_stats, type_word, weapon_stats};
use mw_player_bevy::fighter_arms::{self, Quiver};
use mw_player_bevy::npc_fighters::StruckByShot;
use mw_player_bevy::shot_aim::ShotAimSettings;
use mw_player_bevy::skill_use::shot_note;
use mw_player_bevy::vitals::CombatSheet;
use mw_rpg::MwSlot;
use mw_walkers_bevy::physics::Dead;
use sf_action::ActionClass;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems};
use sf_audio_bevy::flight::FlightSound;
use sf_audio_bevy::sf_audio::FlightSounds;
use sf_character_bevy::{Character, CharacterPlacement};
use sf_combat::lead::Ballistics;
use sf_combat::projectile::{End, Launch, ProjectileSpec};
use sf_combat::{Shot, shot};
use sf_combat_bevy::npc_shot::Launcher;
use sf_combat_bevy::projectile::{ClearProjectiles, LaunchProjectile, ProjectileEnded, ProjectileTokens, Projectiles};
use sf_combat_bevy::{CombatData, CombatSystems, Combatant, LandShot, ShotReleased};
use sf_controller::forward;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, Attrs, InventoryError, Loadout, StackId};
use sf_stats_bevy::{StatIndex, StatTableRes, Stats};
use sf_tunables_bevy::TunablesAppExt;
use sf_ui_bevy::Toasts;
use tes3::esp::Weapon;

use crate::body_loot::body_store;
use crate::breakable::loose_of;
use crate::dialogue::Rpg;
use crate::inventory::ItemRecords;
use crate::shot_body::{BodyShots, Measuring};
use crate::shot_look::LeftHand;
use crate::shot_stick::{Spent, Stopping};

/// The live values of `combat.ranged.promote_wait_s`, `combat.ranged.gravity_mult` and `combat.delivery.aim.min_point_m`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ShotSettings {
    pub promote_wait_s: f32,
    pub gravity_mult: f32,
    pub min_point_m: f32,
}

impl Default for ShotSettings {
    fn default() -> Self {
        Self {
            promote_wait_s: sf_combat::ranged::PROMOTE_WAIT_S.default_value(),
            gravity_mult: sf_combat::ranged::GRAVITY_MULT.default_value(),
            min_point_m: shot::MIN_POINT.default_value(),
        }
    }
}

/// An arrow in the air: what it lands and the record it is one of.
#[derive(Clone, Debug, PartialEq)]
pub struct Flying {
    pub shot: Shot,
    pub by: Entity,
    pub ammo: RecordId,
    /// What of it stays where it ends.
    pub spent: Spent,
}

/// A hit on its way to the combat step, and the ticks it has waited for its body to become a fighter.
#[derive(Clone, Debug)]
pub(crate) struct Landing {
    hit: LandShot,
    waited: u32,
}

/// Every arrow in the air, by its flight's token, and the hits that wait for the next combat step (host state; not saved: a
/// load clears the flights).
#[derive(Resource, Clone, Debug, Default)]
pub struct ShotsInFlight {
    pub(crate) by_token: BTreeMap<u64, Flying>,
    pub(crate) landing: Vec<Landing>,
}

impl ShotsInFlight {
    /// The arrow of `token`'s flight; `None` when it is no arrow's.
    #[must_use]
    pub fn get(&self, token: u64) -> Option<&Flying> {
        self.by_token.get(&token)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_token.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_token.is_empty()
    }
}

/// Registers the arrows ([`crate::item_use::add`] calls it). They fly where `SfProjectilePlugin` runs.
pub(crate) fn add(app: &mut App) {
    crate::shot_look::add(app);
    crate::shot_stick::add(app);
    app.init_resource::<ShotSettings>()
        .init_resource::<ShotAimSettings>()
        .init_resource::<ShotsInFlight>()
        .init_resource::<ProjectileTokens>()
        .add_message::<ShotReleased>()
        .add_message::<LandShot>()
        .add_message::<LaunchProjectile>()
        .add_message::<FlightSound>()
        .add_message::<ProjectileEnded>()
        .add_message::<ClearProjectiles>()
        .add_systems(FixedUpdate, (sync_quivers, ready, write_launchers).chain().before(withhold_shot).before(ActionSystems::Command))
        .add_systems(FixedUpdate, deliver.after(ActionSystems::Command).before(CombatSystems::Step))
        .add_systems(FixedUpdate, (refuse, loose).chain().after(CombatSystems::Step).before(CombatSystems::Launch))
        .add_systems(FixedUpdate, land.after(CombatSystems::Delivery));
    let _ = app.add_tunable(&sf_combat::ranged::PROMOTE_WAIT_S).bind_resource(|s: &mut ShotSettings, v| s.promote_wait_s = v);
    let _ = app.add_tunable(&sf_combat::ranged::GRAVITY_MULT).bind_resource(|s: &mut ShotSettings, v| s.gravity_mult = v);
    let _ = app.add_tunable(&shot::MIN_POINT).bind_resource(|s: &mut ShotSettings, v| s.min_point_m = v);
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
    (combat, tuning, aim): (Option<Res<PlayerCombat>>, Option<Res<CombatTuning>>, Res<ShotAimSettings>),
    flights: Flights,
    mut bodies: Query<(Entity, &Wielded, Option<&ReadiedShot>, &ActionBody, Option<&mut Launcher>), Without<PlayerBody>>,
) {
    let on = tuning.is_some_and(|t| t.npcs_shoot());
    for (body, wielded, readied, stands, written) in &mut bodies {
        let next = launcher(combat.as_deref(), wielded).filter(|_| on).and_then(|class| {
            let (spec, speed) = flights.of(&class.row, readied?.ammo.as_ref()?, 1.0).ok()?;
            Some(Launcher { flight: Ballistics::of(&spec, speed), muzzle_m: aim.muzzle_m(stands), radius: spec.radius })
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

    /// `ammo` shot by `class`, drawn to `strength`: its record with the drop of now, and its speed, m/s; the reason when there is none.
    fn of(&self, class: &WeaponClass, ammo: &RecordId, strength: f32) -> Result<(ProjectileSpec, f32), &'static str> {
        let db = self.db();
        self.records.0.get::<Weapon>(ammo).ok_or("no record of its ammunition")?;
        let spec = self.record::<ProjectileSpec>(ammo).ok_or("no record says how it flies")?;
        let units = || ranged::speed_units(ranged::speed_gmsts(class.own_ammo).map(|(name, default)| gmst(db, name, default)), strength);
        let speed = spec.own_speed_at(strength).unwrap_or_else(|| mw_world::convert::meters(units()));
        if speed <= 0.0 {
            return Err("its speed is 0");
        }
        Ok((ProjectileSpec { gravity_scale: spec.gravity_scale * self.settings.gravity_mult, ..spec.clone() }, speed))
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
    &'static ActionCharacter,
    &'static ActionBody,
    &'static Combatant,
    &'static Wielded,
    &'static ReadiedShot,
    Option<&'static CombatSheet>,
    Has<PlayerBody>,
);

/// What a shot is made of.
#[derive(SystemParam)]
struct Making<'w, 's> {
    flights: Flights<'w>,
    aim: Res<'w, ShotAimSettings>,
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
        self.shooters.get(who).is_ok_and(|s| s.6)
    }

    /// The flight and what it lands, its token still 0 and its piece not taken yet, and the class that shot it; the reason when there is none.
    fn shot(&self, r: &ShotReleased) -> Result<(Launch, Flying, &WeaponClass), &'static str> {
        let (character, body, combatant, wielded, readied, link, player) = self.shooters.get(r.who).map_err(|_| "its shooter holds nothing")?;
        let ammo = readied.ammo.as_ref().ok_or("no ammunition left")?;
        let class = &launcher(self.combat.as_deref(), wielded).ok_or("no launcher in hand")?.row;
        let (spec, speed) = self.flights.of(class, ammo, r.strength)?;
        let weapon = |id: &RecordId| self.flights.records.0.get::<Weapon>(id);
        let bow = wielded.weapon.as_ref().and_then(weapon).ok_or("no launcher in hand")?;
        let arrow = weapon(ammo).ok_or("no record of its ammunition")?;
        let (Some(defense), Some(rules), Some(data)) = (&self.defense, &self.rules, &self.data) else { return Err("no combat rules in this run") };
        let sheet = link.zip(self.index.as_ref()).and_then(|(l, i)| self.sheets.get(i.get(l.owner)?).ok()).zip(self.stats.as_ref().map(|t| &*t.0));
        let params = &rules.0.params;
        let power = ranged::power(&attack_stats(defense, bow, sheet, params), &weapon_stats(arrow), r.strength, params);
        let mut shot = Shot::of(&data.movesets, &combatant.fighter, player, (r.mov, r.hit), r.strength, power).ok_or("its move has no such shot")?;
        shot.note = Some(shot_note(bow.data.weapon_type));
        let command = &character.command;
        let (sin, cos) = command.view.pitch.sin_cos();
        let from = self.aim.muzzle(body);
        let dir = sf_combat::shot_direction(from, command.aim, forward(command.view.yaw) * cos + Vec3::Y * sin, self.flights.settings.min_point_m);
        let spent = Spent { impact: spec.impact.clone(), radius: spec.radius, piece: None };
        let launch = Launch { token: 0, owner: character.id, spec, from, vel: dir * speed, burst_m: 0.0 };
        Ok((launch, Flying { shot, by: r.who, ammo: ammo.clone(), spent }, class))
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

/// Launches what a shooter let go and spends the piece (module docs, "Launch").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn loose(
    mut commands: Commands,
    mut released: MessageReader<ShotReleased>,
    making: Making,
    projectiles: Option<Res<Projectiles>>,
    mut rpg: Option<ResMut<Rpg>>,
    mut quivers: Query<Supplied, Without<PlayerBody>>,
    mut tokens: ResMut<ProjectileTokens>,
    mut shots: ResMut<ShotsInFlight>,
    mut measuring: Measuring,
    (mut out, mut heard): (MessageWriter<LaunchProjectile>, MessageWriter<FlightSound>),
) {
    if projectiles.is_none() {
        released.clear();
        return;
    }
    for r in released.read() {
        let made = making.shot(r).and_then(|(launch, mut flying, class)| {
            if making.is_player(r.who) {
                let rpg = rpg.as_mut().ok_or("the player carries nothing in this run")?;
                let stack = rpg.state.pc.loadout.slot(supply(class).id()).ok_or("nothing in its ammunition's slot")?;
                // What its script remembers has no place in a thing that was shot.
                let remembers = rpg.stack_memory(stack).is_some();
                let taken = rpg.state.pc.loadout.take(stack, 1).map_err(|_| "its ammunition cannot be taken")?;
                flying.spent.piece = loose_of(&taken.attrs, 1).filter(|_| !remembers);
            } else {
                let (mut quiver, placed) = quivers.get_mut(r.who).map_err(|_| "it carries no ammunition")?;
                flying.spent.piece = if let (Some(rpg), Some((placement, Character::Record { kind, id, .. }))) = (rpg.as_mut(), placed) {
                    let store = body_store(&mut rpg.state, &making.flights.records.0, ActorKey(placement.0.0), kind, id);
                    take_piece(&mut store.loadout, &quiver.ammo).map_err(|_| "its store has no such ammunition")?
                } else {
                    loose_of(&Attrs::new(), 1)
                };
                quiver.left = quiver.left.saturating_sub(1);
            }
            if class.own_ammo {
                commands.entity(r.who).insert(LeftHand { item: flying.ammo.clone(), by: r.mov });
            }
            Ok((launch, flying))
        });
        match made {
            Ok((launch, flying)) => {
                let token = tokens.take();
                info!("shot: {} flies at {:.1} m/s, drawn to {:.2}, {:.1} damage", flying.ammo, launch.vel.length(), r.strength, flying.shot.power.damage);
                measuring.ask(&making.flights.records.0, &flying);
                if let Some(sounds) = making.flights.sounds(&flying.ammo) {
                    heard.write(FlightSound { token, by: r.who, sounds });
                }
                shots.by_token.insert(token, flying);
                out.write(LaunchProjectile(Launch { token, ..launch }));
            }
            Err(why) => warn!("shot: nothing flies: {why}"),
        }
    }
}

/// A flight that ended: its arrow goes, and hits the body it struck, if any (module docs, "Land").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn land(
    mut commands: Commands,
    mut ended: MessageReader<ProjectileEnded>,
    mut clears: MessageReader<ClearProjectiles>,
    mut shots: ResMut<ShotsInFlight>,
    struck: Query<(Has<Combatant>, Has<PlayerBody>)>,
    mut stopping: Stopping,
) {
    let cleared = clears.read().count() > 0;
    if cleared {
        stopping.clear();
        for l in shots.landing.drain(..) {
            commands.entity(l.hit.defender).try_remove::<StruckByShot>();
        }
    }
    for end in ended.read() {
        // Not an arrow's: whoever launched it answers for it.
        let Some(Flying { mut shot, by, ammo, spent }) = shots.by_token.remove(&end.ended.token) else { continue };
        info!("shot: {ammo} ends: {:?}", end.ended.end);
        let Some(defender) = end.hit.filter(|_| matches!(end.ended.end, End::Character(_))) else {
            if !cleared {
                stopping.stop(&ammo, spent, &end.ended);
            }
            continue;
        };
        let (fights, player) = struck.get(defender).unwrap_or_default();
        if !player && !cleared {
            shot.token = stopping.strike(&ammo, spent, &end.ended);
        }
        if !fights {
            commands.entity(defender).try_insert(StruckByShot);
        }
        shots.landing.push(Landing { hit: LandShot { shot, by, defender, at: end.ended.at, direction: end.ended.dir }, waited: 0 });
    }
}

/// Hits whose body can take them go to this tick's combat step; one struck as a walker waits for its fighter, not for long
/// (module docs, "Land"). A body that is gone or dead by then takes nothing.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn deliver(
    mut commands: Commands,
    settings: Res<ShotSettings>,
    mut shots: ResMut<ShotsInFlight>,
    mut in_bodies: ResMut<BodyShots>,
    bodies: Query<Has<Combatant>, Without<Dead>>,
    mut out: MessageWriter<LandShot>,
) {
    if shots.landing.is_empty() {
        return;
    }
    let mut unmark = Vec::new();
    shots.landing.retain_mut(|l| {
        let defender = l.hit.defender;
        match bodies.get(defender) {
            Ok(true) => _ = out.write(l.hit.clone()),
            Ok(false) if sf_action::ClockTime::from_ticks(l.waited).secs() < settings.promote_wait_s => {
                l.waited += 1;
                return true;
            }
            Ok(false) => {
                info!("shot: {defender} became no fighter in {:.2} s: the hit is dropped", settings.promote_wait_s);
                unmark.push(defender);
            }
            Err(_) => unmark.push(defender),
        }
        if let Some(token) = l.hit.shot.token {
            in_bodies.delivered(token);
        }
        false
    });
    for body in unmark {
        // Another arrow in it still waits: the mark is that one's too.
        if !shots.landing.iter().any(|l| l.hit.defender == body) {
            commands.entity(body).try_remove::<StruckByShot>();
        }
    }
}
