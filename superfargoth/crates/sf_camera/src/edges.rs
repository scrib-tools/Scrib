//! The edges of the picture as a cue (`docs/specs/first-person-eye.md` "Screen edges"): a blur in a
//! sprint, a red on the side a blow came from and a faint one at low health, a darker and greyer rim
//! while hidden. Pure state: what happened goes in, plain strengths per frame come out
//! ([`EdgeLook`]); a pass draws them. Nothing feeds gameplay.
//!
//! The ramps are linear, so each ends at exactly 0 and the pass can be dropped. A blow is kept as a
//! direction in the world: turning toward it moves the red with the view. The numbers are live
//! tunables (`camera.edges.*`, [`TUNABLES`]).

use glam::Vec3;
use sf_controller::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::eye::knob;
use crate::{Look, smoothstep};

knob!(/// Strength of the sprint's blur (0: none).
    SPRINT, "camera.edges.sprint" = 1.5, 0.0..2.0, Ratio, "Blur at the edges of the picture in a first-person sprint (0: none)");
knob!(/// Strength of the red, a blow's and low health's (0: none).
    HURT, "camera.edges.hurt" = 1.5, 0.0..2.0, Ratio, "Red at the edges of the picture when hurt and at low health (0: none)");
knob!(/// Strength of the hidden rim (0: none).
    HIDDEN, "camera.edges.hidden" = 1.0, 0.0..2.0, Ratio, "Darker, greyer edges of the picture while sneaking unseen (0: none)");
knob!(/// [`EdgeParams::blur`].
    BLUR, "camera.edges.blur" = 0.05, 0.0..0.3, Ratio, "Length of the sprint's blur at the edge, as a share of the distance to the centre");
knob!(/// [`EdgeParams::blur_reach`].
    BLUR_REACH, "camera.edges.blur_reach" = 0.45, 0.05..1.0, Ratio, "How far the sprint's blur comes in from the edge, as a share of the way to the centre");
knob!(/// [`EdgeParams::blur_taps`].
    BLUR_TAPS, "camera.edges.blur_taps" = 12.0, 2.0..32.0, Count, "Samples along the sprint's blur (more: smoother and dearer)");
knob!(/// [`EdgeParams::sprint_in`].
    SPRINT_IN_S, "camera.edges.sprint_in_s" = 0.5, 0.0..3.0, Seconds, "Time for the sprint's blur to come in");
knob!(/// [`EdgeParams::sprint_out`].
    SPRINT_OUT_S, "camera.edges.sprint_out_s" = 0.3, 0.0..3.0, Seconds, "Time for the sprint's blur to go");
knob!(/// [`EdgeParams::hurt_opacity`].
    HURT_OPACITY, "camera.edges.hurt_opacity" = 0.7, 0.0..1.0, Ratio, "Opacity of the red at the edge for a heavy blow");
knob!(/// [`EdgeParams::hurt_red`].
    HURT_RED, "camera.edges.hurt_red" = 0.14, 0.0..1.0, Ratio, "Brightness of the red (linear, of the screen's white)");
knob!(/// [`EdgeParams::hurt_reach`].
    HURT_REACH, "camera.edges.hurt_reach" = 0.45, 0.05..1.0, Ratio, "How far the red comes in from the edge, as a share of the way to the centre");
knob!(/// [`EdgeParams::hurt_full`].
    HURT_FULL, "camera.edges.hurt_full" = 0.2, 0.01..1.0, Ratio, "Share of the whole health a blow takes to show at full opacity");
knob!(/// [`EdgeParams::hurt_least`].
    HURT_LEAST, "camera.edges.hurt_least" = 0.4, 0.0..1.0, Ratio, "The lightest blow's red, as a share of a heavy one's");
knob!(/// [`EdgeParams::hurt_in`].
    HURT_IN_S, "camera.edges.hurt_in_s" = 0.06, 0.0..1.0, Seconds, "Time for a blow's red to come in");
knob!(/// [`EdgeParams::hurt_out`].
    HURT_OUT_S, "camera.edges.hurt_out_s" = 0.8, 0.02..5.0, Seconds, "Time for a blow's red to go");
knob!(/// [`EdgeParams::low_from`].
    LOW_FROM, "camera.edges.low_from" = 0.35, 0.0..1.0, Ratio, "Share of health below which a faint red stays at the edges");
knob!(/// [`EdgeParams::low_full`].
    LOW_FULL, "camera.edges.low_full" = 0.12, 0.0..1.0, Ratio, "Share of health at which that red is at its strongest");
knob!(/// [`EdgeParams::low_opacity`].
    LOW_OPACITY, "camera.edges.low_opacity" = 0.3, 0.0..1.0, Ratio, "Opacity of the red that stays at low health, at its strongest");
