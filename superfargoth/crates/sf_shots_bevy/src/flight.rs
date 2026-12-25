//! The flight of a shot (combat-delivery.md "Ranged sheet"): from the release over the air to the hit. A sheet draws and lets go
//! ([`ShotReleased`]); this module does the rest, for whoever shoots.
//!
//! - **Launch** ([`loose`]): the game says what leaves and takes the piece ([`ShotItems::shoot`](crate::ShotItems::shoot)). It leaves from
//!   `combat.ranged.height_frac` of the body's height, on its axis, so no wall is ever between the shooter and the shot; at the
//!   command's aim, else along its view ([`sf_combat::shot_direction`]). What it is worth is fixed here ([`Loosed::shot`]).
//! - **Land** ([`land`], [`deliver`]): a body hit takes the shot on the next combat step. One that does not fight is marked
//!   ([`StruckByShot`]) for the game to make it a fighter. One that is none after `combat.ranged.promote_wait_s` never felt it
//!   (logged): a hit never lands long after its shot. Every other end drops the shot; what the world stopped may stay there
//!   ([`crate::stick`]), and what a body took in it ([`crate::body`]).
//! - **Whose body**: the one played here ([`PlayerInput`]) keeps nothing, for a thing on one of its joints would hang before the eye.
//!   Another player's is a body like any other.
//! - **Sound**: the game's, sent along with the launch; `sf_audio_bevy::flight` plays it.
//! - **Clear** (another place, a load): every flight ends, and with them what waits to land.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::message::MessageCursor;
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_math::Vec3;
use sf_action::ClockTime;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, PlayerInput};
use sf_audio_bevy::flight::FlightSound;
use sf_audio_bevy::sf_audio::FlightSounds;
use sf_combat::Shot;
use sf_combat::projectile::{End, Launch, ProjectileSpec};
use sf_combat_bevy::projectile::{ClearProjectiles, LaunchProjectile, ProjectileEnded, ProjectileTokens, Projectiles, StruckByShot};
use sf_combat_bevy::{CombatSystems, Combatant, LandShot, ShotReleased};
use sf_controller::forward;
use sf_controller_bevy::Dead;
use sf_records::RecordId;
use sf_rpg::Attrs;

use crate::body::{BodyShots, measure};
use crate::hand::LeftHand;
use crate::look::StandIn;
use crate::stick::{Spent, Stopping};
use crate::{ItemsShot, ShotSettings, ShotSystems};

/// What the game lets fly for a release ([`ShotItems::shoot`](crate::ShotItems::shoot)); its piece is taken already.
#[derive(Clone, Debug, PartialEq)]
pub struct Loosed {
    pub item: RecordId,
    /// How it flies, as its record says; `combat.ranged.gravity_mult` is not in it.
    pub spec: ProjectileSpec,
    /// m/s.
    pub speed: f32,
    /// What it does where it lands.
    pub shot: Shot,
    /// The piece that was shot; `None`: nothing of it can lie anywhere.
    pub piece: Option<Attrs>,
    /// It was the thing in the hand itself, which is not shown there while the throw lasts ([`LeftHand`]).
    pub thrown: bool,
    /// `None`: it is silent.
    pub sounds: Option<FlightSounds>,
}

/// A shot in the air: what it lands and the record it is one of.
#[derive(Clone, Debug, PartialEq)]
pub struct Flying {
    pub shot: Shot,
    pub by: Entity,
    pub ammo: RecordId,
    /// What of it stays where it ends.
    pub spent: Spent,
    /// What it is drawn as ([`ShotItems::model`](crate::ShotItems::model)).
    pub model: Option<String>,
}

/// A hit on its way to the combat step, and the ticks it has waited for its body to become a fighter.
#[derive(Clone, Debug)]
pub struct Landing {
    hit: LandShot,
    waited: u32,
}

/// Every shot in the air, by its flight's token, and the hits that wait for the next combat step (host state; not saved: a
/// load clears the flights).
#[derive(Resource, Clone, Debug, Default)]
pub struct ShotsInFlight {
    pub by_token: BTreeMap<u64, Flying>,
    /// What each is drawn as without a model ([`ShotItems::stand_in`](crate::ShotItems::stand_in)).
    pub stand_ins: BTreeMap<u64, StandIn>,
    pub landing: Vec<Landing>,
}

