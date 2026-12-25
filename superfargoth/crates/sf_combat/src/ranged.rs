//! The tunables of a shot's host (`sf_shots_bevy`): whether there are shots, where they leave from, how long a hit waits for its body, and
//! what stays where one ended ([`crate::stuck`], [`crate::lodge`]).

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// `combat.ranged.enabled`: weapons that shoot do, and what they shot may stay where it ends.
pub const ENABLED: Def<bool> = def!(bool "combat.ranged.enabled" = false)
    .help("Bows and crossbows shoot, throwing weapons are thrown; off: they are swung like any other")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const HEIGHT_FRAC: Def<f32> = def!(float "combat.ranged.height_frac" = 0.8)
    .range(0.3, 1.0)
    .unit(Unit::Ratio)
    .help("Where an arrow leaves its shooter: share of the body's height above the feet")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const PROMOTE_WAIT_S: Def<f32> = def!(float "combat.ranged.promote_wait_s" = 0.5)
    .range(0.05, 5.0)
    .unit(Unit::Seconds)
    .help("How long an arrow's hit waits for a peaceful body to become a fighter; after that it does nothing")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const GRAVITY_MULT: Def<f32> = def!(float "combat.ranged.gravity_mult" = 1.0)
    .range(0.0, 5.0)
    .unit(Unit::Ratio)
    .help("How much an arrow drops, times its projectile record's own gravity_scale (from the next shot on)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `combat.ranged.stick.enabled`: what a shot leaves where the world stops it (its projectile record's `impact`); needs [`ENABLED`] too.
// cost: none (what a shot leaves; shots themselves are off by default: combat.ranged.enabled carries the cost)
pub const STICK_ENABLED: Def<bool> = def!(bool "combat.ranged.stick.enabled" = true)
    .help("Arrows, bolts and thrown weapons that miss stay in what they hit and can be taken (needs combat.ranged.enabled); off: they are gone")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `combat.ranged.stick.bodies.enabled`: a shot a body took stays in it (its projectile record's `impact.body`) and part of them
/// can be got back; needs [`ENABLED`] too.
pub const STICK_BODIES: Def<bool> = def!(bool "combat.ranged.stick.bodies.enabled" = false)
    .help("Arrows, bolts and thrown weapons that hit somebody stay in the body, and a share of them can be taken from the dead (needs combat.ranged.enabled); off: they are gone")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `combat.ranged.stick.movers.enabled`: a shot that hits a placement which can move or go (a door, a crate) stays in it too and goes
/// along; needs [`STICK_ENABLED`] and [`ENABLED`] too.
pub const STICK_MOVERS: Def<bool> = def!(bool "combat.ranged.stick.movers.enabled" = false)
    .help("Arrows, bolts and thrown weapons stay in doors, crates and other things that move, go along with them, and fall when the thing is gone (needs combat.ranged.enabled and .stick.enabled); off: they fall off at once")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const STICK_MAX: Def<u32> = def!(count "combat.ranged.stick.max" = 64)
    .range(0, 256)
    .unit(Unit::Count)
    .help("Shots that lie in the world at once, in all places; the next one past it removes the first")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

pub const STICK_HANDOFF_S: Def<f32> = def!(float "combat.ranged.stick.handoff_s" = 2.0)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("How long the arrow that flew is still drawn where it stopped while the one that can be taken is not there yet; 0: it goes at once, and the other appears a moment later")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);
