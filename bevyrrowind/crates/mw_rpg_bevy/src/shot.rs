//! The player's shots (superfargoth combat-delivery.md "Ranged sheet"): from the equipped ammunition over the flight to the
//! hit. The launcher's sheet draws and lets go (`sf_combat_bevy::ShotReleased`); this module does the rest.
//!
//! - **Switch**: `mw.combat.ranged.enabled` ([`mw_combat::ranged::ENABLED`]), read where the weapon's class is chosen
//!   (`mw_player_bevy::combat`). A draw or a flight under way when it goes off is finished here.
//! - **Ammunition** ([`ready`]): the piece in the ammunition slot, when its type is one the held weapon's class shoots
//!   (`combat/weapon_classes.ron` `ammo`), is the player's [`ReadiedShot`]; without one the draw is withheld and the press says
//!   why ([`refuse`]). One piece leaves the stack as the shot does, never earlier.
//! - **Thrown**: a class with `own_ammo` shoots the weapon in the main hand itself, from that very stack. It is offered only while it
//!   is the weapon the draw began with ([`Wielded`]): one swapped in meanwhile is not thrown by the old draw. The last piece of
//!   the stack leaves the hand bare, whatever else the inventory holds of it; the default class plays once the throw has ended.
//! - **Launch** ([`loose`]): from `mw.combat.ranged.height_frac` of the body's height, on its axis, so no wall is ever between
//!   the shooter and the arrow; at the command's aim ([`mw_player_bevy::shot_aim`]), else along its view ([`sf_combat::shot_direction`]). How it flies: the
//!   `sf.combat.projectile` record named after the ammunition, else after its type. What it is worth is fixed here
//!   ([`mw_combat::ranged`]).
//! - **Land** ([`land`], [`deliver`]): a body hit takes the shot on the next combat step. A peaceful walker is a fighter first
//!   ([`StruckByShot`]), a tick later, a creature as soon as its rig's sheet is built. One that is none after
//!   `mw.combat.ranged.promote_wait_s` never felt it (logged): a hit never lands long after its arrow. Every other end drops the shot.
//! - **Look**: [`crate::shot_look`].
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
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use mw_player_bevy::combat::{ArmedClass, ModernRules, PlayerCombat, ReadiedShot, Stance, Wielded, withhold_shot};
use mw_player_bevy::defense::{DefenseRecords, attack_stats, type_word, weapon_stats};
use mw_player_bevy::npc_fighters::StruckByShot;
use mw_player_bevy::shot_aim::ShotAimSettings;
use mw_rpg::MwSlot;
use mw_walkers_bevy::physics::Dead;
use sf_action::ActionClass;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems};
use sf_combat::projectile::{End, Launch, ProjectileSpec};
use sf_combat::{Shot, shot};
use sf_combat_bevy::projectile::{ClearProjectiles, LaunchProjectile, ProjectileEnded, ProjectileTokens, Projectiles};
use sf_combat_bevy::{CombatData, CombatSystems, Combatant, LandShot, ShotReleased};
use sf_controller::forward;
use sf_records::RecordId;
use sf_stats_bevy::Stats;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui_bevy::Toasts;
use tes3::esp::Weapon;

use crate::dialogue::Rpg;
use crate::inventory::ItemRecords;
use crate::shot_look::LeftHand;
use crate::stats::MwStats;

/// The live values of `mw.combat.ranged.promote_wait_s`, `mw.combat.ranged.gravity_mult` and `combat.delivery.aim.min_point_m`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ShotSettings {
    pub promote_wait_s: f32,
    pub gravity_mult: f32,
    pub min_point_m: f32,
}

