//! What the host binds: the mounts' tunables.

use sf_tunables::{AnyDef, Cost, Def, Effect, FeatureSwitch, Group, Source, Unit, def};

macro_rules! knob {
    ($(#[$doc:meta])* $name:ident, $id:literal = $default:literal, $lo:literal..$hi:literal, $unit:ident, $help:literal) => {
        $(#[$doc])*
        pub const $name: Def<f32> = def!(float $id = $default).range($lo, $hi).unit(Unit::$unit).help($help).source(Source::Guess).group(Group::Characters);
    };
}

/// `mounts.enabled`.
pub const MOUNTS_ENABLED: Def<bool> = def!(bool "mounts.enabled" = false)
    .help("Animals one can ride (off until the owner passed their look and their feel)")
    .source(Source::Guess)
    .group(Group::Characters);
knob!(/// Onto its back, or down.
    MOUNTS_CLIMB_S, "mounts.climb_s" = 0.6, 0.0..3.0, Seconds, "Mounts: how long the rider takes onto its back, and down again; a kind's own `climb` multiplies it");
knob!(/// Where a rider's hips are.
    MOUNTS_HIPS, "mounts.hips" = 0.5, 0.2..0.8, Ratio, "Mounts: a rider's hips, as a share of its height; they rest on the saddle");
knob!(/// Into and out of the sitting pose.
    MOUNTS_SIT_BLEND_S, "mounts.sit_blend_s" = 0.35, 0.0..2.0, Seconds, "Mounts: how long a rider takes to sit down in the saddle, and to stand up from it");
knob!(/// On the reins.
    MOUNTS_HANDS_APART_M, "mounts.hands_apart_m" = 0.16, 0.0..0.8, Meters, "Mounts: how far apart a rider's hands hold the reins");
knob!(/// The stand-in's legs.
    MOUNTS_STRIDE, "mounts.stride" = 1.1, 0.2..4.0, Ratio, "Mounts, plain stand-in: one round of its legs, in heights of the animal");
knob!(/// The stand-in's legs.
    MOUNTS_SWING_DEG, "mounts.swing_deg" = 28.0, 0.0..60.0, Degrees, "Mounts, plain stand-in: how far its legs swing at its fastest gait");

knob!(/// How far a whistle carries.
    MOUNTS_CALL_M, "mounts.call_m" = 150.0, 5.0..2000.0, Meters, "Mounts: how far away the last ridden one still hears its rider's whistle");
knob!(/// One that gets no further.
    MOUNTS_GIVE_UP_S, "mounts.give_up_s" = 4.0, 0.5..60.0, Seconds, "Mounts: a called one that gets no further for this long stops trying");
knob!(/// The whistle on a button that does something else at a tap.
    MOUNTS_WHISTLE_HOLD_S, "mounts.whistle_hold_s" = 0.35, 0.1..1.5, Seconds, "Mounts: a button shared with the whistle whistles when it is held this long");

pub const TUNABLES: &[&dyn AnyDef] = &[&MOUNTS_ENABLED, &MOUNTS_CLIMB_S, &MOUNTS_HIPS, &MOUNTS_SIT_BLEND_S, &MOUNTS_HANDS_APART_M, &MOUNTS_STRIDE, &MOUNTS_SWING_DEG, &MOUNTS_CALL_M, &MOUNTS_GIVE_UP_S, &MOUNTS_WHISTLE_HOLD_S];

/// The switch, for the panel.
// spec: superfargoth/docs/specs/mounts.md
pub const MOUNTS: FeatureSwitch =
    FeatureSwitch::new(&MOUNTS_ENABLED).label("Mounts").effect(Effect::Skips).cost(&[Cost::Cpu("sf_mount_bevy::step"), Cost::Cpu("sf_mount_bevy::stand_in::draw")]).at(file!(), line!());
