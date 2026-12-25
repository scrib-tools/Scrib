//! Prints with the shape of the foot (foot-shapes.md): the record of a shape ([`PrintShape`], a
//! file: parts melted into an outline plus the pattern they press), its picture ([`Picture`]), the
//! CPU twin of the fine ring's pass (`sf_surface_bevy` `prints.wgsl`), of its shading
//! (`layer.wesl` `surface_print_*`) and the memory that presses prints again when the ring comes
//! back to them ([`Memory`]).
//!
//! - **Fine ring:** [`PRINT_RING_SIZE`]² texels of [`PRINT_TEXEL_M`] (16 m), a torus around the
//!   camera like the trail ring ([`crate::trail`]), its window snapped to [`PRINT_SNAP`] texels so
//!   a walking camera runs a pass every 25 cm only.
//! - **Texel:** R depression, G lip (as the trail ring, m), B the cover left at the bottom by the
//!   pattern (m), A how much of this print the falling snow has not filled yet (0..1): 1 over the
//!   whole ground the coarse print and its rim reach ([`Mark::zone`]), so its blur never shows
//!   around the sharp one. Where A is 0 everything is.
//! - **Again:** the memory gives every print a serial; the ring says which it holds. A print whose
//!   ground enters the ring is pressed once more into the entering texels only, less what has
//!   fallen since; after a jump, or when shapes or sliders change, all of them, oldest first.
//!
//! Presentation only (design rule "net-ready"): prints never feed gameplay.

#![allow(clippy::many_single_char_names, clippy::cast_possible_wrap)] // the shader twin's names; edges of 1024 at most

use std::collections::VecDeque;

use glam::{DVec2, IVec2, Vec2};
use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

use crate::smoothstep;
use crate::trail::{LIP_HEIGHT, LIP_WIDTH, RING_TEXEL_M, WALL, combine, decay, kept, lip_cap};

/// Record kind of [`PrintShape`].
pub const PRINT_KIND: &str = "sf.surface.print";
/// Fine ring edge, texels.
// tunables: const (a capacity: the ring's texture)
pub const PRINT_RING_SIZE: i32 = 1024;
/// Fine ring texel, meters (1024 × 1.5625 cm = 16 m).
// tunables: const (a format: a quarter of the trail ring's texel)
pub const PRINT_TEXEL_M: f64 = 1.0 / 64.0;
/// The window moves in steps of this many texels (25 cm).
// tunables: const (a layout: whole steps of the torus)
pub const PRINT_SNAP: i32 = 16;
/// Marks one pass takes (its uniform array).
// tunables: const (a capacity: the pass's uniform array)
pub const MAX_MARKS: usize = 64;
/// A shape's picture edge, texels.
// tunables: const (a format: a boot's picture texel is 6 mm, under half a ring texel)
pub const PICTURE_SIZE: usize = 64;
/// Uniform slots before the marks, and per mark.
pub const PRINT_HEADER_SLOTS: usize = 4;
pub const MARK_SLOTS: usize = 4;
pub const PRINT_PARAM_SLOTS: usize = PRINT_HEADER_SLOTS + MARK_SLOTS * MAX_MARKS;
/// How far past the coarse print's rim A falls to 0, a share of that rim's radius.
// tunables: const (a format: hides the coarse ring's bilinear bleed)
pub const ZONE_FADE: f32 = 0.15;
/// A counts in full from `1 / ZONE_GAIN` up (`layer.wesl`): a filling print hands over to plain
/// cover only at its very end.
// tunables: const (a format: the last quarter of A is the blend)
pub const ZONE_GAIN: f32 = 4.0;

/// A cover this thick hides what lies under it (m).
// tunables: const (optics: a centimetre or two of loose snow or ash is opaque)
pub const PRINT_OPAQUE_M: f32 = 0.02;
/// The steepest slope a shaped print gives the shading normal (`layer.wesl`).
// tunables: const (a limit of normal shading: steeper, a normal on flat ground turns away from an eye at 1.7 m)
pub const PRINT_MAX_SLOPE: f32 = 2.0;

