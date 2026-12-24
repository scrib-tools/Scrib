//! The near simulation (cloth.md "The simulation"): one cloth as a grid of points that swings, is blown and can be pushed.
//!
//! Position-based, in small fixed steps with one pass over the constraints in each. A constraint with a compliance gives way by
//! `-C / (sum of 1/mass + compliance / step^2)`, as Jolt's soft bodies do it (MIT, `Jolt/Physics/SoftBody/SoftBodyMotionProperties.cpp`
//! at f1b2b0a, `ApplyEdgeConstraints`). A point never gets farther from what holds it than the cloth between them is long: Jolt's
//! "long range attachment" (same file, `ApplyLRAConstraints`). Nothing is ported.
//!
//! The air presses on each face by its angle and by the wind relative to the face's own motion (the way of `NvCloth`'s `applyWind`,
//! `NvCloth/src/SwSolverKernel.cpp` at 6e86b18, whose drag also goes to nothing on a face edge-on to the wind). The two shares, across
//! and along the sheet, are chosen so that it comes to rest where the far shape ([`crate::bend()`]) hangs: a flag edge-on still has its
//! drag along the wind, a banner is pressed by the wind across it.

mod build;
mod push;
mod settings;

use glam::{Mat3, Vec2, Vec3};

use crate::bend::{phases, wave_turns};
use crate::params::G_MPS2;
use crate::{BendSettings, ClothAir, ClothFrame, ClothKind, ClothParams, bend};
use build::{Sheet, float};
use push::{Pass, Shove, bounds};

pub use push::Pusher;
pub use settings::*;

/// The most points one cloth has.
pub const MAX_PARTICLES: usize = 256; // tunables: const (capacity: what a renderer keeps room for)

/// How long before the first moment the far shape is asked once more, for its speed.
const SEED_S: f32 = 1.0 / 240.0; // tunables: const (precision of a difference)
/// The most cells a point goes in one step: beyond it constraints between neighbours mean nothing.
const MAX_CELLS_A_STEP: f32 = 2.0; // tunables: const (keeps the sums bounded)
/// A body this many cells deep in the cloth, its own way in the step left out, did not get there by pushing.
const PUT_IN: f32 = 0.5; // tunables: const (tells an overlap from a push)
/// How often a step goes over the cloth for what is left of the stretch.
const LENGTH_PASSES: usize = 3; // tunables: const (precision; the pull itself is one pass)
/// Air faster than this (m/s) is a mistake.
const MAX_WIND_MPS: f32 = 500.0; // tunables: const (keeps the sums bounded)

/// One cloth, simulated. Its points are in metres from the cloth's corner (0, 0), in world axes: where the cloth hangs in the world is
/// the holder's matter, so nothing here knows of a moving origin, and a holder that only moves takes the cloth along without a swing.
#[derive(Clone, Debug)]
pub struct ClothSim {
    sheet: Sheet,
    params: ClothParams,
    settings: SimSettings,
    at: Vec<Vec3>,
    speed: Vec<Vec3>,
    /// Where the points were when the step began, and the same as far as their speed is concerned.
    start: Vec<Vec3>,
    before: Vec<Vec3>,
    /// Speed the air gives in one step, summed over the faces by area.
    blown: Vec<Vec3>,
    /// At the last update.
    frame: ClothFrame,
    wind: Vec3,
    /// Time not yet simulated, less than a step.
    left_s: f32,
}

impl ClothSim {
    /// A cloth of `size_m` (width, drop) of a checked kind, hanging in still air. [`Self::seed`] it before it is shown.
    #[must_use]
    pub fn new(kind: &ClothKind, size_m: (f32, f32), far: &BendSettings, settings: &SimSettings) -> Self {
        let params = ClothParams::new(kind, size_m, far);
        let sheet = Sheet::new(kind, &params, settings);
        let zeros = vec![Vec3::ZERO; sheet.uv.len()];
        let mut sim = Self {
            sheet,
            params,
            settings: *settings,
            at: zeros.clone(),
            speed: zeros.clone(),
            start: zeros.clone(),
            before: zeros.clone(),
            blown: zeros,
            frame: ClothFrame::upright(0.0),
            wind: Vec3::ZERO,
            left_s: 0.0,
        };
        sim.seed(&ClothFrame::upright(0.0), &ClothAir::default());
        sim
    }

