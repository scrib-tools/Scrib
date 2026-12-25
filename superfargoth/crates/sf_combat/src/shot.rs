//! What leaves the hand (combat-delivery.md "Ranged sheet"): a [`HitSource::Shot`] row's numbers, taken as the shot is
//! released. The flight carries them, so nothing that happens to the shooter afterwards (another weapon, a hit, death)
//! changes what lands.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sf_action::{CharacterId, RuleKey, TagId};
use sf_coords::WorldPos;
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::HurtShape;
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
    /// How well its shooter aimed as it left, in the host rules' own measure; `None`: they do not ask.
    #[serde(default)]
    pub accuracy: Option<f32>,
}

impl ShotPower {
    /// This damage and nothing else to tell.
    #[must_use]
    pub const fn new(damage: f32) -> Self {
        Self { damage, poise: 1.0, skill: 1.0, traits: 0, accuracy: None }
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
    /// The host's own note about what shot it, handed back by its hit ([`crate::CombatEvent::HitLanded`]): by then the
    /// shooter may hold something else, or nothing.
    #[serde(default)]
    pub note: Option<TagId>,
    /// The token of its launch, which the host writes on it ([`crate::projectile::Launch::token`]); handed back by its hit, so the
    /// flight behind an accepted hit is known. A burst's hits all have it.
    #[serde(default)]
    pub token: Option<u64>,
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
            note: None,
            token: None,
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

pub const TRACE_MAX: Def<f32> = def!(float "combat.delivery.aim.trace_max_m" = 200.0)
    .range(50.0, 500.0)
    .unit(Unit::Meters)
    .help("How far ahead a shot looks for what the middle of the screen covers; past it, it is aimed at this distance")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// A body a shot can be aimed at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimBody {
    pub feet: WorldPos,
    pub yaw: f32,
    pub hurt: HurtShape,
}

/// The point the ray from `eye` along the unit `dir` covers ([`sf_action::Command::aim`]): the nearest of the `world` (the distance
/// from a point along a direction within a length) and the `bodies`, not counting what is nearer to the eye than the
/// `muzzle` is deep; within `max` m of there, else that far.
#[must_use]
pub fn aim_point(
    eye: WorldPos,
    dir: Vec3,
    muzzle: WorldPos,
    max: f32,
    world: impl FnOnce(WorldPos, Vec3, f32) -> Option<f32>,
    bodies: impl IntoIterator<Item = AimBody>,
) -> WorldPos {
    let from = eye.offset(dir * eye.delta_f32(muzzle).dot(dir).max(0.0));
    let struck = bodies.into_iter().filter_map(|b| {
        let start = b.feet.delta_f32(from);
        crate::projectile::entry(&b.hurt, b.yaw, start, start + dir * max, 0.0).map(|share| share * max)
    });
    from.offset(dir * struck.chain(world(from, dir, max)).fold(max, f32::min))
}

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

    /// The eye 3 m behind and over a shooter: what stands between them is not aimed at, the body ahead is before the wall behind it,
    /// a wall before the body wins, and nothing at all is `max` past the shooter.
    #[test]
    fn the_aim_is_the_nearest_thing_past_the_shooter() {
        let at = |v: Vec3| WorldPos::ORIGIN.offset(v);
        let (eye, muzzle) = (at(Vec3::new(0.5, 1.5, -3.0)), at(Vec3::new(0.0, 1.4, 0.0)));
        let body = |z: f32| AimBody { feet: at(Vec3::new(0.5, 0.0, z)), yaw: 0.0, hurt: HurtShape::from_capsule(0.4, 1.8) };
        let wall = |z: f32| move |from: WorldPos, dir: Vec3, max: f32| Some((z - WorldPos::ORIGIN.delta_f32(from).z) / dir.z).filter(|d| (0.0..=max).contains(d));
        let none = |_: WorldPos, _: Vec3, _: f32| None;
        let z = |p: WorldPos| {
            let p = WorldPos::ORIGIN.delta_f32(p);
            assert!((p.x - 0.5).abs() < 1e-4 && (p.y - 1.5).abs() < 1e-4, "{p}");
            p.z
        };
        let aim = |w: &dyn Fn(WorldPos, Vec3, f32) -> Option<f32>, bodies: &[AimBody]| z(aim_point(eye, Vec3::Z, muzzle, 100.0, w, bodies.iter().copied()));
        assert!((aim(&none, &[]) - 100.0).abs() < 1e-3);
        assert!((aim(&none, &[body(-1.5)]) - 100.0).abs() < 1e-3, "between the eye and the shooter");
        assert!((aim(&wall(-1.0), &[]) - 100.0).abs() < 1e-3, "the same for the world");
        assert!((aim(&wall(20.0), &[]) - 20.0).abs() < 1e-3);
        assert!((9.5..9.95).contains(&aim(&wall(20.0), &[body(30.0), body(10.0)])), "the near side of the nearer body");
        assert!((aim(&wall(5.0), &[body(10.0)]) - 5.0).abs() < 1e-3);
    }
}