/// One part of a sole, in shares of the shape's half length and half width: along (-1 heel, 1 toe)
/// and across (-1 inner, 1 outer side of the **right** foot).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Ellipse {
        at: [f32; 2],
        half: [f32; 2],
        /// Degrees, toe toward the outer side.
        #[serde(default)]
        turn: f32,
        #[serde(default = "full")]
        press: f32,
    },
    Box {
        at: [f32; 2],
        half: [f32; 2],
        #[serde(default)]
        turn: f32,
        #[serde(default = "full")]
        press: f32,
    },
    /// A thick line; `radius` in shares of the half width.
    Capsule {
        from: [f32; 2],
        to: [f32; 2],
        radius: f32,
        #[serde(default = "full")]
        press: f32,
    },
}

fn full() -> f32 {
    1.0
}

/// A print's shape (record [`PRINT_KIND`]): the right foot; the left one is its mirror picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrintShape {
    /// Half length and half width (m) at body scale 1.
    pub half_m: [f32; 2],
    /// How much cover stays where nothing presses: between toes, in the grooves of a tread (m).
    pub relief_m: f32,
    /// How far apart parts still melt into one outline, a share of the half width.
    #[serde(default = "default_melt")]
    pub melt: f32,
    /// `press` of a part: 1 presses to the ground, 0 only belongs to the outline.
    pub parts: Vec<Part>,
}

fn default_melt() -> f32 {
    0.5
}

/// Registers [`PrintShape`] (files and patches write it).
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<PrintShape>(PRINT_KIND)
}

impl Part {
    fn press(&self) -> f32 {
        let (Part::Ellipse { press, .. } | Part::Box { press, .. } | Part::Capsule { press, .. }) = *self;
        press.clamp(0.0, 1.0)
    }

    /// Signed distance (m, negative inside) of `p` (m, along and across) for a shape `half` (m).
    fn distance(&self, p: Vec2, half: Vec2) -> f32 {
        let local = |at: [f32; 2], turn: f32| {
            let d = p - Vec2::from(at) * half;
            let (s, c) = turn.to_radians().sin_cos();
            Vec2::new(d.x * c + d.y * s, d.y * c - d.x * s)
        };
        match *self {
            Part::Ellipse { at, half: h, turn, .. } => {
                let h = (Vec2::from(h) * half).max(Vec2::splat(1e-4));
                let q = local(at, turn);
                // First-order distance to an ellipse (Taubin 1991: value over gradient).
                let (k, g) = ((q / h).length(), (q / (h * h)).length());
                if g <= 1e-6 { -h.min_element() } else { (k * (k - 1.0) / g).max(-h.min_element()) }
            }
            Part::Box { at, half: h, turn, .. } => {
                let e = local(at, turn).abs() - Vec2::from(h) * half;
                e.max(Vec2::ZERO).length() + e.max_element().min(0.0)
            }
            Part::Capsule { from, to, radius, .. } => {
                let (a, b) = (Vec2::from(from) * half, Vec2::from(to) * half);
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
                p.distance(a + ab * t) - radius * half.y
            }
        }
    }
}

/// Polynomial smooth minimum: parts nearer than `k` melt together and widen a little.
fn melt(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// A shape as the pass reads it: [`PICTURE_SIZE`]² texels (rows across, columns along) of the
/// outline's signed distance (R, in half widths, -1..1 as 0..255) and the pressed pattern (G). It
/// covers the shape plus one half width on every side ([`picture_reach`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub half_m: Vec2,
    pub relief_m: f32,
    pub texels: Vec<[u8; 2]>,
}

/// Half extents of a picture (m) for a shape of half extents `half`.
pub fn picture_reach(half: Vec2) -> Vec2 {
    half + Vec2::splat(half.y)
}

