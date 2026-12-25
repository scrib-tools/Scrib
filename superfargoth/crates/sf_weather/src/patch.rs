//! One patch of travelling weather and the shape it has (weather/patches.md "Design" 3-4).

use std::sync::Arc;

use glam::{DVec2, IVec3, Vec3};
use smallvec::SmallVec;

use crate::book::ClimateIx;
use crate::ground::GroundTable;
use crate::map::Site;
use crate::records::Window;
use crate::state::CHANNELS;

/// Size of the lumps in a ragged edge, as a share of the radius.
const LUMP: f64 = 0.7; // tunables: const (shape of the noise; `ragged` sets how much of it shows)
/// How long a lump keeps its shape, game hours.
const LUMP_HOURS: f64 = 2.0; // tunables: const (shape of the noise)

pub(crate) fn lerp(range: [f32; 2], u: f64) -> f64 {
    let [a, b] = range.map(f64::from);
    a + (b - a) * u
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The land a patch drifts over, as its kind and its wind meet it.
#[derive(Clone, Debug)]
pub struct PatchGround {
    pub(crate) table: Arc<GroundTable>,
    pub(crate) kind: u32,
    /// Where it drifts to, eighths of a turn.
    pub(crate) wind: f32,
}

/// By the table itself, not its content: it is one per world.
impl PartialEq for PatchGround {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.table, &o.table) && self.kind == o.kind && self.wind.to_bits() == o.wind.to_bits()
    }
}

/// A patch from birth to death. Its centre lies at `target` in the middle of its life and moves on a straight line.
#[derive(Clone, Debug, PartialEq)]
pub struct PatchEvent {
    /// The row of its kind ([`WeatherBook::patch_rows`]).
    pub row: ClimateIx,
    /// Which of its kind's candidates it is; `(row, index)` names it.
    pub index: i64,
    /// The climate it is meant for.
    pub target_climate: ClimateIx,
    pub target: DVec2,
    /// Game hours.
    pub mid: f64,
    pub life: f64,
    /// Share of the life it grows, and again fades.
    pub fade: f64,
    /// Meters per game hour.
    pub velocity: DVec2,
    /// Meters; the edge is `edge` wide and `ragged` far off a circle.
    pub radius: f64,
    pub edge: f64,
    pub ragged: f64,
    pub strength: f64,
    pub seed: u32,
    /// `None`: the land does nothing to it.
    pub ground: Option<PatchGround>,
}

impl PatchEvent {
    pub fn birth(&self) -> f64 {
        self.mid - 0.5 * self.life
    }

    pub fn death(&self) -> f64 {
        self.mid + 0.5 * self.life
    }

    /// The patch at `t` (weight 0 outside its life).
    #[allow(clippy::cast_possible_truncation)]
    pub fn at(&self, t: f64) -> LivePatch {
        let age = ((t - self.birth()) / self.life).clamp(0.0, 1.0);
        let envelope = if self.fade > 0.0 { smooth(age.min(1.0 - age) / self.fade) } else { f64::from(u8::from(age > 0.0 && age < 1.0)) };
        LivePatch {
            row: self.row,
            centre: self.target + self.velocity * (t - self.mid),
            radius: self.radius as f32,
            edge: self.edge as f32,
            ragged: self.ragged as f32,
            weight: (self.strength * envelope) as f32,
            phase: ((t - self.birth()) / LUMP_HOURS) as f32,
            seed: self.seed,
            ground: self.ground.clone(),
        }
    }
}

/// A patch at one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct LivePatch {
    pub row: ClimateIx,
    /// World X, Z, meters.
    pub centre: DVec2,
    pub radius: f32,
    pub edge: f32,
    pub ragged: f32,
    /// Its strength at this age.
    pub weight: f32,
    /// How far its edge has changed since its birth.
    pub phase: f32,
    pub seed: u32,
    /// `None`: the land does nothing to it.
    pub ground: Option<PatchGround>,
}

impl LivePatch {
    /// Beyond this distance from the centre it is nowhere.
    pub fn reach(&self) -> f32 {
        self.radius + 0.5 * self.edge + self.ragged
    }

    #[allow(clippy::many_single_char_names)]
    /// Its weight at world X, Z `p`. All of it is in f32 relative to the centre, as a shader does it.
    pub fn weight_at(&self, p: DVec2) -> f32 {
        let d = (p - self.centre).as_vec2();
        let away = d.length();
        if away >= self.reach() {
            return 0.0;
        }
        #[allow(clippy::cast_possible_truncation)]
        let q = d / (self.radius * LUMP as f32);
        let r = away + self.ragged * (2.0 * noise(Vec3::new(q.x, q.y, self.phase), self.seed) - 1.0);
        let t = ((self.radius + 0.5 * self.edge - r) / self.edge).clamp(0.0, 1.0);
        let gain = self.ground.as_ref().map_or(1.0, |g| g.table.gain(g.kind, g.wind, p));
        (self.weight * t * t * (3.0 - 2.0 * t) * gain).min(1.0)
    }
}

/// Two sets of patches whose weights differ by less than this anywhere look the same: under a step of an 8-bit colour.
const SAME_WEIGHT: f32 = 1.0 / 256.0; // tunables: const (below what a screen shows)

