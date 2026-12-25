//! Which hot air is drawn: what can be seen, the most visible first, and none of it leaves at once. [`Held`] remembers from frame to
//! frame who has a place, so that of more equal sources than the list holds the same ones stay.

use glam::{Mat4, Quat, Vec2, Vec3, Vec4, Vec4Swizzles};

use crate::{HeatDef, layer};

/// The most sources the shader's uniform holds.
pub const MAX_SOURCES: usize = 16; // tunables: const (capacity: the uniform's array)
/// A plume ends at so many radii from its axis (its profile is 0.008 of its peak at 2.2).
pub const PLUME_END: f32 = 2.2; // tunables: const (maths: where the ported profile is nothing)
/// A source is there in full from so many times `min_px` on; between, it fades in.
const SIZE_FADE: f32 = 1.5; // tunables: const (maths: the width of the fade, any above 1 has no jump)
/// On the first look one is there in full if it is so much more visible than the first one left out.
const LIST_FADE: f32 = 1.15; // tunables: const (maths: the width of the fade, any above 1 has no jump)
/// Cells of noise across a plume's radius.
const PLUME_CELLS: f32 = 5.0; // tunables: const (format: the ported noise pattern, scaled by heat.grain)
/// Cells of noise over a layer per radian of look.
const LAYER_CELLS: f32 = 80.0; // tunables: const (format: noise pattern, scaled by heat.grain)
/// No cell is smaller on screen, pixels: finer noise would flicker, not shimmer.
const CELL_PX: f32 = 4.0; // tunables: const (maths: two samples per wave of the noise)

/// The eye: everything here is relative to it, in the world's axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    /// A perspective one ([`Self::is_perspective`]).
    pub clip_from_view: Mat4,
    /// The finished picture's height, pixels.
    pub height_px: f32,
}

impl View {
    /// Whether this projection is one the haze can be drawn through.
    #[must_use]
    pub fn is_perspective(clip_from_view: &Mat4) -> bool {
        clip_from_view.row(3) == Vec4::new(0.0, 0.0, -1.0, 0.0) && clip_from_view.x_axis.x > 0.0 && clip_from_view.y_axis.y > 0.0
    }

    /// Pixels per radian in the middle of the picture.
    fn focal_px(&self) -> f32 {
        self.clip_from_view.y_axis.y * 0.5 * self.height_px
    }

    fn to_view(self, p: Vec3) -> Vec3 {
        Vec3::new(self.right.dot(p), self.up.dot(p), -self.forward.dot(p))
    }

    /// How much of a ball is in the picture: 0 where it only touches an edge from outside, 1 once its middle is inside.
    fn sight(&self, middle: Vec3, radius: f32) -> f32 {
        let (x, y, w) = (self.clip_from_view.row(0).xyz(), self.clip_from_view.row(1).xyz(), Vec3::NEG_Z);
        let p = self.to_view(middle);
        let outside = [w, w + x, w - x, w + y, w - y].iter().map(|n| n.normalize().dot(p)).fold(f32::INFINITY, f32::min);
        ((outside + radius) / radius).clamp(0.0, 1.0)
    }

    /// The part of the picture (`-1` to `1`: left, bottom, right, top) these points lie in; all of it if one is behind the eye.
    fn bounds(&self, points: impl Iterator<Item = Vec3>) -> Vec4 {
        let (mut least, mut most) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        for p in points {
            let clip = self.clip_from_view * self.to_view(p).extend(1.0);
            if clip.w <= 1e-3 {
                return Vec4::new(-1.0, -1.0, 1.0, 1.0);
            }
            (least, most) = (least.min(clip.xy() / clip.w), most.max(clip.xy() / clip.w));
        }
        let (least, most) = (least.max(Vec2::NEG_ONE), most.min(Vec2::ONE));
        Vec4::new(least.x, least.y, most.x, most.y)
    }
}

/// Something hot in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub def: HeatDef,
    /// Its foot (a plume), the middle of its surface (a layer), from the eye.
    pub at: Vec3,
    /// How a layer lies.
    pub turn: Quat,
    /// Times the record's metres: a plume's all, a layer's depth.
    pub size: f32,
    /// Half the sides of a layer's surface, metres.
    pub half: Vec2,
    /// Times the record's strength.
    pub amount: f32,
    /// Its own noise, and who it is from one look to the next.
    pub seed: u32,
}