impl Picture {
    /// Rasters a shape (`None`: no size or no parts).
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn of(shape: &PrintShape) -> Option<Self> {
        let half = Vec2::from(shape.half_m);
        if !(half.min_element() > 0.0 && half.is_finite()) || shape.parts.is_empty() {
            return None;
        }
        let reach = picture_reach(half);
        let step = 2.0 * reach / PICTURE_SIZE as f32;
        let soft = 0.5 * step.max_element();
        let mut texels = Vec::with_capacity(PICTURE_SIZE * PICTURE_SIZE);
        for row in 0..PICTURE_SIZE {
            for col in 0..PICTURE_SIZE {
                let p = (Vec2::new(col as f32, row as f32) + 0.5) * step - reach;
                let (mut outline, mut pattern) = (f32::INFINITY, 0.0_f32);
                for part in &shape.parts {
                    let d = part.distance(p, half);
                    outline = if outline.is_finite() { melt(outline, d, shape.melt * half.y) } else { d };
                    pattern = pattern.max(part.press() * (1.0 - smoothstep(-soft, soft, d)));
                }
                let d = (outline / half.y).clamp(-1.0, 1.0);
                texels.push([((d * 0.5 + 0.5) * 255.0).round() as u8, (pattern * 255.0).round() as u8]);
            }
        }
        Some(Self { half_m: half, relief_m: shape.relief_m.max(0.0), texels })
    }

    /// (outline distance in half widths, pattern) at `uv` (0..1, along and across; bilinear,
    /// clamped at the edge).
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn at(&self, uv: Vec2) -> [f32; 2] {
        let n = PICTURE_SIZE as i32;
        let t = uv * PICTURE_SIZE as f32 - 0.5;
        let i = t.floor();
        let f = t - i;
        let load = |x: i32, y: i32| {
            let v = self.texels[((i.y as i32 + y).clamp(0, n - 1) * n + (i.x as i32 + x).clamp(0, n - 1)) as usize];
            Vec2::new(f32::from(v[0]), f32::from(v[1])) / 255.0
        };
        let v = load(0, 0).lerp(load(1, 0), f.x).lerp(load(0, 1).lerp(load(1, 1), f.x), f.y);
        [v.x * 2.0 - 1.0, v.y]
    }
}

/// One print of a pass, in render space (m, X and Z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub center: Vec2,
    /// Unit facing.
    pub axis: Vec2,
    /// The shape's half extents (m).
    pub half: Vec2,
    /// The coarse print this one stands in for (m): its half extents, its rim and one of its texels.
    pub zone: Vec2,
    pub relief_m: f32,
    /// Share of the ring's depth.
    pub depth: f32,
    /// What has fallen into it already (m).
    pub filled_m: f32,
    /// The shape's index in the pictures.
    pub picture: u32,
    pub left: bool,
    /// Pressed again: only into texels that entered the ring.
    pub again: bool,
}

/// The zone of a coarse print of half extents `half` (m).
#[allow(clippy::cast_possible_truncation)]
pub fn zone_of(half: Vec2) -> Vec2 {
    half * (1.0 + LIP_WIDTH) + Vec2::splat(RING_TEXEL_M as f32)
}

/// Depression and lip shares at `d` half widths from the outline: flat inside, the soft wall
/// outside it, then the trail's lip.
pub fn print_profile(d: f32) -> (f32, f32) {
    let x = (d - WALL) / LIP_WIDTH;
    let lip = if x > 0.0 && x < 1.0 { 4.0 * x * (1.0 - x) } else { 0.0 };
    (1.0 - smoothstep(0.0, WALL, d), lip)
}

impl Mark {
    /// Its reach from the centre (m).
    pub fn reach(&self) -> f32 {
        picture_reach(self.half).length().max(self.zone.max_element() * (1.0 + ZONE_FADE))
    }