impl Default for ShotSettings {
    fn default() -> Self {
        Self {
            promote_wait_s: ranged::PROMOTE_WAIT_S.default_value(),
            gravity_mult: ranged::GRAVITY_MULT.default_value(),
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
    by_token: BTreeMap<u64, Flying>,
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
    app.init_resource::<ShotSettings>()
        .init_resource::<ShotAimSettings>()
        .init_resource::<ShotsInFlight>()
        .init_resource::<ProjectileTokens>()
        .add_message::<ShotReleased>()
        .add_message::<LandShot>()
        .add_message::<LaunchProjectile>()
        .add_message::<ProjectileEnded>()
        .add_message::<ClearProjectiles>()
        .add_systems(FixedUpdate, ready.before(withhold_shot).before(CombatSystems::Gate))
        .add_systems(FixedUpdate, deliver.after(ActionSystems::Command).before(CombatSystems::Step))
        .add_systems(FixedUpdate, (refuse, loose).chain().after(CombatSystems::Step).before(CombatSystems::Launch))
        .add_systems(FixedUpdate, land.after(CombatSystems::Delivery));
    let _ = app.add_tunable(&ranged::PROMOTE_WAIT_S).bind_resource(|s: &mut ShotSettings, v| s.promote_wait_s = v);
    let _ = app.add_tunable(&ranged::GRAVITY_MULT).bind_resource(|s: &mut ShotSettings, v| s.gravity_mult = v);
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

/// Keeps the player's [`ReadiedShot`] (module docs, "Ammunition").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn ready(
    mut commands: Commands,
    (combat, rpg, records): (Option<Res<PlayerCombat>>, Option<Res<Rpg>>, Res<ItemRecords>),
    mut bodies: Query<(Entity, &Wielded, Option<&mut ReadiedShot>), With<PlayerBody>>,
) {
    for (body, wielded, readied) in &mut bodies {
        let ammo = launcher(combat.as_deref(), wielded).zip(rpg.as_ref()).and_then(|(class, rpg)| {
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

/// What a shot is made of.
#[derive(SystemParam)]
struct Making<'w, 's> {
    settings: Res<'w, ShotSettings>,
    aim: Res<'w, ShotAimSettings>,
    combat: Option<Res<'w, PlayerCombat>>,
    records: Res<'w, ItemRecords>,
    live: Option<Res<'w, LiveRecords>>,
    defense: Option<Res<'w, DefenseRecords>>,
    rules: Option<Res<'w, ModernRules>>,
    data: Option<Res<'w, CombatData>>,
    stats: Option<Res<'w, MwStats>>,
    sheets: Query<'w, 's, (&'static PlayerCharacter, &'static Stats)>,
    shooters: Query<'w, 's, (&'static ActionCharacter, &'static ActionBody, &'static Combatant, &'static Wielded, &'static ReadiedShot), With<PlayerBody>>,
}

impl Making<'_, '_> {
    /// The flight and what it lands, its token still 0, and the class that shot it; the reason when there is none.
    fn shot(&self, r: &ShotReleased) -> Result<(Launch, Flying, &WeaponClass), &'static str> {
        let (character, body, combatant, wielded, readied) = self.shooters.get(r.who).map_err(|_| "its shooter is no player")?;
        let ammo = readied.ammo.as_ref().ok_or("no ammunition left")?;
        let class = &launcher(self.combat.as_deref(), wielded).ok_or("no launcher in hand")?.row;
        let db = self.live.as_ref().map_or(&self.records.0, |l| &l.0);
        let weapon = |id: &RecordId| self.records.0.get::<Weapon>(id);
        let bow = wielded.weapon.as_ref().and_then(weapon).ok_or("no launcher in hand")?;
        let arrow = weapon(ammo).ok_or("no record of its ammunition")?;
        let spec = db.get::<ProjectileSpec>(ammo).or_else(|| db.get(&RecordId::new(type_word(arrow.data.weapon_type)))).ok_or("no record says how it flies")?;
        let units = || ranged::speed_units(ranged::speed_gmsts(class.own_ammo).map(|(name, default)| gmst(db, name, default)), r.strength);
        let speed = spec.own_speed_at(r.strength).unwrap_or_else(|| mw_world::convert::meters(units()));
        if speed <= 0.0 {
            return Err("its speed is 0");
        }
        let (Some(defense), Some(rules), Some(data)) = (&self.defense, &self.rules, &self.data) else { return Err("no combat rules in this run") };
        let sheet = self.sheets.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, s)| s).zip(self.stats.as_ref().map(|s| &s.table.table));
        let params = &rules.0.params;
        let power = ranged::power(&attack_stats(defense, bow, sheet, params), &weapon_stats(arrow), r.strength, params);
        let shot = Shot::of(&data.movesets, &combatant.fighter, true, (r.mov, r.hit), r.strength, power).ok_or("its move has no such shot")?;
        let command = &character.command;
        let (sin, cos) = command.view.pitch.sin_cos();
        let from = self.aim.muzzle(body);
        let dir = sf_combat::shot_direction(from, command.aim, forward(command.view.yaw) * cos + Vec3::Y * sin, self.settings.min_point_m);
        let spec = ProjectileSpec { gravity_scale: spec.gravity_scale * self.settings.gravity_mult, ..spec.clone() };
        let launch = Launch { token: 0, owner: character.id, spec, from, vel: dir * speed, burst_m: 0.0 };
        Ok((launch, Flying { shot, by: r.who, ammo: ammo.clone() }, class))
    }
}

/// Launches what the player let go and spends the piece (module docs, "Launch").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn loose(
    mut commands: Commands,
    mut released: MessageReader<ShotReleased>,
    making: Making,
    projectiles: Option<Res<Projectiles>>,
    rpg: Option<ResMut<Rpg>>,
    mut tokens: ResMut<ProjectileTokens>,
    mut shots: ResMut<ShotsInFlight>,
    mut out: MessageWriter<LaunchProjectile>,
) {
    let (Some(_), Some(mut rpg)) = (projectiles, rpg) else {
        released.clear();
        return;
    };
    for r in released.read() {
        let made = making.shot(r).and_then(|(launch, flying, class)| {
            let loadout = &mut rpg.state.pc.loadout;
            let stack = loadout.slot(supply(class).id()).ok_or("nothing in its ammunition's slot")?;
            loadout.take(stack, 1).map_err(|_| "its ammunition cannot be taken")?;
            if class.own_ammo {
                commands.entity(r.who).insert(LeftHand { item: flying.ammo.clone(), by: r.mov });
            }
            Ok((launch, flying))
        });
        match made {
            Ok((launch, flying)) => {
                let token = tokens.take();
                info!("shot: {} flies at {:.1} m/s, drawn to {:.2}, {:.1} damage", flying.ammo, launch.vel.length(), r.strength, flying.shot.power.damage);
                shots.by_token.insert(token, flying);
                out.write(LaunchProjectile(Launch { token, ..launch }));
            }
            Err(why) => warn!("shot: nothing flies: {why}"),
        }
    }
}

/// A flight that ended: its arrow goes, and hits the body it struck, if any (module docs, "Land").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn land(
    mut commands: Commands,
    mut ended: MessageReader<ProjectileEnded>,
    mut clears: MessageReader<ClearProjectiles>,
    mut shots: ResMut<ShotsInFlight>,
    fighters: Query<(), With<Combatant>>,
) {
    if clears.read().count() > 0 {
        for l in shots.landing.drain(..) {
            commands.entity(l.hit.defender).try_remove::<StruckByShot>();
        }
    }
    for end in ended.read() {
        // Not an arrow's: whoever launched it answers for it.
        let Some(Flying { shot, by, ammo }) = shots.by_token.remove(&end.ended.token) else { continue };
        info!("shot: {ammo} ends: {:?}", end.ended.end);
        let Some(defender) = end.hit.filter(|_| matches!(end.ended.end, End::Character(_))) else { continue };
        if !fighters.contains(defender) {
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
        false
    });
    for body in unmark {
        // Another arrow in it still waits: the mark is that one's too.
        if !shots.landing.iter().any(|l| l.hit.defender == body) {
            commands.entity(body).try_remove::<StruckByShot>();
        }
    }
}