knob!(/// [`EdgeParams::low_time`].
    LOW_S, "camera.edges.low_s" = 1.0, 0.0..5.0, Seconds, "Time for the red of low health to come or go");
knob!(/// [`EdgeParams::hidden_dark`].
    HIDDEN_DARK, "camera.edges.hidden_dark" = 0.55, 0.0..1.0, Ratio, "Share of the light taken away at the edge while hidden");
knob!(/// [`EdgeParams::hidden_grey`].
    HIDDEN_GREY, "camera.edges.hidden_grey" = 0.5, 0.0..1.0, Ratio, "Share of the colour taken away at the edge while hidden");
knob!(/// [`EdgeParams::hidden_reach`].
    HIDDEN_REACH, "camera.edges.hidden_reach" = 0.55, 0.05..1.0, Ratio, "How far the hidden rim comes in from the edge, as a share of the way to the centre");
knob!(/// [`EdgeParams::hidden_time`].
    HIDDEN_S, "camera.edges.hidden_s" = 0.4, 0.0..5.0, Seconds, "Time for the hidden rim to come or go");
knob!(/// [`EdgeParams::hidden_gone`].
    HIDDEN_GONE, "camera.edges.hidden_gone" = 0.5, 0.01..1.0, Ratio, "How aware of the player someone must be for the hidden rim to be gone");

/// The edge cues' live tunables (`camera.edges.*`).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &SPRINT,
    &HURT,
    &HIDDEN,
    &BLUR,
    &BLUR_REACH,
    &BLUR_TAPS,
    &SPRINT_IN_S,
    &SPRINT_OUT_S,
    &HURT_OPACITY,
    &HURT_RED,
    &HURT_REACH,
    &HURT_FULL,
    &HURT_LEAST,
    &HURT_IN_S,
    &HURT_OUT_S,
    &LOW_FROM,
    &LOW_FULL,
    &LOW_OPACITY,
    &LOW_S,
    &HIDDEN_DARK,
    &HIDDEN_GREY,
    &HIDDEN_REACH,
    &HIDDEN_S,
    &HIDDEN_GONE,
];

/// Blows shown at once; one more replaces the oldest.
// tunables: const (capacity)
const BLOWS: usize = 8;

/// The cues' numbers: shares, opacities and times in seconds, strengths included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeParams {
    pub blur: f32,
    pub blur_reach: f32,
    pub blur_taps: f32,
    pub sprint_in: f32,
    pub sprint_out: f32,
    /// A heavy blow's opacity, what the lightest keeps of it, the share of health that is heavy.
    pub hurt_opacity: f32,
    pub hurt_least: f32,
    pub hurt_full: f32,
    pub hurt_red: f32,
    pub hurt_reach: f32,
    pub hurt_in: f32,
    pub hurt_out: f32,
    /// Low health: from which share, strongest at which, how strong, and the time to change.
    pub low_from: f32,
    pub low_full: f32,
    pub low_opacity: f32,
    pub low_time: f32,
    pub hidden_dark: f32,
    pub hidden_grey: f32,
    pub hidden_reach: f32,
    pub hidden_time: f32,
    pub hidden_gone: f32,
}

impl EdgeParams {
    /// The numbers as `read` gives them (the live store, or each default).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        let (sprint, hurt, hidden) = (read(&SPRINT), read(&HURT), read(&HIDDEN));
        Self {
            blur: sprint * read(&BLUR),
            blur_reach: read(&BLUR_REACH),
            blur_taps: read(&BLUR_TAPS),
            sprint_in: read(&SPRINT_IN_S),
            sprint_out: read(&SPRINT_OUT_S),
            hurt_opacity: hurt * read(&HURT_OPACITY),
            hurt_least: read(&HURT_LEAST),
            hurt_full: read(&HURT_FULL),
            hurt_red: read(&HURT_RED),
            hurt_reach: read(&HURT_REACH),
            hurt_in: read(&HURT_IN_S),
            hurt_out: read(&HURT_OUT_S),
            low_from: read(&LOW_FROM),
            low_full: read(&LOW_FULL),
            low_opacity: hurt * read(&LOW_OPACITY),
            low_time: read(&LOW_S),
            hidden_dark: hidden * read(&HIDDEN_DARK),
            hidden_grey: hidden * read(&HIDDEN_GREY),
            hidden_reach: read(&HIDDEN_REACH),
            hidden_time: read(&HIDDEN_S),
            hidden_gone: read(&HIDDEN_GONE),
        }
    }

    /// How much of a heavy blow's red one that takes `share` of the whole health shows.
    fn weight(&self, share: f32) -> f32 {
        let heavy = (share / self.hurt_full.max(1e-3)).clamp(0.0, 1.0);
        self.hurt_least + (1.0 - self.hurt_least) * heavy
    }
}