/// The player's and the budget's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub max_sources: usize,
    pub min_px: f32,
    pub strength: f32,
    pub grain: f32,
}

/// One source as the shader reads it (`haze.wesl` `Source`), from the eye.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drawn {
    /// Where the haze of a plume begins, its radius; the middle of a layer, its depth. Metres.
    pub place: Vec4,
    /// A plume: height (m), strength, cells of noise per metre. A layer: `path_m`, the most it bends (radians), cells per radian.
    /// Then where in the noise it is.
    pub shape: Vec4,
    /// From the world's axes to the layer's.
    pub turn: Vec4,
    /// Half a layer's sides; 1 for a layer.
    pub spread: Vec4,
    /// Its part of the picture: left, bottom, right, top, from -1 to 1. Outside nothing is bent.
    pub bounds: Vec4,
}

/// How the list changes over time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steady {
    /// How long one that lost its place takes to go, and one that got a place to come, seconds.
    pub fade_s: f32,
    /// One that is there counts so much more in the ranking, a share of how visible it is.
    pub keep: f32,
}

/// What one camera's list held last frame: by [`Candidate::seed`], how much of each source is there. 0: it waits for a place. Only what
/// was seen last frame is in it.
#[derive(Clone, Debug, Default)]
pub struct Held(Vec<(u32, f32)>);

