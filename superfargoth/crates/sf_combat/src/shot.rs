//! What leaves the hand (combat-delivery.md "Ranged sheet"): a [`HitSource::Shot`] row's numbers, taken as the shot is
//! released. The flight carries them, so nothing that happens to the shooter afterwards (another weapon, a hit, death)
//! changes what lands.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sf_action::{CharacterId, RuleKey, TagId};
use sf_coords::WorldPos;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::fighter::Fighter;
use crate::sheet::{HitRow, HitSource, Movesets};

/// What a shot's hit is worth, fixed as it left: nothing its shooter takes in hand afterwards changes it. The host fills
/// it and its rules read it back ([`crate::Contact::shot`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShotPower {
    /// Damage at motion value 1, the strength counted in.
    pub damage: f32,
    /// x the row's poise damage, and x the push: the weapon's own.
    pub poise: f32,
    /// x the push: the shooter's skill.
    pub skill: f32,
    /// The weapon's traits, bits the host's rules define (what it is made of).
    pub traits: u32,
}

impl ShotPower {
    /// This damage and nothing else to tell.
    #[must_use]
    pub const fn new(damage: f32) -> Self {
        Self { damage, poise: 1.0, skill: 1.0, traits: 0 }
    }
}

/// A shot in flight, as far as its hit goes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    /// The shooter as it let go.
    pub by: Fighter,
    /// The shooter is a player character (the difficulty's damage scales).
    pub player: bool,
    /// Who gets the blame.
    pub credit: Option<CharacterId>,
    pub mov: RuleKey,
    pub hit: u8,
    pub row: HitRow,
    /// How far it was drawn, 0..=1.
    pub strength: f32,
    pub power: ShotPower,
    /// The sheet's hit feel weight class and hit-stop ease.
    pub feel: TagId,
    pub ease: f32,
}

impl Shot {
    /// The shot of row `hit` of `by`'s move `mov` ([`crate::CombatEvent::ShotReleased`]). `None`: no such row, or no shot.
    #[must_use]
    pub fn of(movesets: &Movesets, by: &Fighter, player: bool, (mov, hit): (RuleKey, u8), strength: f32, power: ShotPower) -> Option<Self> {
        let sheet = movesets.sheets.get(&by.moveset)?;
        let row = *sheet.moves.moves.get(&mov)?.hits.get(usize::from(hit))?;
        (row.source == HitSource::Shot).then(|| Self {
            by: by.clone(),
            player,
            credit: Some(by.id),
            mov,
            hit,
            row,
            strength,
            power,
            feel: sheet.feel,
            ease: sheet.hit_stop.ease,
        })
    }
}

/// A shot that struck a body, for the next combat step ([`crate::CombatCtx::shots`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShotContact {
    pub shot: Shot,
    pub defender: CharacterId,
    /// In the step's frame.
    pub point: Vec3,
    /// The way it flew (any length).
    pub direction: Vec3,
}

pub const MIN_POINT: Def<f32> = def!(float "combat.delivery.aim.min_point_m" = 1.5)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("An aimed point nearer than this to where the shot leaves is not aimed at: the shot follows the view (so it never flies sideways at a wall beside its shooter)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The unit direction of a shot from `muzzle`: at `aim` ([`sf_action::Command::aim`]), else along the unit `view`; also when
/// the point is nearer than `min` or behind the muzzle.
#[must_use]
pub fn shot_direction(muzzle: WorldPos, aim: Option<WorldPos>, view: Vec3, min: f32) -> Vec3 {
    let to = aim.map(|p| muzzle.delta_f32(p)).filter(|d| d.length() >= min && d.dot(view) > 0.0);
    to.and_then(Vec3::try_normalize).unwrap_or(view)
}

/// The unit direction of `v` over the ground; zero when it has none.
pub(crate) fn planar(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z).normalize_or_zero()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shot_flies_at_its_point_unless_that_is_too_near_or_behind() {
        let muzzle = WorldPos::ORIGIN.offset(Vec3::Y);
        let toward = |p: Option<Vec3>| shot_direction(muzzle, p.map(|p| WorldPos::ORIGIN.offset(p)), Vec3::Z, 1.5);
        assert_eq!(toward(None), Vec3::Z);
        assert!((toward(Some(Vec3::new(10.0, 1.0, 10.0))) - Vec3::new(1.0, 0.0, 1.0).normalize()).length() < 1e-6);
        assert_eq!(toward(Some(Vec3::new(1.0, 1.0, 0.5))), Vec3::Z, "beside it");
        assert_eq!(toward(Some(Vec3::new(3.0, 1.0, -9.0))), Vec3::Z, "behind it");
    }
}
