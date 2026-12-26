//! What the host binds: the tunables of the music, the scripts' sounds, the impacts and the flights.

use sf_tunables::{AnyDef, Def, Net, Source, Unit, def};

/// `audio.music.battle`: the switch of the moods of a fight and of the player's death.
pub const MUSIC_BATTLE: Def<bool> = def!(bool "audio.music.battle" = false)
    .help("Music follows a fight and the player's death (off until the owner passed it: only the moods that always apply play)")
    .source(Source::Guess);

/// `audio.music.battle_hold_s`: [`crate::MusicMoods::battle_hold_s`].
pub const MUSIC_BATTLE_HOLD_S: Def<f32> = def!(float "audio.music.battle_hold_s" = 5.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("Battle music plays on this long after the last enemy stopped fighting the player")
    .source(Source::Guess);

/// `audio.music.crossfade_s`: [`crate::MusicPlayer::crossfade_s`].
pub const MUSIC_CROSSFADE_S: Def<f32> = def!(float "audio.music.crossfade_s" = 3.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("Length of the crossfade when the music changes its mood")
    .source(Source::Guess);

/// `audio.music.min_hold_s`: [`crate::MusicPlayer::min_hold_s`].
pub const MUSIC_MIN_HOLD_S: Def<f32> = def!(float "audio.music.min_hold_s" = 0.0)
    .range(0.0, 120.0)
    .unit(Unit::Seconds)
    .help("A mood's music plays at least this long before another mood's replaces it (0: at once)")
    .source(Source::Guess);

/// `audio.script.enabled`: the switch of the voice lines and tracks a script plays.
pub const SCRIPT_SOUND: Def<bool> = def!(bool "audio.script.enabled" = false)
    .help("Voice lines and music that a script plays are heard (off until the owner passed it: a line shows as text only)")
    .source(Source::Guess);

/// `audio.script.overtime_s`: how much longer than its file a line holds its script.
pub const SCRIPT_OVERTIME_S: Def<f32> = def!(float "audio.script.overtime_s" = 5.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("A script stops waiting for a voice line this long after its file should have ended (a lost sound device never ends one)")
    .source(Source::Guess);

/// `audio.script.line_max_s`: the same for a line whose file does not say how long it is.
pub const SCRIPT_LINE_MAX_S: Def<f32> = def!(float "audio.script.line_max_s" = 120.0)
    .range(1.0, 1800.0)
    .unit(Unit::Seconds)
    .help("A script stops waiting for a voice line of unknown length after this long")
    .source(Source::Guess);

/// `audio.impact.enabled`: the switch of the sounds of things that hit and slide.
pub const IMPACT_ENABLED: Def<bool> = def!(bool "audio.impact.enabled" = false)
    .help("Thrown, knocked and dropped things are heard when they hit something (off until the owner passed it)")
    .source(Source::Guess);

/// `audio.event.enabled`: the switch of the sounds of locks, traps, chests and raised skills.
// spec: superfargoth/docs/specs/event-sounds.md
pub const EVENT_ENABLED: Def<bool> = def!(bool "audio.event.enabled" = false)
    .help("A locked door, a lock picked or not, a trap, an opened chest and a raised skill are heard (off until the owner passed it)")
    .source(Source::Guess);

/// `audio.mouth.enabled`: the switch of the mouth that follows its voice.
// spec: superfargoth/docs/specs/voice-mouths.md
pub const MOUTH_ENABLED: Def<bool> = def!(bool "audio.mouth.enabled" = false)
    .help("A speaker's mouth opens with the loudness of the voice line (off until the owner passed it: the mouth stays shut)")
    .source(Source::Guess);

/// `audio.mouth.gain`: how far the mouth opens for a loudness.
pub const MOUTH_GAIN: Def<f32> = def!(float "audio.mouth.gain" = 1.0)
    .range(0.0, 3.0)
    .unit(Unit::Ratio)
    .help("How wide the mouth opens with the voice (1: fully open at the loudest moment of the line)")
    .source(Source::Guess);

/// `audio.step.enabled`: the switch of the ground, the landings, the strokes and the loudness of steps.
// spec: superfargoth/docs/specs/step-sounds.md
pub const STEP_ENABLED: Def<bool> = def!(bool "audio.step.enabled" = false)
    .help("Steps sound by the ground and the speed; landings and swimming are heard (off until the owner passed it: by the footwear alone)")
    .source(Source::Guess);

macro_rules! step {
    ($($name:ident: $id:literal = $default:literal, $min:literal..$max:literal, $unit:expr, $field:ident, $help:literal;)*) => {$(
        #[doc = concat!("`", $id, "`: [`crate::StepParams::", stringify!($field), "`].")]
        pub const $name: Def<f32> = def!(float $id = $default).range($min, $max).unit($unit).help($help).source(Source::Guess);
    )*};
}

step! {
    STEP_QUIET_MPS: "audio.step.quiet_mps" = 1.0, 0.0..10.0, Unit::None, quiet_mps, "At this speed and below, steps are at their quietest";
    STEP_LOUD_MPS: "audio.step.loud_mps" = 5.0, 0.1..20.0, Unit::None, loud_mps, "From this speed on, steps are at full volume";
    STEP_QUIET_VOLUME: "audio.step.quiet_volume" = 0.4, 0.0..1.0, Unit::Ratio, quiet_volume, "Volume of the quietest step and landing";
    STEP_LAND_MIN_MPS: "audio.step.land_min_mps" = 2.0, 0.1..20.0, Unit::None, land_min_mps, "A landing at a slower fall is silent";
    STEP_LAND_FULL_MPS: "audio.step.land_full_mps" = 9.0, 0.2..60.0, Unit::None, land_full_mps, "A landing at this fall speed is at full volume";
    STEP_RANGE_M: "audio.step.range_m" = 15.0, 1.0..100.0, Unit::Meters, range_m, "Steps and landings are heard this far from the listener";
    STEP_SNEAK_VOLUME: "audio.step.sneak_volume" = 0.0, 0.0..1.0, Unit::Ratio, sneak_volume, "Volume of a sneaking body's steps and landings; 0 silent (owner 2026-12-25)";
}

macro_rules! impact {
    ($($name:ident: $id:literal = $default:literal, $min:literal..$max:literal, $unit:expr, $field:ident, $help:literal;)*) => {$(
        #[doc = concat!("`", $id, "`: [`crate::ImpactParams::", stringify!($field), "`].")]
        pub const $name: Def<f32> = def!(float $id = $default).range($min, $max).unit($unit).help($help).source(Source::Guess);
    )*};
}
impact! {
    IMPACT_MIN_SPEED: "audio.impact.min_speed_mps" = 0.5, 0.0..10.0, Unit::None, min_speed,
        "A hit that changes a thing's speed by less than this (m/s) makes no sound";
    IMPACT_FULL_SPEED: "audio.impact.full_speed_mps" = 6.0, 0.1..50.0, Unit::None, full_speed,
        "A hit is at its full volume from this speed (m/s)";
    IMPACT_MIN_VOLUME: "audio.impact.min_volume" = 0.15, 0.0..1.0, Unit::Ratio, min_volume,
        "Volume of the softest hit that is heard, as a share of the full one";
    IMPACT_COOLDOWN_S: "audio.impact.cooldown_s" = 0.1, 0.0..2.0, Unit::Seconds, cooldown_s,
        "One thing makes at most one hit sound in this time, unless it is hit much harder";
    IMPACT_OVERRIDE_RATIO: "audio.impact.override_ratio" = 2.0, 1.0..20.0, Unit::Ratio, override_ratio,
        "So many times harder than its last hit, a thing sounds again at once";
    IMPACT_BLOW_NS: "audio.impact.blow_ns" = 10.0, 0.0..200.0, Unit::None, blow_ns,
        "How hard a weapon's blow on an object counts (N·s): which of its material's sounds it reaches";
    IMPACT_BLOW_VOLUME: "audio.impact.blow_volume" = 1.0, 0.0..1.0, Unit::Ratio, blow_volume,
        "How loud a weapon's blow on an object is, times the sound's own volume";
    IMPACT_SLIDE_MIN: "audio.impact.slide_min_mps" = 0.4, 0.0..10.0, Unit::None, slide_min,
        "A thing that slides is heard from this speed (m/s)";
    IMPACT_SLIDE_FULL: "audio.impact.slide_full_mps" = 3.0, 0.1..50.0, Unit::None, slide_full,
        "A slide is at its full volume from this speed (m/s)";
    IMPACT_SLIDE_MIN_LEVEL: "audio.impact.slide_min_level" = 0.3, 0.0..1.0, Unit::Ratio, slide_min_level,
        "Volume of the slowest slide that is heard, as a share of the full one";
    IMPACT_SLIDE_HOLD_S: "audio.impact.slide_hold_s" = 0.12, 0.0..2.0, Unit::Seconds, slide_hold_s,
        "A slide's sound stays this long after the thing last slid";
    IMPACT_SLIDE_FADE_S: "audio.impact.slide_fade_s" = 0.1, 0.0..2.0, Unit::Seconds, slide_fade_s,
        "Time a slide's sound takes to fade in and out";
}

/// `audio.impact.max_per_tick`: [`crate::ImpactParams::max_per_tick`].
pub const IMPACT_MAX_PER_TICK: Def<i64> = def!(int "audio.impact.max_per_tick" = 8)
    .range(1, 64)
    .unit(Unit::Count)
    .help("Hit sounds that start in one frame at most, the loudest first")
    .source(Source::Guess);

/// `audio.flight.max_loops`: how many projectiles are heard flying at once.
pub const FLIGHT_MAX_LOOPS: Def<u32> = def!(count "audio.flight.max_loops" = 12)
    .range(0, 64)
    .unit(Unit::Count)
    .help("Projectiles heard as they fly, at most: those nearest to the listener (0: none)")
    .net(Net::Presentation)
    .source(Source::Guess);

/// This crate's tunables, for the plugin and the game's catalog.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &MUSIC_BATTLE,
    &MUSIC_BATTLE_HOLD_S,
    &MUSIC_CROSSFADE_S,
    &MUSIC_MIN_HOLD_S,
    &SCRIPT_SOUND,
    &SCRIPT_OVERTIME_S,
    &SCRIPT_LINE_MAX_S,
    &EVENT_ENABLED,
    &MOUTH_ENABLED,
    &MOUTH_GAIN,
    &IMPACT_ENABLED,
    &IMPACT_MIN_SPEED,
    &IMPACT_FULL_SPEED,
    &IMPACT_MIN_VOLUME,
    &IMPACT_COOLDOWN_S,
    &IMPACT_OVERRIDE_RATIO,
    &IMPACT_MAX_PER_TICK,
    &IMPACT_BLOW_NS,
    &IMPACT_BLOW_VOLUME,
    &IMPACT_SLIDE_MIN,
    &IMPACT_SLIDE_FULL,
    &IMPACT_SLIDE_MIN_LEVEL,
    &IMPACT_SLIDE_HOLD_S,
    &IMPACT_SLIDE_FADE_S,
    &FLIGHT_MAX_LOOPS,
    &STEP_ENABLED,
    &STEP_QUIET_MPS,
    &STEP_LOUD_MPS,
    &STEP_QUIET_VOLUME,
    &STEP_LAND_MIN_MPS,
    &STEP_LAND_FULL_MPS,
    &STEP_RANGE_M,
    &STEP_SNEAK_VOLUME,
];
