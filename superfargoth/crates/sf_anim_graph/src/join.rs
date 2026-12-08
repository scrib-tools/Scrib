//! How one animation joins the next (animation.md "Runtime": Inertialization, "Joins").
//!
//! A join's time is data by its kind: a graph names its kinds in [`GraphAsset::joins`](crate::asset::GraphAsset::joins) and
//! its transitions refer to them; the kinds every game has ([`GAIT`], [`STAND`], [`AIR`]) are live tunables too.
//!
//! A join that *settles* takes the time its distance needs. Inertialization covers the distance `d` between the two poses
//! along a minimum-jerk curve, whose top speed is `1.875 d / t`: a fixed time makes the body jump the further the poses are
//! apart (BG-257: 8-12 cm in 0.15 s, over 80 cm/s from a body at rest to one at rest). Blend lengths from the distance
//! between the poses are Wang and Bodenheimer's (2004, 2008; as reported by arXiv 2609.37167 section 2.1: too short a blend
//! gives "abrupt changes in velocity"). Only where nobody waits for the next animation: both ends stand, and the host says
//! the character settles ([`UpdateInputs::settles`](crate::UpdateInputs::settles)); a player's body answers the input instead.
//!
//! A body that still moves as it is cut short carries on along the curve for as long as the blend lasts: `1.875 d / t` is the
//! speed from rest. So a join takes at most `d / u` seconds, `u` the fastest a joint moves other than toward its new pose: at
//! that length the furthest joint goes a tenth of the distance too far, none further than a fifth of it.

use serde::{Deserialize, Serialize};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

/// Between gaits, and into and out of them.
pub const GAIT: &str = "gait";
/// From an animation that ends standing to the standing idle.
pub const STAND: &str = "stand";
/// Into a jump or a fall.
pub const AIR: &str = "air";

/// Top speed over mean speed of a minimum-jerk move: the decay of an offset at rest.
const PEAK: f32 = 1.875;