    /// This print over the texel value `v` at render XZ `q`.
    pub fn press(&self, v: [f32; 4], q: Vec2, depth_m: f32, picture: &Picture) -> [f32; 4] {
        let d = q - self.center;
        let h = depth_m * self.depth;
        if h <= 0.0 || self.filled_m >= h || d.length_squared() > self.reach() * self.reach() {
            return v;
        }
        let along = d.dot(self.axis);
        let across = d.dot(self.axis.perp()) * if self.left { -1.0 } else { 1.0 };
        let p = Vec2::new(along, across);
        let zone = 1.0 - smoothstep(1.0, 1.0 + ZONE_FADE, (p / self.zone).length());
        let reach = picture_reach(self.half);
        let (mut dep, mut lip, mut pattern) = (0.0, 0.0, 0.0);
        if p.abs().cmplt(reach).all() {
            let [dist, pressed] = picture.at(p / (2.0 * reach) + 0.5);
            (dep, lip) = print_profile(dist);
            pattern = pressed;
        }
        let zone = zone.max(dep);
        let new = decay([-h * dep, LIP_HEIGHT * h * lip], self.filled_m);
        let [r, g] = combine([v[0], v[1]], new);
        // An older print's pattern holds outside this one's outline, the plain bottom elsewhere.
        let relief = self.relief_m.min(depth_m);
        let base = relief + (v[2] - relief) * (v[3] * ZONE_GAIN).clamp(0.0, 1.0);
        let left = base + (relief * (1.0 - pattern) - base) * dep;
        let b = v[2] + (left - v[2]) * zone;
        [r, g, b, v[3].max(zone * (1.0 - self.filled_m / h))]
    }
}

/// One texel of the pass: its last value (0 if it `entered`), filled by `refill_m`, then the marks
/// in order (an `again` mark only where it entered), the lip capped. `prints.wgsl` `main`.
pub fn print_texel_update(prev: [f32; 4], entered: bool, q: Vec2, marks: &[Mark], pictures: &[Picture], refill_m: f32, depth_m: f32) -> [f32; 4] {
    let last = if entered { [0.0; 4] } else { prev };
    let [r, g] = decay([last[0], last[1]], refill_m);
    let a = if depth_m > 0.0 { (last[3] - refill_m / depth_m).max(0.0) } else { 0.0 };
    let mut v = [r, g, last[2], a];
    for m in marks {
        if m.again && !entered {
            continue;
        }
        if let Some(picture) = pictures.get(m.picture as usize) {
            v = m.press(v, q, depth_m, picture);
        }
    }
    let [r, g] = lip_cap([v[0], v[1]], depth_m);
    if v[3] <= 0.0 { [0.0; 4] } else { [r, g, v[2], v[3]] }
}

/// The first texel of the fine ring around `camera_xz` (absolute world m), snapped to [`PRINT_SNAP`].
#[allow(clippy::cast_possible_truncation)]
pub fn print_window_min(camera_xz: DVec2) -> IVec2 {
    let t = (camera_xz / (PRINT_TEXEL_M * f64::from(PRINT_SNAP))).round() * f64::from(PRINT_SNAP);
    IVec2::new(t.x as i32, t.y as i32) - IVec2::splat(PRINT_RING_SIZE / 2)
}

/// One frame of the pass, as the uniform `PrintParams` in `prints.wgsl` reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrintPass {
    /// Render X, Z of the new window's first texel's min corner.
    pub corner: Vec2,
    pub depth_m: f32,
    pub new_min: IVec2,
    /// The window the ring holds (`None`: clear it all).
    pub old_min: Option<IVec2>,
    pub refill_m: f32,
    pub marks: Vec<Mark>,
}