impl ShotsInFlight {
    /// The shot of `token`'s flight; `None` when it is none.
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

/// Registers the flights ([`crate::SfShotsPlugin`] calls it). They fly where `SfProjectilePlugin` runs.
pub(crate) fn add(app: &mut App) {
    app.init_resource::<ShotsInFlight>()
        .init_resource::<ProjectileTokens>()
        .add_message::<ShotReleased>()
        .add_message::<LandShot>()
        .add_message::<LaunchProjectile>()
        .add_message::<FlightSound>()
        .add_message::<ProjectileEnded>()
        .add_message::<ClearProjectiles>()
        .add_systems(FixedUpdate, deliver.after(ActionSystems::Command).before(CombatSystems::Step))
        .add_systems(FixedUpdate, loose.in_set(ShotSystems::Loose).run_if(on_message::<ShotReleased>))
        .add_systems(FixedUpdate, land.in_set(ShotSystems::Land));
}

/// Launches what a shooter let go (module docs, "Launch").
fn loose(world: &mut World, mut told: Local<MessageCursor<ShotReleased>>) {
    let released: Vec<ShotReleased> = told.read(world.resource::<Messages<ShotReleased>>()).copied().collect();
    if !world.contains_resource::<Projectiles>() {
        return;
    }
    for r in &released {
        if let Err(why) = launch(world, r) {
            warn!("shot: nothing flies: {why}");
        }
    }
}

/// Puts the shot of `r` in the air; the reason when there is none.
fn launch(world: &mut World, r: &ShotReleased) -> Result<(), &'static str> {
    let ItemsShot(items) = world.get_resource::<ItemsShot>().cloned().ok_or("the game says nothing of shots")?;
    let settings = *world.resource::<ShotSettings>();
    let (Some(character), Some(body)) = (world.get::<ActionCharacter>(r.who), world.get::<ActionBody>(r.who)) else {
        return Err("its shooter holds nothing");
    };
    let command = &character.command;
    let (sin, cos) = command.view.pitch.sin_cos();
    let from = settings.muzzle(body);
    let dir = sf_combat::shot_direction(from, command.aim, forward(command.view.yaw) * cos + Vec3::Y * sin, settings.min_point_m);
    let owner = character.id;

    let Loosed { item, spec, speed, shot, piece, thrown, sounds } = items.shoot(world, r)?;
    let spec = settings.flown(spec);
    let token = world.resource_mut::<ProjectileTokens>().take();
    info!("shot: {item} flies at {speed:.1} m/s, drawn to {:.2}, {:.1} damage", r.strength, shot.power.damage);
    if thrown && let Ok(mut who) = world.get_entity_mut(r.who) {
        who.insert(LeftHand { item: item.clone(), by: r.mov });
    }
    measure(world, &spec.impact, |world| if items.bounds(world, &item).is_some() { None } else { items.body_model(world, &item) });
    if let Some(sounds) = sounds {
        world.write_message(FlightSound { token, by: r.who, sounds });
    }
    let spent = Spent { impact: spec.impact.clone(), radius: spec.radius, piece };
    let (model, stand_in) = (items.model(world, &item), items.stand_in(world, &item));
    let mut shots = world.resource_mut::<ShotsInFlight>();
    shots.stand_ins.insert(token, stand_in);
    shots.by_token.insert(token, Flying { shot, by: r.who, ammo: item, spent, model });
    world.write_message(LaunchProjectile(Launch { token, owner, spec, from, vel: dir * speed, burst_m: 0.0 }));
    Ok(())
}

/// A flight that ended: its shot goes, and hits the body it struck, if any (module docs, "Land").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn land(
    mut commands: Commands,
    mut ended: MessageReader<ProjectileEnded>,
    mut clears: MessageReader<ClearProjectiles>,
    mut shots: ResMut<ShotsInFlight>,
    struck: Query<(Has<Combatant>, Has<PlayerInput>)>,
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
        shots.stand_ins.remove(&end.ended.token);
        // Not a shot's: whoever launched it answers for it.
        let Some(Flying { mut shot, by, ammo, spent, .. }) = shots.by_token.remove(&end.ended.token) else { continue };
        info!("shot: {ammo} ends: {:?}", end.ended.end);
        let Some(defender) = end.hit.filter(|_| matches!(end.ended.end, End::Character(_))) else {
            if !cleared {
                stopping.stop(&ammo, spent, &end.ended);
            }
            continue;
        };
        let (fights, played) = struck.get(defender).unwrap_or_default();
        if !played && !cleared {
            shot.token = stopping.strike(&ammo, spent, &end.ended);
        }
        if !fights {
            commands.entity(defender).try_insert(StruckByShot);
        }
        shots.landing.push(Landing { hit: LandShot { shot, by, defender, at: end.ended.at, direction: end.ended.dir }, waited: 0 });
    }
}

/// Hits whose body can take them go to this tick's combat step; one struck that does not fight waits for its fighter, not for
/// long (module docs, "Land"). A body that is gone or dead by then takes nothing.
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
            Ok(false) if ClockTime::from_ticks(l.waited).secs() < settings.promote_wait_s => {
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
        // Another shot in it still waits: the mark is that one's too.
        if !shots.landing.iter().any(|l| l.hit.defender == body) {
            commands.entity(body).try_remove::<StruckByShot>();
        }
    }
}
