//! A body that lies (combat.md "Reactions, ragdoll and Delirium"): whether a blow reaches somebody who is knocked down or
//! getting up, and where the body lies while physics holds it.
//!
//! A knockdown and its get-up carry the same i-frame windows a dodge does. For whom [`DownTuning`] lets lie open those
//! windows protect no more: the blow takes health and may kill, but starts no reaction ([`Defence::Lying`]). A dodge's stay.

use glam::{Quat, Vec3};
use sf_action::{ClockTime, MovesetKey, RuleKey};
use sf_coords::WorldPos;
use sf_tunables::{Def, Net, def};

use crate::shape::{HurtSet, HurtShape, PosedLimbs};
use crate::sheet::{HitMask, Movesets};
use crate::step::{SocketSource, hurt_pose};
use crate::Fighter;

pub const STRUCK: Def<bool> = def!(bool "combat.down.struck" = true)
    .help("Somebody who is no player can be struck while knocked down and getting up")
    .net(Net::Gameplay);
pub const STRUCK_PLAYER: Def<bool> = def!(bool "combat.down.struck_player" = false)
    .help("A player can be struck while knocked down and getting up")
    .net(Net::Gameplay);

/// Who can be struck while down (`Movesets::down`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownTuning {
    pub others: bool,
    pub players: bool,
}

impl Default for DownTuning {
    fn default() -> Self {
        Self { others: STRUCK.default_value(), players: STRUCK_PLAYER.default_value() }
    }
}

/// What a fighter's own move does about a blow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Defence {
    Open,
    /// It lies, or gets up: struck, without a reaction.
    Lying,
    /// The blow passes.
    Evading,
}

impl Movesets {
    /// What the move `mov` does about a blow with `flags` at its clock `t`: the one answer for blades, shots and areas.
    #[must_use]
    pub fn defence(&self, moveset: MovesetKey, mov: RuleKey, t: ClockTime, flags: HitMask, player: bool) -> Defence {
        match self.spec(moveset, mov).filter(|s| s.iframes_at(t).covers(flags)) {
            None => Defence::Open,
            Some(s) if s.down && (if player { self.down.players } else { self.down.others }) => Defence::Lying,
            Some(_) => Defence::Evading,
        }
    }
}

/// Where a body lies while physics holds it: a place on the ground of its own (the character's root stays behind), and its
/// limbs around it at their real size, in the rig's order.
#[derive(Clone, Debug, PartialEq)]
pub struct Lying {
    pub feet: WorldPos,
    pub yaw: f32,
    pub limbs: Vec<(Vec3, Vec3, f32)>,
}

/// `who`'s limbs around its feet (facing +Z, real size) in the clip of `mov` at `t`; `None`: its rig has none.
#[must_use]
pub fn posed_limbs(movesets: &Movesets, sockets: &dyn SocketSource, who: &Fighter, mov: RuleKey, t: ClockTime) -> Option<PosedLimbs> {
    let mut pose = crate::HurtPose::new();
    let set: &HurtSet = hurt_pose(movesets, sockets, who.moveset, mov, t, &mut pose)?;
    let mut limbs = PosedLimbs::new();
    set.pose(&pose, Vec3::ZERO, 0.0, &mut limbs);
    let scale = who.hurt.rig_scale.max(1e-3);
    for (a, b, r) in &mut limbs {
        (*a, *b, *r) = (*a * scale, *b * scale, *r * scale);
    }
    Some(limbs)
}

/// `hurt` laid along `limbs`: a capsule between their two ends furthest apart, as thick as they spread about that line and
/// no thicker than the body standing. What flies tests this.
#[must_use]
pub fn laid(hurt: &HurtShape, limbs: &[(Vec3, Vec3, f32)]) -> HurtShape {
    let ends: Vec<Vec3> = limbs.iter().flat_map(|&(a, b, _)| [a, b]).collect();
    let Some((a, b)) = furthest(&ends) else { return *hurt };
    #[allow(clippy::cast_precision_loss)] // a rig's limbs
    let spread = ends.iter().map(|&e| crate::closest_on_segment(a, b, e).distance(e)).sum::<f32>() / ends.len() as f32;
    let thick = limbs.iter().map(|l| l.2).fold(0.0, f32::max);
    let radius = (spread + thick).min(hurt.radius);
    HurtShape { bottom: a, top: b, radius, head: b, head_radius: radius, ..*hurt }
}

/// The two of `points` furthest apart.
#[must_use]
pub fn furthest(points: &[Vec3]) -> Option<(Vec3, Vec3)> {
    let pairs = points.iter().enumerate().flat_map(|(i, &a)| points[i..].iter().map(move |&b| (a, b)));
    pairs.max_by(|x, y| x.0.distance_squared(x.1).total_cmp(&y.0.distance_squared(y.1)))
}

/// `v` out of the frame facing `yaw`.
pub(crate) fn turned(yaw: f32, v: Vec3) -> Vec3 {
    Quat::from_rotation_y(yaw) * v
}
