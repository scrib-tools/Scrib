//! The numbers of `net.*`. Nobody has tuned them against a real line yet.

use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

macro_rules! float {
    ($name:literal = $value:literal, $min:literal..$max:literal, $unit:expr, $help:literal) => {
        def!(float $name = $value).range($min, $max).unit($unit).help($help).source(Source::Guess).scope(Scope::Dev).net(Net::Presentation).lifetime(Lifetime::Live)
    };
}

macro_rules! ticks {
    ($name:literal = $value:literal, $min:literal..$max:literal, $help:literal) => {
        def!(count $name = $value).range($min, $max).help($help).source(Source::Guess).scope(Scope::Dev).net(Net::Presentation).lifetime(Lifetime::Live)
    };
}

pub const SEND_HZ: Def<f32> = float!("net.send.poses_hz" = 30.0, 5.0..60.0, Unit::None, "How often a second the host tells everybody where the people are");
pub const REPEATS: Def<u32> = ticks!("net.send.command_repeats" = 8, 1..30, "How many of its last commands a guest sends each time, so that a lost packet loses none");
pub const DELAY_MS: Def<f32> = float!("net.view.delay_ms" = 100.0, 0.0..500.0, Unit::None, "How far in the past other people are drawn, ms: longer is smoother on a bad line");
pub const RUN_ON_MS: Def<f32> = float!("net.view.run_on_ms" = 150.0, 0.0..1000.0, Unit::None, "How long somebody drawn goes on as before when nothing is heard, ms");
pub const SNAP_M: Def<f32> = float!("net.view.snap_m" = 3.0, 0.5..50.0, Unit::Meters, "A place this much further away than the speed explains is a jump, not a way to walk");
pub const SPEED_UP: Def<f32> = float!("net.view.speed_up" = 0.05, 0.0..0.5, Unit::None, "How much faster or slower time may run for what is drawn of others, to keep the delay (0.05 is 5 %)");
pub const SETTLE_MS: Def<f32> = float!("net.view.settle_ms" = 80.0, 0.0..1000.0, Unit::None, "Half-life of the error of a body drawn too far on, ms");
pub const RESERVE: Def<u32> = ticks!("net.host.reserve_ticks" = 3, 0..30, "How many commands of a guest wait at the host before the first is taken: more hides a rougher line, and answers later");
pub const SHORTEN: Def<u32> = ticks!("net.host.shorten_ticks" = 30, 2..600, "How long that queue has to stay longer than the reserve before the host shortens it");
pub const TOLERANCE_M: Def<f32> = float!("net.own.tolerance_m" = 0.1, 0.0..5.0, Unit::Meters, "How far one's own body may be from where the host has it before it is put right");
pub const PATIENCE_MS: Def<f32> = float!("net.own.patience_ms" = 150.0, 0.0..2000.0, Unit::None, "How long it has to be that far, ms: a late packet puts itself right before that");

pub const NEAR_ASK_S: Def<f32> = float!("net.near.ask_s" = 1.0, 0.2..10.0, Unit::Seconds, "How often who looks for open games near by asks for them");
pub const NEAR_FORGET_S: Def<f32> = float!("net.near.forget_s" = 3.5, 0.5..60.0, Unit::Seconds, "An open game near by that says nothing for this long is off the list: longer than a few questions, or it flickers");

pub const SILENCE_S: Def<u32> = def!(count "net.line.silence_s" = 5)
    .range(2, 60)
    .unit(Unit::Seconds)
    .help("How long nothing may be heard over the line before the other side is taken for gone, or not there. Counts from the next time somebody joins")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Every tunable of the session, for a game's catalog and its registration.
pub const TUNABLES: &[&dyn AnyDef] = &[&SEND_HZ, &REPEATS, &DELAY_MS, &RUN_ON_MS, &SNAP_M, &SPEED_UP, &SETTLE_MS, &RESERVE, &SHORTEN, &TOLERANCE_M, &PATIENCE_MS, &SILENCE_S, &NEAR_ASK_S, &NEAR_FORGET_S];

/// The live values, in seconds and meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub poses_hz: f32,
    pub command_repeats: u32,
    pub delay: f32,
    pub run_on: f32,
    pub snap: f32,
    pub speed_up: f32,
    pub settle: f32,
    pub reserve: u32,
    pub shorten: u32,
    pub tolerance: f32,
    pub patience: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self::read(Def::default_value, Def::default_value)
    }
}

impl Settings {
    /// The values as `float` and `count` say them (a store's, say).
    pub fn read(float: impl Fn(&Def<f32>) -> f32, count: impl Fn(&Def<u32>) -> u32) -> Self {
        let ms = |def: &Def<f32>| float(def) / 1000.0;
        Self {
            poses_hz: float(&SEND_HZ),
            command_repeats: count(&REPEATS),
            delay: ms(&DELAY_MS),
            run_on: ms(&RUN_ON_MS),
            snap: float(&SNAP_M),
            speed_up: float(&SPEED_UP),
            settle: ms(&SETTLE_MS),
            reserve: count(&RESERVE),
            shorten: count(&SHORTEN),
            tolerance: float(&TOLERANCE_M),
            patience: ms(&PATIENCE_MS),
        }
    }
}
