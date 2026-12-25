//! The sample's tunables: declared here, given their values by `base/assets/records/tunables.ron`, live in [`Feel`].

use bevy::prelude::*;
use sf_action::CharacterParams;
use sf_controller::MoverParams;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

macro_rules! tunable {
    ($name:literal = $value:literal, $min:literal..$max:literal, $unit:expr, $net:expr, $help:literal) => {
        def!(float $name = $value).range($min, $max).unit($unit).help($help).source(Source::Guess).scope(Scope::Dev).net($net).lifetime(Lifetime::Live)
    };
}

pub const HEIGHT: Def<f32> = tunable!("sample.body.height_m" = 1.8, 0.7..4.0, Unit::Meters, Net::Gameplay, "The character's height");
pub const RADIUS: Def<f32> = tunable!("sample.body.radius_m" = 0.3, 0.1..1.0, Unit::Meters, Net::Gameplay, "The character's radius");
pub const WALK: Def<f32> = tunable!("sample.move.walk_mps" = 1.6, 0.1..20.0, Unit::None, Net::Gameplay, "Walking speed, m/s");
pub const RUN: Def<f32> = tunable!("sample.move.run_mps" = 4.5, 0.1..30.0, Unit::None, Net::Gameplay, "Running speed, m/s");
pub const SPRINT: Def<f32> = tunable!("sample.move.sprint_mps" = 7.0, 0.1..40.0, Unit::None, Net::Gameplay, "Sprinting speed, m/s");
pub const JUMP: Def<f32> = tunable!("sample.move.jump_height_m" = 1.0, 0.0..10.0, Unit::Meters, Net::Gameplay, "How high a jump lifts the feet");
pub const GRAVITY: Def<f32> = tunable!("sample.move.gravity_mps2" = 18.0, 1.0..60.0, Unit::None, Net::Gameplay, "The character's gravity, m/s²");
pub const DISTANCE: Def<f32> = tunable!("sample.camera.distance_m" = 3.5, 0.5..20.0, Unit::Meters, Net::Presentation, "Camera distance behind the character");
pub const MOUSE: Def<f32> = tunable!("sample.camera.mouse_rad" = 0.0025, 0.0001..0.05, Unit::None, Net::Presentation, "Mouse look, radians per count");
pub const STICK: Def<f32> = tunable!("sample.camera.stick_radps" = 2.6, 0.1..20.0, Unit::None, Net::Presentation, "Stick look at full deflection, radians per second");

pub const USE_REACH: Def<f32> = tunable!("sample.use.reach_m" = 0.9, 0.1..5.0, Unit::Meters, Net::Gameplay, "How far past the body an object can be used");
pub const USE_ANGLE: Def<f32> = tunable!("sample.use.angle_deg" = 50.0, 5.0..85.0, Unit::Degrees, Net::Gameplay, "How far to either side of the facing an object can be used");
pub const LAMP_LUMENS: Def<f32> = tunable!("sample.lamp.lumens" = 20_000.0, 0.0..1_000_000.0, Unit::None, Net::Presentation, "Lumens of a drawn lamp of intensity 1");

pub const PUT_HEIGHT: Def<f32> = tunable!("sample.items.put_height_m" = 0.9, 0.2..2.0, Unit::Meters, Net::Gameplay, "How high above the feet an item is put down from: what is lower, it lands on");
pub const PUT_GAP: Def<f32> = tunable!("sample.items.put_gap_m" = 0.2, 0.0..2.0, Unit::Meters, Net::Gameplay, "Room between the character and an item it puts down");
pub const PUT_DEPTH: Def<f32> = tunable!("sample.items.put_depth_m" = 1.0, 0.0..10.0, Unit::Meters, Net::Gameplay, "How far below the feet an item can be put down");

pub const SKILL: Def<f32> = tunable!("sample.making.skill" = 0.5, 0.0..1.0, Unit::None, Net::Gameplay, "How well the character makes things: 0 no skill, 1 a master");

pub const TURN: Def<f32> = tunable!("sample.people.turn_dps" = 240.0, 10.0..1440.0, Unit::None, Net::Presentation, "How fast people turn to whom they talk with, degrees per second");

/// Every tunable of the sample, for a game's catalog and the tests.
pub const TUNABLES: &[&dyn AnyDef] = &[&HEIGHT, &RADIUS, &WALK, &RUN, &SPRINT, &JUMP, &GRAVITY, &DISTANCE, &MOUSE, &STICK, &USE_REACH, &USE_ANGLE, &LAMP_LUMENS, &PUT_HEIGHT, &PUT_GAP, &PUT_DEPTH, &SKILL, &TURN];

