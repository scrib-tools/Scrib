//! The tunables of a knockdown (features `controller` or `ragdoll`; knockdown.md): how long a body stays down and which way it gets up.
//! The rule is [`sf_ragdoll::rise`]; `crate::ragdoll` asks it.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use sf_ragdoll::rise::DownTime;
use sf_tunables::{AnyDef, Def, Net, Source, Unit, def};
use sf_tunables_bevy::Tunables;

// spec: superfargoth/docs/specs/knockdown.md
pub const ENABLED: Def<bool> = def!(bool "body.down.enabled" = false)
    .help("A knocked-down body stays down by how hard the blow was and gets up from the side it lies on; off: always the same way, as soon as it lies still")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const LEAST_S: Def<f32> = def!(float "body.down.least_s" = 0.4)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("Time down after the lightest fall, once the body lies still")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const PER_100NS_S: Def<f32> = def!(float "body.down.per_100ns_s" = 0.6)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("More time down for each 100 N s of the blow")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const MOST_S: Def<f32> = def!(float "body.down.most_s" = 3.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("The longest time down")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const VARIATION: Def<f32> = def!(float "body.down.variation" = 0.2)
    .range(0.0, 1.0)
    .help("Share by which one body's time down differs from the next, so a group doesn't rise as one")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const FIRST_MARGIN_DEG: Def<f32> = def!(float "body.down.first_margin_deg" = 20.0)
    .range(0.0, 180.0)
    .help("The plain way up is taken when it fits the body this much worse than the best one, in degrees")
    .source(Source::Guess);

/// This module's tunables (a game's catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &LEAST_S, &PER_100NS_S, &MOST_S, &VARIATION, &FIRST_MARGIN_DEG];

/// The tunables as the rule takes them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DownParams {
    pub time: DownTime,
    /// rad.
    pub first_margin: f32,
}

#[derive(SystemParam)]
pub struct DownRules<'w> {
    tunables: Option<Res<'w, Tunables>>,
}

impl DownRules<'_> {
    /// `None`: switched off.
    #[must_use]
    pub fn params(&self) -> Option<DownParams> {
        let t = self.tunables.as_deref()?;
        if !t.read(t.id_of(&ENABLED).ok()?) {
            return None;
        }
        let float = |d: &Def<f32>| t.id_of(d).map_or(d.default_value(), |id| t.read(id));
        let time = DownTime { least: float(&LEAST_S), per_100: float(&PER_100NS_S), most: float(&MOST_S), variation: float(&VARIATION) };
        Some(DownParams { time, first_margin: float(&FIRST_MARGIN_DEG).to_radians() })
    }
}