impl PrintPass {
    /// The uniform as `vec4<u32>` slots (f32 / i32 bit-cast).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn slots(&self) -> Vec<[u32; 4]> {
        let f = |v: [f32; 4]| v.map(f32::to_bits);
        let old = self.old_min.unwrap_or(IVec2::ZERO);
        let mut s = vec![[0; 4]; PRINT_PARAM_SLOTS];
        s[0] = f([self.corner.x, self.corner.y, PRINT_TEXEL_M as f32, self.depth_m]);
        s[1] = [self.new_min.x, self.new_min.y, old.x, old.y].map(|v| v as u32);
        s[2] = [self.marks.len().min(MAX_MARKS) as u32, u32::from(self.old_min.is_some()), PRINT_RING_SIZE as u32, PICTURE_SIZE as u32];
        s[3] = f([self.refill_m, LIP_HEIGHT, LIP_WIDTH, WALL]);
        for (i, m) in self.marks.iter().take(MAX_MARKS).enumerate() {
            let at = PRINT_HEADER_SLOTS + MARK_SLOTS * i;
            s[at] = f([m.center.x, m.center.y, m.axis.x, m.axis.y]);
            s[at + 1] = f([m.half.x, m.half.y, m.zone.x, m.zone.y]);
            s[at + 2] = f([m.relief_m, m.depth, m.filled_m, 0.0]);
            s[at + 3] = [m.picture, u32::from(m.left), u32::from(m.again), 0];
        }
        s
    }

    /// Texel `addr` after the pass (the GPU's result).
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub fn texel(&self, addr: IVec2, prev: [f32; 4], pictures: &[Picture]) -> [f32; 4] {
        let entered = !kept(addr, self.old_min, self.new_min, PRINT_RING_SIZE);
        let rel = (addr - self.new_min).rem_euclid(IVec2::splat(PRINT_RING_SIZE)).as_vec2() + 0.5;
        let marks = &self.marks[..self.marks.len().min(MAX_MARKS)];
        print_texel_update(prev, entered, self.corner + rel * PRINT_TEXEL_M as f32, marks, pictures, self.refill_m, self.depth_m)
    }
}

/// The height (m, ≤ lip) the shading cuts a cover of depth `d` at `amount` by, under a shaped
/// print `v` (R, G, B; `ring` the ring depth, > 0) and the deformers' `ceiling` (m over the
/// ground, `crate::deform::ceiling`): as [`crate::deform::shade_height`], but the pattern's cover
/// stays at the bottom and under the foot. `layer.wesl` `surface_print_cut`.
pub fn print_cut(v: [f32; 3], ceiling: f32, d: f32, ring: f32, amount: f32) -> f32 {
    let left = v[2].clamp(0.0, d);
    let print = crate::trail::trail_height([v[0], v[1]], d, ring);
    print.min(ceiling + left - d * amount.clamp(0.0, 1.0)).max(left - d)
}

/// How much of a cover of depth `d` at `amount` shows where a shaped print cut it by `cut`
/// ([`print_cut`]): as the coarse print (`amount + cut / d`), but what is left hides the ground from
/// [`PRINT_OPAQUE_M`] up, however deep the cover: snow in a tread stays white. `layer.wesl`
/// `surface_print_amount`.
pub fn print_amount(cut: f32, d: f32, amount: f32) -> f32 {
    (amount + cut / d).clamp(0.0, 1.0).max(amount * ((d + cut) / PRINT_OPAQUE_M).clamp(0.0, 1.0))
}

/// A remembered print (absolute world meters).
#[derive(Clone, Debug, PartialEq)]
pub struct Remembered {
    pub at: DVec2,
    pub axis: Vec2,
    /// The coarse print's half extents (m).
    pub coarse_half: Vec2,
    /// Body scale.
    pub scale: f32,
    pub depth: f32,
    pub picture: u32,
    pub left: bool,
    /// [`Memory::filled_m`] when it was pressed.
    filled_at: f64,
}

/// What the memory needs to press a print now: the sliders and the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// `surface.prints.scale`, `surface.prints.relief`.
    pub scale: f32,
    pub relief: f32,
    /// The render origin's absolute X, Z.
    pub origin: DVec2,
}

/// The last prints, oldest first, with what has fallen since each ([`Memory::filled_m`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    marks: VecDeque<Remembered>,
    /// Serial of the oldest one still here.
    first: u64,
    /// All the refill so far (m).
    pub filled_m: f64,
}

/// What the ring holds: the window, the prints before `next` and the refill up to `filled_m`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    pub min: Option<IVec2>,
    pub next: u64,
    pub filled_m: f64,
}

fn touches(m: &Remembered, reach: f64, min: IVec2) -> (bool, bool) {
    let lo = min.as_dvec2() * PRINT_TEXEL_M;
    let hi = lo + f64::from(PRINT_RING_SIZE) * PRINT_TEXEL_M;
    let any = (m.at + reach).cmpgt(lo).all() && (m.at - reach).cmplt(hi).all();
    let whole = (m.at - reach).cmpge(lo).all() && (m.at + reach).cmple(hi).all();
    (any, whole)
}