/// The live values.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    pub height: f32,
    pub radius: f32,
    pub walk: f32,
    pub run: f32,
    pub sprint: f32,
    pub jump_height: f32,
    pub gravity: f32,
    pub distance: f32,
    pub mouse: f32,
    pub stick: f32,
    pub use_reach: f32,
    pub use_angle: f32,
    pub lamp_lumens: f32,
    pub put_height: f32,
    pub put_gap: f32,
    pub put_depth: f32,
    pub skill: f32,
    pub turn: f32,
}

impl Default for Feel {
    fn default() -> Self {
        Self {
            height: HEIGHT.default_value(),
            radius: RADIUS.default_value(),
            walk: WALK.default_value(),
            run: RUN.default_value(),
            sprint: SPRINT.default_value(),
            jump_height: JUMP.default_value(),
            gravity: GRAVITY.default_value(),
            distance: DISTANCE.default_value(),
            mouse: MOUSE.default_value(),
            stick: STICK.default_value(),
            use_reach: USE_REACH.default_value(),
            use_angle: USE_ANGLE.default_value(),
            lamp_lumens: LAMP_LUMENS.default_value(),
            put_height: PUT_HEIGHT.default_value(),
            put_gap: PUT_GAP.default_value(),
            put_depth: PUT_DEPTH.default_value(),
            skill: SKILL.default_value(),
            turn: TURN.default_value(),
        }
    }
}

impl Feel {
    /// The chooser's and the mover's parameters: the engine's defaults with these values.
    #[must_use]
    pub fn params(&self) -> (CharacterParams, MoverParams) {
        let (mut c, mut m) = (CharacterParams::default(), MoverParams::default());
        // Side and back keep the engine's share of the forward speed.
        for (gait, forward) in [(&mut c.gaits.walk, self.walk), (&mut c.gaits.run, self.run), (&mut c.gaits.sprint, self.sprint)] {
            let share = forward / gait.forward;
            (gait.forward, gait.side, gait.back) = (forward, gait.side * share, gait.back * share);
        }
        (c.height, c.radius, c.gravity, c.jump_height) = (self.height, self.radius, self.gravity, self.jump_height);
        (m.height, m.radius, m.gravity) = (self.height, self.radius, self.gravity);
        // It floats with the same share of itself out of the water, whatever its size.
        m.swim_depth *= self.height / MoverParams::default().height;
        (c.arrival, c.halflife_velocity) = (m.arrival, m.springs.halflife_velocity);
        (c, m)
    }
}

pub(crate) fn add(app: &mut App) {
    app.init_resource::<Feel>();
    #[cfg(feature = "net")]
    app.register_tunables(sf_net::TUNABLES);
    let _ = app.add_tunable(&HEIGHT).bind_resource(|f: &mut Feel, v| f.height = v);
    let _ = app.add_tunable(&RADIUS).bind_resource(|f: &mut Feel, v| f.radius = v);
    let _ = app.add_tunable(&WALK).bind_resource(|f: &mut Feel, v| f.walk = v);
    let _ = app.add_tunable(&RUN).bind_resource(|f: &mut Feel, v| f.run = v);
    let _ = app.add_tunable(&SPRINT).bind_resource(|f: &mut Feel, v| f.sprint = v);
    let _ = app.add_tunable(&JUMP).bind_resource(|f: &mut Feel, v| f.jump_height = v);
    let _ = app.add_tunable(&GRAVITY).bind_resource(|f: &mut Feel, v| f.gravity = v);
    let _ = app.add_tunable(&DISTANCE).bind_resource(|f: &mut Feel, v| f.distance = v);
    let _ = app.add_tunable(&MOUSE).bind_resource(|f: &mut Feel, v| f.mouse = v);
    let _ = app.add_tunable(&STICK).bind_resource(|f: &mut Feel, v| f.stick = v);
    let _ = app.add_tunable(&USE_REACH).bind_resource(|f: &mut Feel, v| f.use_reach = v);
    let _ = app.add_tunable(&USE_ANGLE).bind_resource(|f: &mut Feel, v| f.use_angle = v);
    let _ = app.add_tunable(&LAMP_LUMENS).bind_resource(|f: &mut Feel, v| f.lamp_lumens = v);
    let _ = app.add_tunable(&PUT_HEIGHT).bind_resource(|f: &mut Feel, v| f.put_height = v);
    let _ = app.add_tunable(&PUT_GAP).bind_resource(|f: &mut Feel, v| f.put_gap = v);
    let _ = app.add_tunable(&PUT_DEPTH).bind_resource(|f: &mut Feel, v| f.put_depth = v);
    let _ = app.add_tunable(&SKILL).bind_resource(|f: &mut Feel, v| f.skill = v);
    let _ = app.add_tunable(&TURN).bind_resource(|f: &mut Feel, v| f.turn = v);
}
