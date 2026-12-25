//! Where a ship's controls are worked by hand (`docs/specs/ships.md` "Crew"): a place on deck, and what a push of the stick there
//! does to [`Controls`]. Pure numbers: who stands there is the host's.

use serde::{Deserialize, Serialize};

use crate::{Controls, Part, ShipDef};

/// A place on deck to work the ship from. One more is one more of these in the ship's file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Station {
    /// What the player reads: a key of the texts, or the words themselves. Unique on the ship.
    pub name: String,
    /// The thing itself, solid like the hull's own parts.
    pub place: Part,
    /// The record that says how it is used (`sf.interact.def`).
    pub interact: String,
    pub works: Vec<Work>,
}

/// One control a station moves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Work {
    pub what: Control,
    pub by: Push,
    /// How far a full push moves it in a second; under 0 the other way round.
    pub per_s: f32,
}

/// One number of [`Controls`]; a sail by its place in the ship's `sails`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    Wheel,
    Anchor,
    /// How far a sail is let down.
    Set(usize),
    /// How its yard is turned.
    Yard(usize),
}

/// Which way of the stick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Push {
    /// Away from the one who pushes.
    Ahead,
    /// To their right.
    Right,
}

impl Station {
    /// `ahead` and `right`: how the stick is pushed, -1 to 1 each, for `dt` seconds.
    pub fn work(&self, controls: &mut Controls, ahead: f32, right: f32, dt: f32) {
        for work in &self.works {
            let push = match work.by {
                Push::Ahead => ahead,
                Push::Right => right,
            };
            let by = push * work.per_s * dt;
            if by == 0.0 || !by.is_finite() {
                continue;
            }
            let (value, least) = match work.what {
                Control::Wheel => (Some(&mut controls.wheel), -1.0),
                Control::Anchor => (Some(&mut controls.anchor), 0.0),
                Control::Set(i) => (controls.sails.get_mut(i).map(|s| &mut s.set), 0.0),
                Control::Yard(i) => (controls.sails.get_mut(i).map(|s| &mut s.yard), -1.0),
            };
            if let Some(value) = value {
                *value = (*value + by).clamp(least, 1.0);
            }
        }
    }
}

impl ShipDef {
    pub(crate) fn stations_problem(&self) -> Option<&'static str> {
        let there = |what| match what {
            Control::Wheel => self.rudder.is_some(),
            Control::Anchor => self.anchor.is_some(),
            Control::Set(i) | Control::Yard(i) => i < self.sails.len(),
        };
        for (i, s) in self.stations.iter().enumerate() {
            if s.name.trim().is_empty() || self.stations[..i].iter().any(|o| o.name == s.name) {
                return Some("stations: each needs a name of its own");
            }
            if !s.place.sound() {
                return Some("stations: every size must be > 0");
            }
            if !s.works.iter().all(|w| w.per_s.is_finite() && there(w.what)) {
                return Some("stations: works a sail, rudder or anchor the ship does not have");
            }
        }
        None
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // the ends of a range are exact
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::{Trim, tests::raft};

    fn station(works: &[(Control, Push, f32)]) -> Station {
        let place = Part { size: Vec3::ONE, at: Vec3::Y };
        Station { name: "post".into(), place, interact: "test/post".into(), works: works.iter().map(|&(what, by, per_s)| Work { what, by, per_s }).collect() }
    }

    #[test]
    fn a_push_moves_its_own_control_at_its_pace_and_stops_at_the_ends() {
        let both = station(&[(Control::Set(1), Push::Ahead, 0.5), (Control::Wheel, Push::Right, 1.0), (Control::Anchor, Push::Ahead, -0.25)]);
        let mut c = Controls { sails: vec![Trim::default(); 2], wheel: 0.0, anchor: 1.0 };
        both.work(&mut c, 1.0, 0.0, 1.0);
        assert_eq!(c, Controls { sails: vec![Trim::default(), Trim { set: 0.5, yard: 0.0 }], wheel: 0.0, anchor: 0.75 });
        both.work(&mut c, 0.0, -0.5, 1.0);
        assert_eq!((c.wheel, c.sails[1].set), (-0.5, 0.5));
        both.work(&mut c, 1.0, -1.0, 60.0);
        assert_eq!((c.wheel, c.sails[1].set, c.anchor), (-1.0, 1.0, 0.0));
        both.work(&mut c, f32::NAN, 0.0, 1.0);
        assert_eq!((c.sails[1].set, c.anchor), (1.0, 0.0));
    }

    #[test]
    fn a_station_for_what_the_ship_lacks_is_named() {
        let ship = |stations| ShipDef { stations, ..raft() }.problem();
        assert_eq!(ship(vec![station(&[])]), None);
        assert!(ship(vec![station(&[(Control::Wheel, Push::Right, 1.0)])]).is_some());
        assert!(ship(vec![station(&[(Control::Set(0), Push::Ahead, 1.0)])]).is_some());
        assert!(ship(vec![station(&[]), station(&[])]).is_some());
    }
}