struct Seen {
    seed: u32,
    drawn: Drawn,
    /// How far it moves the picture, pixels, and less as it nears an edge or the smallest size: 0 where it is left out.
    weight: f32,
    fade: f32,
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What is drawn of `all` on a first look: the most visible first, at most `max_sources`.
#[must_use]
pub fn choose(all: impl IntoIterator<Item = Candidate>, view: &View, choice: &Choice) -> Vec<Drawn> {
    Held::default().choose(all, view, choice, Steady { fade_s: 0.0, keep: 0.0 }, 0.0)
}

impl Held {
    /// What is drawn of `all`, `dt` seconds after the last look. One seen for the first time is there at once, as far as it stands out
    /// from those left out. Later a source comes and goes over `fade_s`, and one that waits comes only when a place is free: those that
    /// fade out still have theirs, so there are never more than `max_sources`.
    #[must_use]
    pub fn choose(&mut self, all: impl IntoIterator<Item = Candidate>, view: &View, choice: &Choice, steady: Steady, dt: f32) -> Vec<Drawn> {
        let most = choice.max_sources.min(MAX_SOURCES);
        if most == 0 {
            // No list: nobody waits for a place in it.
            self.0.clear();
            return Vec::new();
        }
        let step = if steady.fade_s > 0.0 { (dt / steady.fade_s).clamp(0.0, 1.0) } else { 1.0 };
        let before = |seed: u32| self.0.iter().find(|(s, _)| *s == seed).map(|(_, there)| *there);
        // With how much of it was there (`None`: not seen last frame) and its rank.
        let mut seen: Vec<(Seen, Option<f32>, f32)> = all
            .into_iter()
            .filter_map(|c| {
                let s = c.seen(view, choice)?;
                let was = before(s.seed);
                let rank = s.weight * if was.is_some_and(|there| there > 0.0) { 1.0 + steady.keep } else { 1.0 };
                Some((s, was, rank))
            })
            .collect();
        seen.sort_by(|(a, _, x), (b, _, y)| y.total_cmp(x).then_with(|| a.drawn.shape.w.total_cmp(&b.drawn.shape.w)));
        let left_out = seen.get(most).map_or(0.0, |(s, ..)| s.weight);
        // First those that have a place, then those that want one.
        let mut free = most;
        let mut there: Vec<f32> = seen
            .iter()
            .enumerate()
            .map(|(i, (_, was, _))| {
                let was = was.unwrap_or(0.0);
                let now = if was <= 0.0 || free == 0 { 0.0 } else if i < most { (was + step).min(1.0) } else { (was - step).max(0.0) };
                free -= usize::from(now > 0.0);
                now
            })
            .collect();
        for ((s, was, _), there) in seen.iter().zip(&mut there).take(most) {
            if free > 0 && *there <= 0.0 {
                *there = match was {
                    Some(_) => step,
                    None if left_out > 0.0 => smooth(1.0, LIST_FADE, s.weight / left_out),
                    None => 1.0,
                };
                free -= usize::from(*there > 0.0);
            }
        }
        self.0.clear();
        self.0.extend(seen.iter().zip(&there).map(|((s, ..), there)| (s.seed, *there)));
        seen.into_iter()
            .zip(there)
            .filter_map(|((mut s, ..), there)| {
                s.drawn.shape.y *= s.fade * there;
                let b = s.drawn.bounds;
                (s.drawn.shape.y > 0.0 && b.x < b.z && b.y < b.w).then_some(s.drawn)
            })
            .collect()
    }
}

impl Candidate {
    /// `None`: not in the picture, too small, or no hot air at all.
    fn seen(&self, view: &View, choice: &Choice) -> Option<Seen> {
        let focal = view.focal_px();
        let amount = self.amount * choice.strength;
        let grain = choice.grain.max(1e-3);
        // Its lattice begins elsewhere; whole cells, so that the noise stays seamless.
        #[allow(clippy::cast_precision_loss)] // below 4096
        let seed = (self.seed.wrapping_mul(0x9E37_79B9) >> 20) as f32;
        // `size_px`: its radius on screen. `moves_px`: how far it moves the picture.
        let (drawn, middle, radius, size_px, moves_px) = match self.def {
            HeatDef::Plume { radius_m, from_m, height_m, strength } => {
                let (r, from, height) = (radius_m * self.size, from_m * self.size, height_m * self.size);
                let strength = strength * amount;
                let middle = self.at + Vec3::Y * (from + height * 0.5);
                let ball = (r * PLUME_END).hypot(height * 0.5);
                let px = r * focal / middle.length().max(r);
                let cells = (PLUME_CELLS / (r * grain)).min(px / (r * CELL_PX));
                let end = r * PLUME_END;
                let corners = (0..8).map(|i| self.at + Vec3::new(if i & 1 == 0 { -end } else { end }, if i & 2 == 0 { from } else { from + height }, if i & 4 == 0 { -end } else { end }));
                let drawn = Drawn { place: (self.at + Vec3::Y * from).extend(r), shape: Vec4::new(height, strength, cells, seed), turn: Quat::IDENTITY.into(), spread: Vec4::ZERO, bounds: view.bounds(corners) };
                (drawn, middle, ball, px, px * strength)
            }
            HeatDef::Layer { depth_m, bend_mrad, path_m } => {
                if self.half.min_element() <= 0.0 {
                    return None;
                }
                let depth = depth_m * self.size;
                let bend = bend_mrad * 1e-3 * amount;
                let top = depth * layer::TOP;
                let ball = self.half.length().hypot(top * 0.5);
                let middle = self.at + self.turn * (Vec3::Y * top * 0.5);
                let px = self.half.length() * focal / middle.length().max(self.half.length());
                let cells = (LAYER_CELLS / grain).min(focal / CELL_PX);
                let corners = (0..8).map(|i| self.at + self.turn * Vec3::new(if i & 1 == 0 { -self.half.x } else { self.half.x }, if i & 2 == 0 { 0.0 } else { top }, if i & 4 == 0 { -self.half.y } else { self.half.y }));
                let drawn = Drawn {
                    place: self.at.extend(depth),
                    shape: Vec4::new(path_m, bend, cells, seed),
                    turn: self.turn.inverse().into(),
                    spread: Vec4::new(self.half.x, self.half.y, 1.0, 0.0),
                    bounds: view.bounds(corners),
                };
                (drawn, middle, ball, px, (bend * layer::share(2.0 * self.half.length(), path_m) * focal).min(px))
            }
        };
        let sight = view.sight(middle, radius);
        let fade = if choice.min_px > 0.0 { smooth(1.0, SIZE_FADE, size_px / choice.min_px) } else { 1.0 };
        let weight = moves_px * sight * fade;
        // Also false for a number that is none.
        (weight > 0.0 && weight.is_finite() && drawn.place.is_finite()).then_some(Seen { seed: self.seed, drawn, weight, fade })
    }
}