/// `anim.join.gait_s`: [`GAIT`]'s time.
pub const JOIN_GAIT_S: Def<f32> = def!(float "anim.join.gait_s" = 0.15)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Blend time between gaits, and into and out of them. Short keeps the body with a responsive mover; under about 0.12 s a start from idle to run pops at the feet")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.join.stand_s`: [`STAND`]'s time.
pub const JOIN_STAND_S: Def<f32> = def!(float "anim.join.stand_s" = 0.15)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Blend time from an animation that ends standing (a turn in place) to the idle; the shortest one for a character that settles")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.join.air_s`: [`AIR`]'s time.
pub const JOIN_AIR_S: Def<f32> = def!(float "anim.join.air_s" = 0.2)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Blend time into a jump or a fall")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.join.settle_mps`: [`JoinTuning::speed`].
pub const JOIN_SETTLE_MPS: Def<f32> = def!(float "anim.join.settle_mps" = 0.3)
    .range(0.0, 5.0)
    .help("Fastest a joint moves (m/s) to join one standing animation to the next: the further apart the poses, the longer the blend (0: the blend's own time)")
    .source(Source::Measured("mw_walkers_bevy measure_turn_joins 2026-12-08: the turn clips' own hands move at 21-65 cm/s in their last 0.2 s"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.join.settle_max_s`: [`JoinTuning::max`].
pub const JOIN_SETTLE_MAX_S: Def<f32> = def!(float "anim.join.settle_max_s" = 0.8)
    .range(0.0, 3.0)
    .unit(Unit::Seconds)
    .help("Longest blend anim.join.settle_mps asks for")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The joins' live tunables (`anim.join.*`).
pub const JOIN_TUNABLES: &[&dyn AnyDef] = &[&JOIN_GAIT_S, &JOIN_STAND_S, &JOIN_AIR_S, &JOIN_SETTLE_MPS, &JOIN_SETTLE_MAX_S];

/// A kind of join in a graph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JoinSpec {
    /// Inertialization time, seconds.
    pub time: f32,
    /// It takes longer when the poses are far apart (module docs).
    #[serde(default)]
    pub settle: bool,
}

impl JoinSpec {
    /// A join of `time` seconds whatever the distance.
    pub fn exact(time: f32) -> Self {
        Self { time, settle: false }
    }

    /// A join of `time` seconds, or as long as the distance needs when `settle`.
    pub fn new(time: f32, settle: bool) -> Self {
        Self { time, settle }
    }

    /// Both asked for in one update: the shorter time, and one that must be on time keeps it.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        Self { time: self.time.min(other.time), settle: self.settle && other.settle }
    }
}

/// The kind of join every game has under `name`, for a graph that does not define it: at its tunable's default, and only
/// [`STAND`] settles.
#[must_use]
pub fn default_join(name: &str) -> Option<JoinSpec> {
    Some(match name {
        GAIT => JoinSpec::exact(JOIN_GAIT_S.default_value()),
        STAND => JoinSpec::new(JOIN_STAND_S.default_value(), true),
        AIR => JoinSpec::exact(JOIN_AIR_S.default_value()),
        _ => return None,
    })
}

/// Seconds, on time.
impl From<f32> for JoinSpec {
    fn from(time: f32) -> Self {
        Self::exact(time)
    }
}

/// [`JOIN_TUNABLES`] as set now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JoinTuning {
    /// Over every graph's own time of that kind; `None`: the graph's.
    pub gait: Option<f32>,
    pub stand: Option<f32>,
    pub air: Option<f32>,
    /// Fastest joint of a join that settles, meters per second (0: none settles).
    pub speed: f32,
    /// Longest join that settles, seconds.
    pub max: f32,
}

impl Default for JoinTuning {
    fn default() -> Self {
        Self { gait: None, stand: None, air: None, speed: JOIN_SETTLE_MPS.default_value(), max: JOIN_SETTLE_MAX_S.default_value() }
    }
}

impl JoinTuning {
    /// The graph's join `spec` of kind `name` with the tunables over it.
    #[must_use]
    pub fn tuned(&self, name: &str, spec: JoinSpec) -> JoinSpec {
        let time = match name {
            GAIT => self.gait,
            STAND => self.stand,
            AIR => self.air,
            _ => None,
        };
        JoinSpec { time: time.unwrap_or(spec.time), ..spec }
    }

    /// The time of a join that settles, asked to take `time`, between poses `distance` meters apart at their furthest joint,
    /// whose fastest joint moves at `away` m/s other than toward its new pose (module docs).
    #[must_use]
    pub fn settle(&self, time: f32, distance: f32, away: f32) -> f32 {
        if self.speed <= 0.0 {
            return time;
        }
        let carried = if away > 0.0 { distance / away } else { f32::INFINITY };
        (PEAK * distance / self.speed).min(self.max).min(carried).max(time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_join_settles_at_its_speed_within_its_limits() {
        let t = JoinTuning { speed: 0.5, max: 0.8, ..JoinTuning::default() };
        let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
        assert!(near(t.settle(0.15, 0.01, 0.0), 0.15), "near poses keep the time asked for");
        assert!(near(t.settle(0.15, 0.1, 0.0), 0.375));
        assert!(near(t.settle(0.15, 1.0, 0.0), 0.8));
        assert!(near(t.settle(1.0, 1.0, 0.0), 1.0), "never shorter than asked for");
        assert!(near(JoinTuning { speed: 0.0, ..t }.settle(0.15, 1.0, 0.0), 0.15), "off");
        assert!(near(t.settle(0.15, 0.4, 1.0), 0.4), "a hand that moves away is not carried on for longer than it needs back");
        assert!(near(t.settle(0.15, 0.4, 10.0), 0.15), "nor held to less than the time asked for");
    }

    #[test]
    fn one_join_that_must_be_on_time_keeps_it() {
        let settle = JoinSpec { time: 0.3, settle: true };
        assert_eq!(settle.and(JoinSpec::exact(0.1)), JoinSpec::exact(0.1));
        assert_eq!(settle.and(JoinSpec { time: 0.2, settle: true }), JoinSpec { time: 0.2, settle: true });
    }

    #[test]
    fn tunables_go_over_the_kinds_every_game_has() {
        let t = JoinTuning { gait: Some(0.4), ..JoinTuning::default() };
        let spec = JoinSpec { time: 0.15, settle: true };
        assert_eq!(t.tuned(GAIT, spec), JoinSpec { time: 0.4, settle: true });
        assert_eq!(t.tuned(STAND, spec), spec);
        assert_eq!(t.tuned("a game's own", spec), spec);
    }
}