impl Memory {
    /// Remembers a print; over `limit` the oldest go.
    #[allow(clippy::too_many_arguments)]
    pub fn add(&mut self, at: DVec2, axis: Vec2, coarse_half: Vec2, scale: f32, depth: f32, picture: u32, left: bool, limit: usize) {
        self.marks.push_back(Remembered { at, axis, coarse_half, scale, depth, picture, left, filled_at: self.filled_m });
        while self.marks.len() > limit {
            self.drop_oldest();
        }
    }

    fn drop_oldest(&mut self) {
        self.marks.pop_front();
        self.first += 1;
    }

    /// Adds this frame's refill (m) and forgets the oldest prints it has filled at `depth_m`.
    pub fn fill(&mut self, refill_m: f32, depth_m: f32) {
        self.filled_m += f64::from(refill_m);
        while self.marks.front().is_some_and(|m| self.filled_m - m.filled_at >= f64::from(depth_m * m.depth)) {
            self.drop_oldest();
        }
    }

    pub fn clear(&mut self) {
        self.first += self.marks.len() as u64;
        self.marks.clear();
    }

    pub fn len(&self) -> usize {
        self.marks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    #[allow(clippy::cast_possible_truncation)]
    fn mark(&self, m: &Remembered, look: &Look, picture: &Picture, again: bool) -> Mark {
        Mark {
            center: (m.at - look.origin).as_vec2(),
            axis: m.axis,
            half: picture.half_m * m.scale * look.scale,
            zone: zone_of(m.coarse_half),
            relief_m: picture.relief_m * m.scale * look.relief,
            depth: m.depth,
            filled_m: (self.filled_m - m.filled_at) as f32,
            picture: m.picture,
            left: m.left,
            again,
        }
    }

    /// Whether any print reaches the window at `min`.
    pub fn near(&self, min: IVec2, look: &Look, pictures: &[Picture]) -> bool {
        self.marks.iter().any(|m| {
            pictures.get(m.picture as usize).is_some_and(|p| touches(m, f64::from(self.mark(m, look, p, false).reach()), min).0)
        })
    }

    /// The pass that brings a ring holding `held` to the window at `new_min`, and what it holds
    /// then; `None` when nothing changes. At most [`MAX_MARKS`] prints a pass: the rest follow in
    /// the next ones.
    #[allow(clippy::cast_possible_truncation)]
    pub fn pass(&self, held: Held, new_min: IVec2, depth_m: f32, look: &Look, pictures: &[Picture]) -> Option<(PrintPass, Held)> {
        // A jump clears the ring and presses everything there from the oldest on.
        let old = held.min.filter(|o| (new_min - *o).abs().max_element() < PRINT_RING_SIZE);
        let done = if old.is_some() { held.next } else { 0 };
        let mut marks = Vec::new();
        let mut next = self.first + self.marks.len() as u64;
        for (i, m) in self.marks.iter().enumerate() {
            let serial = self.first + i as u64;
            let Some(picture) = pictures.get(m.picture as usize) else { continue };
            let mark = self.mark(m, look, picture, serial < done);
            let reach = f64::from(mark.reach());
            let entering = |o: IVec2| o != new_min && !touches(m, reach, o).1;
            if !touches(m, reach, new_min).0 || (mark.again && !old.is_some_and(entering)) {
                continue;
            }
            if marks.len() == MAX_MARKS {
                if mark.again {
                    continue;
                }
                next = serial;
                break;
            }
            marks.push(mark);
        }
        let refill_m = if old.is_some() { (self.filled_m - held.filled_m) as f32 } else { 0.0 };
        if marks.is_empty() && refill_m <= 0.0 && old == Some(new_min) {
            return None;
        }
        let corner = (new_min.as_dvec2() * PRINT_TEXEL_M - look.origin).as_vec2();
        let pass = PrintPass { corner, depth_m, new_min, old_min: old, refill_m, marks };
        Some((pass, Held { min: Some(new_min), next, filled_m: self.filled_m }))
    }
}

#[cfg(test)]
#[path = "print_tests.rs"]
mod tests;
