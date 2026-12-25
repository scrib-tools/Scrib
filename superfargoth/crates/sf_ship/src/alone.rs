//! Sailing with the wheel only (`docs/specs/ships.md` "Wheel only"): the anchor, the sails and their yards look after themselves.
//! Each control moves at the pace its own station has, so the crew nobody sees is as quick as the player's hands.

use std::f32::consts::{PI, TAU};

use glam::Vec3;

use crate::{Control, Controls, Motion, Sail, ShipDef};

/// Full way in this many seconds, for a control no station of the ship works.
const UNSEEN_S: f32 = 3.0; // tunables: const (a fallback; a ship says its own with a station)

/// `value` moved toward `to` by at most `by`.
fn toward(value: f32, to: f32, by: f32) -> f32 {
    value + (to - value).clamp(-by, by)
}

impl Sail {
    /// The yard, -1 to 1, that pulls ahead the most in a wind that blows as `wind` over the moving ship (the ship's own frame):
    /// half way between the wind and the bow, as far as the yard swings.
    #[must_use]
    pub fn best_yard(&self, wind: Vec3) -> f32 {
        if self.swing_deg <= 0.0 || wind.with_y(0.0).length_squared() < 1e-6 {
            return 0.0;
        }
        // The turn about +y from the bow to where the wind blows.
        let off = (-wind.x).atan2(-wind.z);
        let off = if off > PI { off - TAU } else { off };
        (0.5 * off / self.swing_deg.to_radians()).clamp(-1.0, 1.0)
    }
}

impl ShipDef {
    /// How much of a control's way is done in a second, by the quickest station that works it.
    fn pace(&self, what: Control) -> f32 {
        let works = self.stations.iter().flat_map(|s| &s.works).filter(|w| w.what == what);
        works.map(|w| w.per_s.abs()).reduce(f32::max).filter(|p| *p > 0.0).unwrap_or(1.0 / UNSEEN_S)
    }

    /// Whoever stands at the wheel says `ahead` (over 0: go; under 0: slower, then stop) and `right`, -1 to 1 each. To go, the anchor
    /// comes up and the sails go down; to stop, the sails are rolled up and then the anchor drops. The wheel comes back by itself.
    pub fn steer_alone(&self, controls: &mut Controls, ahead: f32, right: f32, dt: f32) {
        let unit = |v: f32| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
        let (ahead, right) = (unit(ahead), unit(right));
        controls.wheel = toward(controls.wheel, right, self.pace(Control::Wheel) * dt);
        for (i, trim) in controls.sails.iter_mut().enumerate() {
            trim.set = (trim.set + ahead * self.pace(Control::Set(i)) * dt).clamp(0.0, 1.0);
        }
        let rolled_up = controls.sails.iter().all(|t| t.set <= 0.0);
        if self.anchor.is_some() && (ahead > 0.0 || (ahead < 0.0 && rolled_up)) {
            controls.anchor = (controls.anchor - ahead * self.pace(Control::Anchor) * dt).clamp(0.0, 1.0);
        }
    }

    /// Turns every yard toward where it pulls best.
    pub fn trim_alone(&self, controls: &mut Controls, motion: &Motion, dt: f32) {
        for (i, (sail, trim)) in self.sails.iter().zip(&mut controls.sails).enumerate() {
            let wind = motion.rotation.inverse() * (motion.wind - motion.at(sail.at));
            trim.yard = toward(trim.yard, sail.best_yard(wind), self.pace(Control::Yard(i)) * dt);
        }
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // the ends of a range are exact
mod tests {
    use glam::Quat;

    use super::*;
    use crate::{Anchor, Rudder, Trim, tests::raft};

    fn ship() -> ShipDef {
        ShipDef {
            sails: vec![Sail { at: Vec3::Y * 5.0, area_m2: 100.0, swing_deg: 60.0, yard: Vec3::ZERO, drawn_m2: 0.0 }],
            rudder: Some(Rudder { at: Vec3::Z * 5.0, area_m2: 1.0, swing_deg: 35.0 }),
            anchor: Some(Anchor { at: Vec3::ZERO, chain_m: 10.0, slack_m: 1.0, holds_n: 1e5 }),
            ..raft()
        }
    }

    fn still(wind: Vec3) -> Motion {
        Motion { rotation: Quat::from_rotation_y(0.7), velocity: Vec3::ZERO, spin: Vec3::ZERO, mass_center: Vec3::ZERO, wind }
    }

    /// No yard one could set by hand pulls harder, wherever the wind comes from.
    #[test]
    fn the_yard_it_picks_is_the_best_one() {
        let ship = ship();
        let sail = ship.sails[0];
        for degrees in (-180_i16..=180).step_by(15) {
            let motion = still(Quat::from_rotation_y(f32::from(degrees).to_radians()) * Vec3::X * 9.0);
            let pull = |yard: f32| sail.push(Trim { set: 1.0, yard }, &motion, 0.0).force.dot(motion.ahead());
            let mut c = Controls { sails: vec![Trim { set: 1.0, yard: 0.0 }], wheel: 0.0, anchor: 0.0 };
            ship.trim_alone(&mut c, &motion, 60.0);
            let most = (-20_i16..=20).map(|i| pull(f32::from(i) / 20.0)).fold(f32::MIN, f32::max);
            let picked = pull(c.sails[0].yard);
            assert!(picked >= most - 0.01 * most.abs().max(100.0), "wind at {degrees}: {picked} N, by hand {most} N");
        }
    }

    #[test]
    fn go_raises_the_anchor_and_sets_sail_and_stop_rolls_it_up_before_the_anchor_drops() {
        let ship = ship();
        let mut c = Controls::moored(&ship);
        ship.steer_alone(&mut c, 1.0, 0.5, 60.0);
        assert_eq!(c, Controls { sails: vec![Trim { set: 1.0, yard: 0.0 }], wheel: 0.5, anchor: 0.0 });
        ship.steer_alone(&mut c, 0.0, 0.0, 60.0);
        assert_eq!((c.sails[0].set, c.wheel, c.anchor), (1.0, 0.0, 0.0), "it sails on straight");
        ship.steer_alone(&mut c, -1.0, 0.0, 0.5 * UNSEEN_S);
        assert!(c.sails[0].set > 0.4 && c.anchor == 0.0, "slower: {c:?}");
        for _ in 0..600 {
            ship.steer_alone(&mut c, -1.0, f32::NAN, 1.0 / 60.0);
        }
        assert_eq!(c, Controls::moored(&ship));
    }
}