    /// Starts over from the far shape in this air: its place and its speed.
    pub fn seed(&mut self, frame: &ClothFrame, air: &ClothAir) {
        let air = ClothAir { wind: tamed(air.wind * air.strength), strength: 1.0, ..*air };
        let earlier = ClothAir { time_s: air.time_s - SEED_S, ..air };
        for (i, uv) in self.sheet.uv.iter().enumerate() {
            let held = self.sheet.lightness[i] <= 0.0;
            self.at[i] = if held { flat(&self.params, *uv, frame) } else { bend(&self.params, *uv, frame, &air) };
            self.speed[i] = if held { Vec3::ZERO } else { (self.at[i] - bend(&self.params, *uv, frame, &earlier)) / SEED_S };
        }
        self.frame = *frame;
        self.wind = air.wind;
        self.left_s = 0.0;
    }

    /// The same cloth of another kind or with other settings: it goes on from where it is, or from the far shape in this air if its points
    /// are others now.
    pub fn remake(&mut self, kind: &ClothKind, size_m: (f32, f32), far: &BendSettings, settings: &SimSettings, air: &ClothAir) {
        let mut next = Self::new(kind, size_m, far, settings);
        if next.points() == self.points() && next.params.size == self.params.size {
            (self.sheet, self.params, self.settings) = (next.sheet, next.params, next.settings);
        } else {
            next.seed(&self.frame, air);
            *self = next;
        }
    }

