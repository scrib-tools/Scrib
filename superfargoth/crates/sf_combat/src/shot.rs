//! What leaves the hand (combat-delivery.md "Ranged sheet"): a [`HitSource::Shot`] row's numbers, taken as the shot is
//! released. The flight carries them, so nothing that happens to the shooter afterwards (another weapon, a hit, death)
//! changes what lands.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sf_action::{CharacterId, RuleKey, TagId};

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

/// The unit direction of `v` over the ground; zero when it has none.
pub(crate) fn planar(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z).normalize_or_zero()
}
