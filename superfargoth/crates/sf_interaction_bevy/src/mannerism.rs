//! The numbers of the everyday gestures (`sf_interaction::mannerism`, interaction-activities.md "Mannerisms"):
//! `interact.mannerism.*`, bound to [`MannerismSettings`]. The records are in [`crate::ObjectUseData::mannerisms`]; the host
//! that has the bodies plays them.

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_interaction::mannerism::Habits;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

const fn guess(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const GAP_MIN_S: Def<f32> = guess(def!(float "interact.mannerism.gap_min_s" = 6.0)
    .range(0.0, 600.0)
    .unit(Unit::Seconds)
    .help("Shortest pause between two everyday gestures of one NPC that stands about"));
pub const GAP_MAX_S: Def<f32> = guess(def!(float "interact.mannerism.gap_max_s" = 25.0)
    .range(0.0, 600.0)
    .unit(Unit::Seconds)
    .help("Longest pause between two everyday gestures of one NPC that stands about"));
pub const MOMENT_SHARE: Def<f32> = guess(def!(float "interact.mannerism.moment_share" = 0.6)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Share of the moments (somebody noticed, work done) an NPC answers with a gesture"));
pub const MOMENT_DELAY_S: Def<f32> = guess(def!(float "interact.mannerism.moment_delay_s" = 1.5)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("Longest an NPC takes to answer such a moment"));
pub const TASTE: Def<f32> = guess(def!(float "interact.mannerism.taste" = 0.8)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("How much an NPC's own liking for each gesture strays from the gesture's weight (0: all NPCs alike)"));
pub const PACE: Def<f32> = guess(def!(float "interact.mannerism.pace" = 0.12)
    .range(0.0, 0.5)
    .unit(Unit::Ratio)
    .help("How much an NPC's own playing speed strays from the gesture's clip (0: all NPCs alike)"));
pub const CHECK_S: Def<f32> = guess(def!(float "interact.mannerism.check_s" = 0.5)
    .range(0.05, 5.0)
    .unit(Unit::Seconds)
    .help("How often an NPC that stands about checks whether it is time for a gesture"));
pub const SEEN_M: Def<f32> = guess(def!(float "interact.mannerism.seen_m" = 45.0)
    .range(5.0, 300.0)
    .unit(Unit::Meters)
    .help("NPCs farther than this from every viewer make no everyday gestures"));
pub const APART_S: Def<f32> = guess(def!(float "interact.mannerism.apart_s" = 4.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("A gesture somebody near started less than this long ago is not made too"));
pub const APART_M: Def<f32> = guess(def!(float "interact.mannerism.apart_m" = 12.0)
    .range(0.0, 100.0)
    .unit(Unit::Meters)
    .help("How near that somebody is"));
pub const WEATHER_ON: Def<f32> = guess(def!(float "interact.mannerism.weather_on" = 0.15)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("From this strength on rain, snow or ash counts as falling"));
pub const ROOF_M: Def<f32> = guess(def!(float "interact.mannerism.roof_m" = 6.0)
    .range(2.0, 30.0)
    .unit(Unit::Meters)
    .help("Geometry this high over the feet or lower counts as a roof"));
pub const WORK_S: Def<f32> = guess(def!(float "interact.mannerism.work_s" = 8.0)
    .range(0.0, 600.0)
    .unit(Unit::Seconds)
    .help("An occupation (a seat, an errand, a lamp round, an activity) of at least this long is work one can stretch after"));
pub const GLANCE_AGAIN_S: Def<f32> = guess(def!(float "interact.mannerism.glance_again_s" = 90.0)
    .range(0.0, 3600.0)
    .unit(Unit::Seconds)
    .help("An NPC that noticed the player acknowledges them again only after this long"));
pub const TURN_S: Def<f32> = guess(def!(float "interact.mannerism.turn_s" = 3.0)
    .range(0.2, 10.0)
    .unit(Unit::Seconds)
    .help("An NPC that cannot turn to its fire or its acquaintance within this long gives the gesture up"));
pub const TURN_DEG: Def<f32> = guess(def!(float "interact.mannerism.turn_deg" = 15.0)
    .range(1.0, 90.0)
    .unit(Unit::Degrees)
    .help("Facing it to within this angle is turned to it"));
pub const BLEND_S: Def<f32> = guess(def!(float "interact.mannerism.blend_s" = 0.3)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Blend into an everyday gesture and out of it, also when something more important cuts it; the shortest one where the gesture's record lets it settle (anim.join.settle_mps)"));

/// The `interact.mannerism.*` tunables.
pub const MANNERISM_TUNABLES: &[&dyn AnyDef] = &[
    &GAP_MIN_S, &GAP_MAX_S, &MOMENT_SHARE, &MOMENT_DELAY_S, &TASTE, &PACE, &CHECK_S, &SEEN_M, &APART_S, &APART_M, &WEATHER_ON, &ROOF_M,
    &WORK_S, &GLANCE_AGAIN_S, &TURN_S, &TURN_DEG, &BLEND_S,
];

/// [`MANNERISM_TUNABLES`] from the store; each field is the one of its name.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct MannerismSettings {
    pub habits: Habits,
    pub check_s: f32,
    pub seen_m: f32,
    pub apart_s: f32,
    pub apart_m: f32,
    pub weather_on: f32,
    pub roof_m: f32,
    pub work_s: f32,
    pub glance_again_s: f32,
    pub turn_s: f32,
    pub turn_deg: f32,
    pub blend_s: f32,
}

impl Default for MannerismSettings {
    fn default() -> Self {
        Self {
            habits: Habits {
                gap_s: [GAP_MIN_S.default_value(), GAP_MAX_S.default_value()],
                moment_share: MOMENT_SHARE.default_value(),
                moment_delay_s: MOMENT_DELAY_S.default_value(),
                taste: TASTE.default_value(),
                pace: PACE.default_value(),
            },
            check_s: CHECK_S.default_value(),
            seen_m: SEEN_M.default_value(),
            apart_s: APART_S.default_value(),
            apart_m: APART_M.default_value(),
            weather_on: WEATHER_ON.default_value(),
            roof_m: ROOF_M.default_value(),
            work_s: WORK_S.default_value(),
            glance_again_s: GLANCE_AGAIN_S.default_value(),
            turn_s: TURN_S.default_value(),
            turn_deg: TURN_DEG.default_value(),
            blend_s: BLEND_S.default_value(),
        }
    }
}

/// Registers and binds the tunables; a host calls it, whether or not the shell is there.
pub fn add_tunables(app: &mut App) {
    app.init_resource::<MannerismSettings>();
    let mut bind = |def: &'static Def<f32>, set: fn(&mut MannerismSettings, f32)| {
        let _ = app.add_tunable(def).bind_resource(set);
    };
    bind(&GAP_MIN_S, |s, v| s.habits.gap_s[0] = v);
    bind(&GAP_MAX_S, |s, v| s.habits.gap_s[1] = v);
    bind(&MOMENT_SHARE, |s, v| s.habits.moment_share = v);
    bind(&MOMENT_DELAY_S, |s, v| s.habits.moment_delay_s = v);
    bind(&TASTE, |s, v| s.habits.taste = v);
    bind(&PACE, |s, v| s.habits.pace = v);
    bind(&CHECK_S, |s, v| s.check_s = v);
    bind(&SEEN_M, |s, v| s.seen_m = v);
    bind(&APART_S, |s, v| s.apart_s = v);
    bind(&APART_M, |s, v| s.apart_m = v);
    bind(&WEATHER_ON, |s, v| s.weather_on = v);
    bind(&ROOF_M, |s, v| s.roof_m = v);
    bind(&WORK_S, |s, v| s.work_s = v);
    bind(&GLANCE_AGAIN_S, |s, v| s.glance_again_s = v);
    bind(&TURN_S, |s, v| s.turn_s = v);
    bind(&TURN_DEG, |s, v| s.turn_deg = v);
    bind(&BLEND_S, |s, v| s.blend_s = v);
}