    /// Moves the cloth on by `dt` seconds. `air`: as the far shape is asked, at the end of them; `pushers`: each with its way during
    /// them. A frame longer than [`SimSettings::max_steps`] drops the rest of its time. In no time nothing moves and nothing pushes.
    pub fn update(&mut self, dt: f32, frame: &ClothFrame, air: &ClothAir, pushers: &[Pusher]) {
        if !(dt > 0.0 && dt.is_finite()) {
            return;
        }
        let wind = tamed(air.wind * air.strength);
        let step_s = 1.0 / self.settings.step_hz;
        self.left_s += dt;
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "capped by a small count")]
        let count = ((self.left_s / step_s + 1e-3).min(self.settings.max_steps.max(1) as f32)) as usize;
        self.left_s = (self.left_s - float(count) * step_s).max(0.0);
        if self.left_s >= step_s {
            self.left_s = 0.0;
        }
        self.turn(frame);
        let turned = (self.frame, *frame);
        for step in 1..=count {
            let (from, to) = (float(step - 1) / float(count), float(step) / float(count));
            let hung =
                ClothFrame { across: turned.0.across.lerp(turned.1.across, to), down: turned.0.down.lerp(turned.1.down, to), ..*frame };
            let ago = self.left_s + float(count - step) * step_s;
            let air = ClothAir { wind: self.wind.lerp(wind, to), strength: 1.0, time_s: air.time_s - ago, seed: air.seed };
            self.step(step_s, &hung, &air, pushers, (from, to), dt);
        }
        if count == 0 {
            self.push_only(pushers, dt);
        }
        self.frame = *frame;
        self.wind = wind;
    }

    /// Points across (`u`) and down (`v`), evenly spread, the outermost on the edges.
    #[must_use]
    pub fn points(&self) -> [usize; 2] {
        self.sheet.points
    }

    /// The points, metres from the cloth's corner (0, 0) in world axes as [`bend()`] gives them: row by row from the top, each from left
    /// to right.
    #[must_use]
    pub fn positions(&self) -> &[Vec3] {
        &self.at
    }

    /// The cloth at `uv`, between its four nearest points.
    #[must_use]
    pub fn at(&self, uv: Vec2) -> Vec3 {
        let [across, down] = self.sheet.points;
        let place = uv.clamp(Vec2::ZERO, Vec2::ONE) * Vec2::new(float(across - 1), float(down - 1));
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to the grid")]
        let (i, j) = ((place.x as usize).min(across - 2), (place.y as usize).min(down - 2));
        let within = place - Vec2::new(float(i), float(j));
        let row = |j: usize| self.at[j * across + i].lerp(self.at[j * across + i + 1], within.x);
        row(j).lerp(row(j + 1), within.y)
    }

    /// What holds it turned too far for a swing: the cloth goes along as it is.
    fn turn(&mut self, frame: &ClothFrame) {
        let least = self.settings.snap_deg.to_radians().cos();
        if self.frame.across.dot(frame.across) >= least && self.frame.down.dot(frame.down) >= least {
            return;
        }
        let axes = |f: &ClothFrame| Mat3::from_cols(f.across, f.down, f.normal);
        let turn = axes(frame) * axes(&self.frame).transpose();
        for v in self.at.iter_mut().chain(&mut self.speed) {
            *v = turn * *v;
        }
        self.frame = *frame;
    }

    /// One step. Of the pushers' ways it is the piece between the two shares.
    fn step(&mut self, step_s: f32, frame: &ClothFrame, air: &ClothAir, pushers: &[Pusher], (from, to): (f32, f32), seconds: f32) {
        self.blow(step_s, air);
        let keep = (-self.settings.damping * step_s).exp();
        let fastest = MAX_CELLS_A_STEP * self.sheet.spacing_m / step_s;
        self.start.copy_from_slice(&self.at);
        self.before.copy_from_slice(&self.at);
        for (i, at) in self.at.iter_mut().enumerate() {
            if self.sheet.lightness[i] > 0.0 {
                let speed = (self.speed[i] + self.blown[i] * self.sheet.around[i] + Vec3::NEG_Y * (G_MPS2 * step_s)) * keep;
                *at += speed.clamp_length_max(fastest) * step_s;
            } else {
                *at = flat(&self.params, self.sheet.uv[i], frame);
            }
        }
        let shove = Shove { from, to, gap_m: self.settings.gap_m, seconds, step_s };
        let deep = self.shove(&shove, pushers);
        self.hold_together(step_s);
        let deep = deep.max(self.shove(&Shove { from: to, ..shove }, pushers));
        if deep > PUT_IN * self.sheet.spacing_m {
            // Nothing pushed it: a body was put into the cloth, or the cloth hung over it. It finds its place without a shot.
            self.before.copy_from_slice(&self.at);
        }

        for (speed, (at, before)) in self.speed.iter_mut().zip(self.at.iter().zip(&self.before)) {
            *speed = (*at - *before) / step_s;
        }
        self.rub(step_s);
        self.pass(pushers, (from, to), seconds);
    }

    /// The cloth's inner friction: neighbours take on each other's speed. A swing keeps nearly all of its speed, a crumple as small as
    /// the grid none: such a one the real air, which presses on a whole patch at once, would not feed either.
    fn rub(&mut self, step_s: f32) {
        let share = 0.25 * (1.0 - (-self.settings.inner_friction * step_s).exp());
        for link in &self.sheet.links {
            let (a, b) = (usize::from(link.a), usize::from(link.b));
            let (light_a, light_b) = (self.sheet.lightness[a], self.sheet.lightness[b]);
            let gain = (self.speed[b] - self.speed[a]) * (share * 2.0 / (light_a + light_b).max(1e-9));
            self.speed[a] += gain * light_a;
            self.speed[b] -= gain * light_b;
        }
    }

    /// Shorter than a step: the cloth keeps still, but whatever went by has pushed.
    fn push_only(&mut self, pushers: &[Pusher], seconds: f32) {
        self.start.copy_from_slice(&self.at);
        self.pass(pushers, (0.0, 1.0), seconds);
        self.before.copy_from_slice(&self.at);
        self.shove(&Shove { from: 0.0, to: 1.0, gap_m: self.settings.gap_m, seconds, step_s: seconds }, pushers);
        // What was shoved goes at least as fast as it was.
        for ((speed, at), before) in self.speed.iter_mut().zip(&self.at).zip(&self.before) {
            let shoved = (*at - *before) / seconds;
            let fast = shoved.length();
            if fast > 1e-6 {
                *speed += shoved / fast * (fast - speed.dot(shoved) / fast).max(0.0);
            }
        }
    }

    fn shove(&mut self, shove: &Shove, pushers: &[Pusher]) -> f32 {
        let mut around = None;
        let mut deep = 0.0f32;
        for body in pushers.iter().filter(|p| p.usable() && !p.thin(self.sheet.spacing_m, shove.gap_m)) {
            if body.near(shove.from, shove.to, *around.get_or_insert_with(|| bounds(&self.at)), shove.gap_m) {
                deep = deep.max(shove.run(body, &mut self.at, &mut self.before, &self.sheet.lightness));
                around = None;
            }
        }
        deep
    }

    fn pass(&mut self, pushers: &[Pusher], (from, to): (f32, f32), seconds: f32) {
        let mut around = None;
        for thing in pushers.iter().filter(|p| p.usable() && p.thin(self.sheet.spacing_m, self.settings.gap_m)) {
            let around = *around.get_or_insert_with(|| {
                let (then, now) = (bounds(&self.start), bounds(&self.at));
                (then.0.min(now.0), then.1.max(now.1))
            });
            if thing.near(from, to, around, 0.0) {
                let pass = Pass { from, to, before: &self.start, at: &self.at, seconds, push: self.settings.thin_push };
                pass.run(thing, &self.sheet.faces, self.sheet.spacing_m, &mut self.speed, &self.sheet.lightness);
            }
        }
    }

    /// The speed the air gives the points in one step.
    fn blow(&mut self, step_s: f32, air: &ClothAir) {
        self.blown.fill(Vec3::ZERO);
        // Eddies run along the cloth with the far shape's waves and press it from one side, then from the other. A sheet in line with the
        // wind and eddy is where the far shape has it: turned by the wave's angle. What an eddy presses with goes with its own speed, not
        // squared as the wind's does: squared, a light wind's eddies would press with next to nothing and a storm's whip the cloth about.
        let turns = wave_turns(&self.params, air) * (self.settings.flutter * self.sheet.wave_way * air.wind.length());
        let phase = phases(&self.params, air) * std::f32::consts::TAU;
        let (sin, cos) = (phase.map(f32::sin), phase.map(f32::cos));
        let grip = self.sheet.grip * step_s;
        // The force goes with the speed squared; it can at most take the cloth along, however strong and however long the step.
        let share = |force: f32| force / (1.0 + force);
        let eddies = share(grip.x * self.settings.eddy_mps);
        for face in &self.sheet.faces {
            let [a, b, c] = face.at.map(usize::from);
            let up = (self.at[b] - self.at[a]).cross(self.at[c] - self.at[a]);
            let double = up.length();
            // A face crumpled to a line has no side to press on.
            let open = (double / (2.0 * face.area_m2)).min(1.0);
            let normal = up / double.max(1e-12);
            let past = air.wind - (self.speed[a] + self.speed[b] + self.speed[c]) / 3.0;
            let eddy = turns.dot(face.wave_sin * cos + face.wave_cos * sin);
            let across = past.dot(normal);
            let along = past - normal * (across * open);
            let gained = normal * ((across * share(grip.x * across.abs()) + eddy * eddies) * open) + along * share(grip.y * past.length());
            for i in [a, b, c] {
                self.blown[i] += gained * face.area_m2;
            }
        }
    }

    /// One pass over everything that keeps the cloth together, what matters most last.
    fn hold_together(&mut self, step_s: f32) {
        let (at, before, light) = (&mut self.at, &mut self.before, &self.sheet.lightness);
        let longest = 1.0 + self.settings.stretch;
        let per_step = 1.0 / (step_s * step_s);
        for curve in &self.sheet.curves {
            let [a, b, c] = curve.at.map(usize::from);
            let weight = light[a] + 4.0 * light[b] + light[c];
            let give = (at[a] - 2.0 * at[b] + at[c]) / (weight + curve.soft * per_step);
            at[a] -= give * light[a];
            at[b] += give * (2.0 * light[b]);
            at[c] -= give * light[c];
        }
        for link in self.sheet.slants.iter().chain(&self.sheet.links) {
            let (a, b) = (usize::from(link.a), usize::from(link.b));
            let weight = light[a] + light[b];
            let way = at[b] - at[a];
            let length = way.length();
            if weight > 0.0 && length > 1e-9 {
                let give = way * ((length - link.rest_m) / (length * (weight + link.soft * per_step)));
                at[a] += give * light[a];
                at[b] -= give * light[b];
            }
        }
        for tether in &self.sheet.tethers {
            let (point, to) = (usize::from(tether.point), usize::from(tether.to));
            let way = at[to] - at[point];
            let length = way.length();
            if length > tether.most_m {
                pull(at, before, (point, to), way / length, length - tether.most_m, 1.0);
            }
        }
        // What is left of the stretch goes outwards: from the hold on, each point is pulled after the one that is nearer to it.
        for link in (0..LENGTH_PASSES).flat_map(|_| &self.sheet.links) {
            let (a, b) = (usize::from(link.a), usize::from(link.b));
            let (first, second) = link.follow;
            let way = at[b] - at[a];
            let length = way.length();
            let over = length - link.rest_m * longest;
            if over > 0.0 {
                let way = way / length;
                pull(at, before, (a, b), way, over, first);
                pull(at, before, (b, a), -way, over, second);
            }
        }
    }
}

/// Pulls a point a share of `over` along `way` to another, and takes from it at most the speed it goes away with: a pull that gave it
/// speed towards the other would feed the cloth's swing from nothing.
fn pull(at: &mut [Vec3], before: &mut [Vec3], (point, to): (usize, usize), way: Vec3, over: f32, share: f32) {
    let over = over * share;
    at[point] += way * over;
    let nearing = ((at[point] - before[point]) - (at[to] - before[to])).dot(way);
    before[point] += way * nearing.clamp(0.0, over);
}

/// Where a place of the cloth is on the flat sheet.
fn flat(params: &ClothParams, uv: Vec2, frame: &ClothFrame) -> Vec3 {
    frame.across * (uv.x * params.size.x) + frame.down * (uv.y * params.size.y)
}

fn tamed(wind: Vec3) -> Vec3 {
    if wind.is_finite() { wind.clamp_length_max(MAX_WIND_MPS) } else { Vec3::ZERO }
}

#[cfg(test)]
mod tests;