/// Whether the patches `b` lie as `a` do, to the eye: a resolved map stays good until they have moved on.
pub(crate) fn same_picture(a: &[LivePatch], b: &[LivePatch]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            // A smoothstep and the noise's blend rise by at most 1.5 per unit; the noise lies within +-1 of `ragged`,
            // over lumps of `LUMP` radii in space and one unit of `phase` in time.
            #[allow(clippy::cast_possible_truncation)]
            let (moved, lump) = (a.centre.distance(b.centre) as f32, a.radius * LUMP as f32);
            let lumps = 2.0 * a.ragged * 1.5 * (moved * std::f32::consts::SQRT_2 / lump + (a.phase - b.phase).abs());
            // The land's factor stands still, and is under 2.
            let most = if a.ground.is_some() { 2.0 } else { 1.0 };
            (a.row, a.seed) == (b.row, b.seed) && a.ground == b.ground && most * ((a.weight - b.weight).abs() + 1.5 * (moved + lumps) / a.edge) <= SAME_WEIGHT
        })
}

/// `pcg3d` (Jarzynski and Olano, "Hash Functions for GPU Rendering", JCGT 2020), as `sf_sky_bevy`'s `night.wesl` has it.
fn pcg3d(v: [u32; 3]) -> u32 {
    let [mut x, mut y, mut z] = v.map(|v| v.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    x = x.wrapping_add(y.wrapping_mul(z));
    y = y.wrapping_add(z.wrapping_mul(x));
    z = z.wrapping_add(x.wrapping_mul(y));
    (x, y, z) = (x ^ (x >> 16), y ^ (y >> 16), z ^ (z >> 16));
    x.wrapping_add(y.wrapping_mul(z))
}

/// Smooth noise in `[0, 1]`: random values on a unit lattice, blended.
#[allow(clippy::cast_precision_loss, clippy::cast_sign_loss, clippy::many_single_char_names)]
fn noise(p: Vec3, seed: u32) -> f32 {
    let floor = p.floor();
    let f = p - floor;
    let i: IVec3 = floor.as_ivec3();
    let s = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let at = |x: i32, y: i32, z: i32| {
        let h = pcg3d([(i.x + x) as u32 ^ seed, (i.y + y) as u32, (i.z + z) as u32]);
        (h >> 8) as f32 / 16_777_216.0
    };
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let plane = |z: i32| mix(mix(at(0, 0, z), at(1, 0, z), s.x), mix(at(0, 1, z), at(1, 1, z), s.x), s.y);
    mix(plane(0), plane(1), s.z)
}

/// Adds the patches at `p` to the climates there (`site`, adding up to 1): one entry per kind with
/// its weight, 0..1. `forced` says how far a script holds each climate; patches make room for it.
pub fn add_patches(site: &mut Site, patches: &[LivePatch], p: DVec2, forced: impl Fn(ClimateIx) -> f32) {
    if patches.is_empty() {
        return;
    }
    let n = site.len();
    let mut free = None;
    for patch in patches {
        let w = patch.weight_at(p);
        if w <= 0.0 {
            continue;
        }
        let free = *free.get_or_insert_with(|| 1.0 - site[..n].iter().map(|(c, w)| forced(*c) * w).sum::<f32>());
        let w = w * free;
        if w <= 0.0 {
            return;
        }
        match site[n..].iter_mut().find(|e| e.0 == patch.row) {
            Some(e) => e.1 = (e.1 + w).min(1.0),
            None => site.push((patch.row, w)),
        }
    }
}

/// Per blend channel, when a patch row's weight counts (`None`: it does not bring the channel).
pub(crate) type Windows = [Option<Window>; CHANNELS];

/// How much of each blend channel a patch of weight `w` brings.
pub(crate) fn brought(windows: &Windows, w: f32) -> [f32; CHANNELS] {
    windows.map(|o| o.map_or(0.0, |window| window.ramp(w)))
}

/// Table entries with their share of each blend channel, patches first.
pub(crate) type Shares = SmallVec<[(ClimateIx, [f32; CHANNELS]); 4]>;

/// What a site's entries count for in each blend channel: the patches lie over the climates, share
/// the room when they are more than one whole, and leave the climates the rest. A site of patch
/// rows alone is a table row: each counts in full.
pub(crate) fn over<'a>(site: &[(ClimateIx, f32)], patch: impl Fn(ClimateIx) -> Option<&'a Windows>) -> Shares {
    let mut out = Shares::new();
    let ground: f32 = site.iter().filter(|e| e.1 > 0.0 && patch(e.0).is_none()).map(|e| e.1).sum();
    if ground <= 0.0 {
        let total: f32 = site.iter().map(|e| e.1.max(0.0)).sum();
        out.extend(site.iter().filter(|e| e.1 > 0.0).map(|&(c, w)| (c, [w / total; CHANNELS])));
        return out;
    }
    let mut covered = [0.0; CHANNELS];
    for &(c, w) in site.iter().filter(|e| e.1 > 0.0) {
        let Some(windows) = patch(c) else { continue };
        let share = brought(windows, w);
        for (sum, s) in covered.iter_mut().zip(share) {
            *sum += s;
        }
        out.push((c, share));
    }
    for (_, share) in &mut out {
        for (s, sum) in share.iter_mut().zip(covered) {
            *s /= sum.max(1.0);
        }
    }
    let left = covered.map(|c: f32| 1.0 - c.min(1.0));
    out.extend(site.iter().filter(|e| e.1 > 0.0 && patch(e.0).is_none()).map(|&(c, w)| (c, left.map(|l| l * w / ground))));
    out
}