impl Default for EdgeParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

/// What the body does this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeInput {
    /// Sprinting, seen from the eyes.
    pub sprinting: bool,
    pub first_person: bool,
    /// Where the camera looks.
    pub look: Look,
    /// Health left, 0 to 1.
    pub health: f32,
    pub sneaking: bool,
    /// How aware of the body the most aware onlooker is, 0 (nobody) to 1.
    pub noticed: f32,
}

/// The edges to draw.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EdgeLook {
    /// Opacity of the red at the left, right, top and bottom edge.
    pub red: [f32; 4],
    pub darken: f32,
    pub grey: f32,
    pub blur: f32,
}

#[derive(Clone, Copy, Debug)]
struct Blow {
    /// Toward where it came from, level, world axes.
    from: Vec3,
    weight: f32,
    age: f32,
}

/// The cues' state, for one camera.
#[derive(Clone, Debug, Default)]
pub struct EdgeRig {
    sprint: f32,
    blows: Vec<Blow>,
    /// The red of harm without a side.
    all: f32,
    low: f32,
    hidden: f32,
}

/// `now` moved toward `goal`, the whole way from 0 to 1 in `time`.
fn toward(now: f32, goal: f32, time: f32, dt: f32) -> f32 {
    if time <= 0.0 {
        return goal;
    }
    let step = dt / time;
    now + (goal - now).clamp(-step, step)
}

impl EdgeRig {
    /// A blow that took `share` of the whole health, from the direction `from` (world; none or
    /// straight above: all round).
    pub fn blow(&mut self, from: Vec3, share: f32, p: &EdgeParams) {
        let weight = p.weight(share);
        let Some(from) = Vec3::new(from.x, 0.0, from.z).try_normalize() else {
            self.all = self.all.max(weight);
            return;
        };
        if self.blows.len() == BLOWS {
            self.blows.remove(0);
        }
        self.blows.push(Blow { from, weight, age: 0.0 });
    }

    /// Harm without a side (a spell's effect, a poison), `share` of the whole health. It adds up,
    /// and what comes slower than the red goes shows nothing.
    pub fn harm(&mut self, share: f32, p: &EdgeParams) {
        self.all = (self.all + share.max(0.0) / p.hurt_full.max(1e-3)).min(1.0);
    }

    /// One frame on: the edges to draw.
    pub fn update(&mut self, input: &EdgeInput, p: &EdgeParams, dt: f32) -> EdgeLook {
        let dt = dt.max(0.0);
        self.sprint = match (input.first_person, input.sprinting) {
            (false, _) => 0.0,
            (true, true) => toward(self.sprint, 1.0, p.sprint_in, dt),
            (true, false) => toward(self.sprint, 0.0, p.sprint_out, dt),
        };

        let low = ((p.low_from - input.health) / (p.low_from - p.low_full).max(1e-3)).clamp(0.0, 1.0);
        self.low = toward(self.low, low, p.low_time, dt);

        let unseen = if input.sneaking { 1.0 - (input.noticed / p.hidden_gone.max(1e-3)).clamp(0.0, 1.0) } else { 0.0 };
        self.hidden = toward(self.hidden, unseen, p.hidden_time, dt);

        let mut sides = [self.all; 4];
        self.all = toward(self.all, 0.0, p.hurt_out, dt);
        let (ahead, right) = (Look::new(input.look.yaw, 0.0).forward(), input.look.right());
        for b in &mut self.blows {
            b.age += dt;
            let x = b.from.dot(right);
            let z = b.from.dot(ahead);
            let shown = b.weight * shown_at(b.age, p);
            for (side, part) in sides.iter_mut().zip([-x, x, z, -z]) {
                *side += shown * part.max(0.0).powi(2);
            }
        }
        self.blows.retain(|b| b.age < p.hurt_in + p.hurt_out);

        let stays = p.low_opacity * smoothstep(self.low);
        let hidden = smoothstep(self.hidden);
        EdgeLook {
            red: sides.map(|s| (p.hurt_opacity * s.min(1.0)).max(stays).min(1.0)),
            darken: (p.hidden_dark * hidden).min(1.0),
            grey: (p.hidden_grey * hidden).min(1.0),
            blur: p.blur * smoothstep(self.sprint),
        }
    }
}

/// A blow's red `age` seconds after it landed: up, then down.
fn shown_at(age: f32, p: &EdgeParams) -> f32 {
    if age < p.hurt_in {
        return age / p.hurt_in;
    }
    (1.0 - (age - p.hurt_in) / p.hurt_out.max(1e-3)).max(0.0)
}
