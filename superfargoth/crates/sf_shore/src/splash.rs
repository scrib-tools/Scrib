//! Splash planning on the CPU: turns bursts into the GPU's orders and sheets.
//!
//! A port of Swash `src/render/spray/splash.ts` and the crown helpers of `src/physics/splash.ts` at commit `3ff9796`
//! (MIT, Copyright (c) 2026 Zicore; `superfargoth/THIRD_PARTY_NOTICES.md` "Swash"), verbatim. The GPU only knows single
//! orders ("so many drops, like this, now"); [`Splashes`] turns a stone hitting the water into the sequence that is seen
//! in slow motion: a crown that shoots up and tears, then the cavity closes and a jet rises. Orders are `ORDER_FLOATS`
//! (28) floats each, sheets `SHEET_FLOATS` (20); the layouts are the `SprayOrder` / `SpraySheet` structs of
//! `shore_spray_sim.wesl` / `shore_spray_drops.wesl`.

use crate::GRAVITY;

/// Radius of the rising column relative to the stone (`splash.ts:8`).
const JET_RADIUS: f64 = 0.24; // tunables: const (shape of the jet, splash.ts)
/// Floats per order (`splash.ts:12`).
pub const ORDER_FLOATS: usize = 28;
/// Most orders in one frame (`splash.ts:13`).
pub const MAX_ORDERS: usize = 96; // tunables: const (capacity: orders in the frame buffer)
/// Floats per sheet (`splash.ts:15`).
pub const SHEET_FLOATS: usize = 20;
/// Most sheets in one frame (`splash.ts:16`).
pub const MAX_SHEETS: usize = 24; // tunables: const (capacity: sheets in the frame buffer)
/// Must match the constants in `shore_spray_sim.wesl` (`splash.ts:10-11`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Order {
    Crown = 0,
    Jet = 1,
    Fan = 2,
    Drip = 3,
    Sand = 4,
    Mist = 5,
    Veil = 6,
    Sheaf = 7,
    Heap = 8,
}
/// Bursts with at least this share of a full crown's drops are objects hitting the water (`splash.ts:57`).
const FULL_SPLASH: f64 = 0.13; // tunables: const (a threshold of splash.ts, not a trade-off)
/// Seconds over which most of a burst leaves (`splash.ts:59`).
const RELEASE_SPLASH: f64 = 0.04; // tunables: const (splash.ts)
const RELEASE_SAND: f64 = 0.05; // tunables: const (splash.ts)
const RELEASE_DRIP: f64 = 0.15; // tunables: const (splash.ts)
const RELEASE_SHEAF: f64 = 0.0; // tunables: const (splash.ts)
/// Share of a sheaf's particles that are clouds, dry and damp (`splash.ts:64`).
const SHEAF_CLOUDS: [f64; 2] = [0.3, 0.12]; // tunables: const (splash.ts)
/// Optical grain radius, m: single grains dry, crumbs damp (`splash.ts:65`).
const OPTICAL_GRAIN: [f64; 2] = [0.00025, 0.0015]; // tunables: const (splash.ts)
/// Bulk sand is this share grains (`splash.ts:67`).
const SOLID: f64 = 0.6; // tunables: const (splash.ts)
/// Of the particles of the sand in the hand this share are single grains or crumbs, dry and damp (`splash.ts:69`).
const HEAP_GRAINS: [f64; 2] = [0.3, 0.35]; // tunables: const (splash.ts)

/// Seconds until the cavity behind a stone closes, for the jet of spray (`src/physics/splash.ts:11`).
#[must_use]
pub fn collapse_time(radius: f64) -> f64 {
    2.06 * (radius / GRAVITY).sqrt()
}

/// Drops that a stone of this radius throws up when its crown leaves with `speed` (`src/physics/splash.ts:14-17`).
#[must_use]
pub fn crown_drops(radius: f64, speed: f64) -> f64 {
    let impact = ((speed - 0.25) / 0.62).max(0.2);
    (900.0 * (radius / 0.075).powf(if radius < 0.075 { 1.05 } else { 1.3 }) * (impact / 5.0).powf(1.2)).clamp(14.0, 6000.0)
}

/// What a burst is (`src/app/contracts.ts:199-227`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BurstKind {
    Splash,
    Drip,
    Sand,
    Sheaf,
    Heap,
}

/// A burst of spray ordered by the game or the physics (`src/app/contracts.ts:199-227`).
#[derive(Clone, Debug, PartialEq)]
pub struct SprayBurst {
    pub kind: BurstKind,
    pub position: [f32; 3],
    /// Main direction, unit length.
    pub direction: [f32; 3],
    /// m/s.
    pub speed: f32,
    /// 0 = jet, 1 = half sphere.
    pub spread: f32,
    pub count: f32,
    /// Typical drop radius, m.
    pub size: f32,
    /// Radius of the emitting ring or disc, m.
    pub radius: f32,
    /// Seconds over which most of a small burst leaves; each kind has its own when not given.
    pub release: Option<f32>,
    /// Sand: dry sand torn apart in the air (a thrown handful).
    pub dust: bool,
    /// Sheaf: m^3 of sand in it.
    pub volume: Option<f32>,
    /// Sand and sheaf: moisture of the sand, 0..1.
    pub moisture: Option<f32>,
    /// Heap: 0..1, the same for the same handful every frame.
    pub seed: Option<f32>,
    /// Heap: the sand in the hand, whose grains keep turning over.
    pub held: bool,
    /// Sheaf: crumbs a damp lump loses on the way, seen as crumbs rather than clouds.
    pub crumbs: bool,
}

impl SprayBurst {
    /// A burst of `kind` at `position`, directed `direction` (unit) at `speed`, `count` drops of `size` m from a
    /// `radius` m ring, spread `spread` (0 jet .. 1 half sphere).
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(kind: BurstKind, position: [f32; 3], direction: [f32; 3], speed: f32, spread: f32, count: f32, size: f32, radius: f32) -> Self {
        Self {
            kind, position, direction, speed, spread, count, size, radius,
            release: None, dust: false, volume: None, moisture: None, seed: None, held: false, crumbs: false,
        }
    }
}

/// Water running off something that was lifted out (`splash.ts:23-36`). Call every frame with the seconds since it left
/// the water; `None` means that nothing falls in this frame.
#[must_use]
pub fn drip_burst(position: [f32; 3], velocity: [f32; 3], radius: f64, since: f64, dt: f64, random: impl FnOnce() -> f64) -> Option<SprayBurst> {
    let area = (radius / 0.1).powf(1.6);
    let rate = area * (1150.0 * (-since / 0.16).exp() + 110.0 * (-since / 0.9).exp() + 9.0 * (-since / 6.0).exp());
    let count = (rate * dt + random()).floor();
    if count < 1.0 {
        return None;
    }
    let speed = (f64::from(velocity[0]).powi(2) + f64::from(velocity[1]).powi(2) + f64::from(velocity[2]).powi(2)).sqrt();
    let direction = if speed > 0.02 {
        [f64::from(velocity[0]) / speed, f64::from(velocity[1]) / speed, f64::from(velocity[2]) / speed]
    } else {
        [0.0, -1.0, 0.0]
    };
    Some(SprayBurst::new(
        BurstKind::Drip,
        position,
        [direction[0] as f32, direction[1] as f32, direction[2] as f32],
        speed.max(0.02) as f32,
        (1.0 - since / 0.9).clamp(0.0, 0.85) as f32,
        count as f32,
        0.0025,
        radius as f32,
    ))
}

/// Emission times 0..1 of the parcels whose age lies between `young` and `old` (`splash.ts:39-43`).
fn window_of(age: f64, duration: f64, young: f64, old: f64) -> Option<[f64; 2]> {
    let from = ((age - old) / duration).clamp(0.0, 1.0);
    let to = ((age - young) / duration).clamp(0.0, 1.0);
    (to > from).then_some([from, to])
}

#[derive(Clone, Debug)]
struct Splash {
    seed: f64,
    age: f64,
    burst: SprayBurst,
    eject: f64,
    fingers: f64,
    low: f64,
    high: f64,
    drift: [f64; 2],
    sheet: f64,
    jet_start: f64,
    jet_speed: f64,
    jet_time: f64,
    jet_life: f64,
    tilt: [f64; 2],
    end: f64,
    owed_crown: f64,
    owed_jet: f64,
    owed_fine: f64,
    owed_veil: f64,
}

#[derive(Clone, Debug)]
struct Puff {
    age: f64,
    time: f64,
    owed: f64,
    burst: SprayBurst,
    seed: f64,
}

/// A deterministic stand-in for `Math.random` until the host sets its own (seeded xorshift64*).
fn default_random() -> impl FnMut() -> f64 + Send + Sync {
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    move || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let x = state.wrapping_mul(0x2545_f491_4f6c_dd1d);
        ((x >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

/// Plans splashes over time (`splash.ts:71-262`).
pub struct Splashes {
    /// `MAX_ORDERS * ORDER_FLOATS` floats.
    pub orders: Vec<f32>,
    pub order_count: usize,
    /// Particles ordered in this frame.
    pub total: u32,
    /// `MAX_SHEETS * SHEET_FLOATS` floats.
    pub sheets: Vec<f32>,
    pub sheet_count: usize,
    /// Sheaves of sand ordered in this frame.
    pub sheaves: u32,
    random: Box<dyn FnMut() -> f64 + Send + Sync>,
    active: Vec<Splash>,
    puffs: Vec<Puff>,
    /// Sand in the hand, for this frame only.
    heaps: Vec<SprayBurst>,
    limit: u32,
}

impl Splashes {
    /// A planner with at most `limit` particles in one frame (`splash.ts:93`).
    #[must_use]
    pub fn new(limit: f64) -> Self {
        let limit = limit.max(0.0);
        Self {
            orders: vec![0.0; MAX_ORDERS * ORDER_FLOATS],
            order_count: 0,
            total: 0,
            sheets: vec![0.0; MAX_SHEETS * SHEET_FLOATS],
            sheet_count: 0,
            sheaves: 0,
            random: Box::new(default_random()),
            active: Vec::new(),
            puffs: Vec::new(),
            heaps: Vec::new(),
            limit: limit as u32,
        }
    }

    /// Replaces the random source (`setRandom`, `splash.ts:175`).
    pub fn set_random(&mut self, random: impl FnMut() -> f64 + Send + Sync + 'static) {
        self.random = Box::new(random);
    }

    fn rnd(&mut self) -> f64 {
        (self.random)()
    }

    /// True while anything is still owed (`busy`, `splash.ts:190`).
    #[must_use]
    pub fn busy(&self) -> bool {
        !self.active.is_empty() || !self.puffs.is_empty()
    }

    /// Removes everything (`clear`, `splash.ts:194`).
    pub fn clear(&mut self) {
        self.active.clear();
        self.puffs.clear();
        self.heaps.clear();
        self.order_count = 0;
        self.total = 0;
        self.sheet_count = 0;
        self.sheaves = 0;
    }

    /// Adds a burst (`add`, `splash.ts:196-211`).
    pub fn add(&mut self, b: SprayBurst) {
        if b.count <= 0.0 {
            return;
        }
        if b.kind == BurstKind::Heap {
            self.heaps.push(b);
            return;
        }
        let seed = self.rnd();
        if b.kind == BurstKind::Splash && b.radius >= 0.004 {
            let near = |s: &Splash| -> bool {
                let dx = f64::from(s.burst.position[0] - b.position[0]);
                let dz = f64::from(s.burst.position[2] - b.position[2]);
                s.age < 0.2 && (dx * dx + dz * dz).sqrt() < 2.0 * f64::from(s.burst.radius) + 0.1
            };
            if b.spread < 0.25 && self.active.iter().any(near) {
                return;
            }
            let full = crown_drops(f64::from(b.radius), f64::from(b.speed));
            if b.spread >= 0.25 && f64::from(b.count) >= FULL_SPLASH * full {
                let mut b = b;
                b.count = f64::from(b.count).max(full) as f32;
                self.start(b, seed);
                return;
            }
        }
        let time = b.release.map_or_else(
            || match b.kind {
                BurstKind::Splash => RELEASE_SPLASH,
                BurstKind::Sand => RELEASE_SAND,
                BurstKind::Drip => RELEASE_DRIP,
                BurstKind::Sheaf => RELEASE_SHEAF,
                BurstKind::Heap => 0.0,
            },
            f64::from,
        );
        self.puffs.push(Puff { age: 0.0, time, owed: 0.0, burst: b, seed });
    }

    fn start(&mut self, b: SprayBurst, seed: f64) {
        let r = f64::from(b.radius);
        let speed = f64::from(b.speed);
        let eject = ((4.2 * r) / speed.max(0.3)).clamp(0.04, 0.34);
        let up = f64::from(b.direction[1]).max(0.2);
        let impact = speed / 0.62;
        let jet_time = 1.5 * (r / GRAVITY).sqrt();
        let jet_speed = 1.3 * (GRAVITY * r).sqrt() * ((impact * impact) / (GRAVITY * r)).max(1.0).powf(0.26);
        let jet_life = jet_time + (0.95 * jet_speed) / GRAVITY + 0.08;
        let drift = [f64::from(b.direction[0]) / up * speed * 0.8, f64::from(b.direction[2]) / up * speed * 0.8];
        let fingers = (8.0 + 34.0 * r + 1.5 * speed).clamp(8.0, 24.0).round();
        let low = 0.94 + 0.10 * self.rnd();
        let high = 1.30 + 0.06 * self.rnd();
        let sheet = ((6.0 * r) / speed.max(0.3)).clamp(0.045, 0.075 + 0.75 * (r / GRAVITY).sqrt());
        let jet_start = collapse_time(r);
        let tilt = [drift[0] * 0.35 + (seed * 50.0).sin() * 0.06 * jet_speed, drift[1] * 0.35 + (seed * 50.0).cos() * 0.06 * jet_speed];
        let end = collapse_time(r) + jet_life;
        self.active.push(Splash {
            seed, age: 0.0, burst: b, eject, fingers, low, high, drift, sheet, jet_start, jet_speed, jet_time, jet_life, tilt, end,
            owed_crown: 0.0, owed_jet: 0.0, owed_fine: 0.0, owed_veil: 0.0,
        });
    }

    /// Advances by `dt` and fills `orders` and `sheets` (`collect`, `splash.ts:140-153`).
    pub fn collect(&mut self, dt: f64) {
        self.order_count = 0;
        self.total = 0;
        self.sheet_count = 0;
        self.sheaves = 0;
        // The sand in the hand first: it is drawn every frame, and nothing else may crowd it out.
        let heaps = std::mem::take(&mut self.heaps);
        for b in &heaps {
            self.heap(b, dt);
        }
        let mut active = std::mem::take(&mut self.active);
        for s in &mut active {
            self.splash(s, dt);
        }
        let mut puffs = std::mem::take(&mut self.puffs);
        for p in &mut puffs {
            self.puff(p, dt);
        }
        active.retain(|s| s.age < s.end.max(s.eject + s.sheet));
        puffs.retain(|p| p.age < 6.0 * p.time);
        self.active = active;
        self.puffs = puffs;
    }

    fn order(&mut self, count: f64, v: &[f32; ORDER_FLOATS]) -> bool {
        let n = count.floor().min(f64::from(self.limit.saturating_sub(self.total)));
        if n < 1.0 || self.order_count >= MAX_ORDERS {
            return false;
        }
        let o = self.order_count * ORDER_FLOATS;
        self.orders[o..o + ORDER_FLOATS].copy_from_slice(v);
        self.orders[o + 12] = self.total as f32;
        self.orders[o + 13] = n as f32;
        self.total += n as u32;
        self.order_count += 1;
        true
    }

    #[allow(clippy::too_many_lines)]
    fn splash(&mut self, s: &mut Splash, dt: f64) {
        let b = s.burst.clone();
        let p = b.position;
        let r = f64::from(b.radius);
        let speed_f = f64::from(b.speed);
        let before = s.age;
        s.age += dt;
        let shape = [1.05 * r, speed_f, s.eject, s.fingers];
        let angles = [s.low, s.high, 0.34, s.seed];

        // Drops are torn from the sheet while it ages, the rim first.
        if let Some(torn) = window_of(s.age, s.eject, 0.25 * s.sheet, 0.95 * s.sheet) {
            s.owed_crown += (f64::from(b.count) * 0.70 * dt) / (s.eject + 0.7 * s.sheet);
            let n = s.owed_crown.floor();
            s.owed_crown -= n;
            let v = [
                p[0], p[1], p[2], b.radius, 0.0, 1.0, 0.0, torn[1] as f32,
                1.0, b.size, 0.28, Order::Crown as u32 as f32, 0.0, 0.0, s.seed as f32, dt as f32,
                shape[0] as f32, shape[1] as f32, shape[2] as f32, shape[3] as f32,
                angles[0] as f32, angles[1] as f32, angles[2] as f32, angles[3] as f32,
                s.drift[0] as f32, s.drift[1] as f32, s.age as f32, torn[0] as f32,
            ];
            self.order(n, &v);
        }
        // Scraps of the film give a big splash its white body.
        if let Some(scraps) = window_of(s.age, s.eject, 0.05 * s.sheet, 0.8 * s.sheet) {
            s.owed_veil += (f64::from(b.count) * 0.075 * dt) / (s.eject + 0.75 * s.sheet);
            let n = s.owed_veil.floor();
            s.owed_veil -= n;
            let v = [
                p[0], p[1], p[2], b.radius, 0.0, 1.0, 0.0, scraps[1] as f32,
                (0.16 + 0.5 * (r / GRAVITY).sqrt() * (speed_f / 3.0).sqrt()) as f32, (0.012 + 0.22 * r) as f32, 0.6, Order::Veil as u32 as f32,
                0.0, 0.0, (s.seed + 0.13) as f32, dt as f32,
                shape[0] as f32, shape[1] as f32, shape[2] as f32, shape[3] as f32,
                angles[0] as f32, angles[1] as f32, angles[2] as f32, angles[3] as f32,
                s.drift[0] as f32, s.drift[1] as f32, s.age as f32, scraps[0] as f32,
            ];
            self.order(n, &v);
        }
        let fling = dt.min((0.5 * s.eject - before).max(0.0)) / (0.5 * s.eject);
        if fling > 0.0 {
            // Fine drops shoot out in the very first moment, flat and fast.
            s.owed_fine += f64::from(b.count) * 0.18 * fling;
            let fine = s.owed_fine.floor();
            s.owed_fine -= fine;
            let v = [
                p[0], p[1] + 0.2 * b.radius, p[2], b.radius, 0.0, 1.0, 0.0, b.speed * 1.1,
                0.66, b.size * 0.45, 0.2, Order::Fan as u32 as f32, 0.0, 0.0, (s.seed + 0.31) as f32, dt as f32,
                0.0, 0.0, r as f32, 0.0, 0.0, 0.0, 0.0, 0.0,
                s.drift[0] as f32, s.drift[1] as f32, s.age as f32, 0.0,
            ];
            self.order(fine, &v);
            if before == 0.0 && speed_f > 1.8 && r > 0.03 {
                let puffs = (r * speed_f * 14.0).round().clamp(2.0, 14.0);
                let v = [
                    p[0], p[1] + (0.6 * r) as f32, p[2], (0.9 * r) as f32, 0.0, 1.0, 0.0, (speed_f * 0.62) as f32,
                    0.55, (0.45 * r + 0.03) as f32, 0.0, Order::Mist as u32 as f32, 0.0, 0.0, (s.seed + 0.57) as f32, dt as f32,
                    0.08, 0.0, r as f32, 0.0, 0.0, 0.0, 0.0, 0.0,
                    (s.drift[0] * 0.5) as f32, (s.drift[1] * 0.5) as f32, s.age as f32, 0.0,
                ];
                self.order(puffs, &v);
            }
        }

        let jet_age = s.age - s.jet_start;
        let column = [JET_RADIUS * r, s.jet_speed, s.jet_time, s.seed];
        let split = if jet_age > 0.0 { window_of(jet_age, s.jet_time, 0.35 * s.jet_life, 0.9 * s.jet_life) } else { None };
        if let Some(split) = split {
            s.owed_jet += (f64::from(b.count) * 0.22 * dt) / (0.6 * s.jet_life);
            let n = s.owed_jet.floor();
            s.owed_jet -= n;
            let v = [
                p[0], p[1] - (0.15 * r) as f32, p[2], 0.0, 0.0, 1.0, 0.0, split[1] as f32,
                0.0, (0.045 * r + 0.0008).clamp(0.0014, 0.009) as f32, 0.12, Order::Jet as u32 as f32,
                0.0, 0.0, (s.seed + 0.77) as f32, dt as f32,
                column[0] as f32, column[1] as f32, column[2] as f32, column[3] as f32,
                s.tilt[0] as f32, s.tilt[1] as f32, 0.0, 0.0,
                r as f32, 0.0, jet_age as f32, split[0] as f32,
            ];
            self.order(n, &v);
        }

        if self.sheet_count < MAX_SHEETS && s.age < s.eject + s.sheet {
            let o = self.sheet_count * SHEET_FLOATS;
            let vals = [
                p[0], p[1], p[2], s.sheet as f32, shape[0] as f32, shape[1] as f32, shape[2] as f32, shape[3] as f32,
                angles[0] as f32, angles[1] as f32, angles[2] as f32, angles[3] as f32, s.drift[0] as f32, s.drift[1] as f32, s.age as f32,
                1.0, 0.0, b.radius, 0.0, 0.0,
            ];
            self.sheets[o..o + SHEET_FLOATS].copy_from_slice(&vals);
            self.sheet_count += 1;
        }
        if self.sheet_count < MAX_SHEETS && jet_age > 0.0 && jet_age < s.jet_life {
            let o = self.sheet_count * SHEET_FLOATS;
            let vals = [
                p[0], p[1] - (0.15 * r) as f32, p[2], s.jet_life as f32, column[0] as f32, column[1] as f32, column[2] as f32, column[3] as f32,
                s.tilt[0] as f32, s.tilt[1] as f32, 0.0, s.seed as f32, 0.0, 0.0, jet_age as f32, 1.0, 1.0, b.radius, 0.0, 0.0,
            ];
            self.sheets[o..o + SHEET_FLOATS].copy_from_slice(&vals);
            self.sheet_count += 1;
        }
    }

    /// The sand in the hand or a damp lump for this frame (`splash.ts:230-239`).
    fn heap(&mut self, b: &SprayBurst, dt: f64) {
        let p = b.position;
        let d = b.direction;
        let m = f64::from(b.moisture.unwrap_or(0.0)).clamp(0.0, 1.0);
        let grains = HEAP_GRAINS[0] + (HEAP_GRAINS[1] - HEAP_GRAINS[0]) * ((m - 0.05) / 0.2).clamp(0.0, 1.0);
        let mut o = [0.0f32; ORDER_FLOATS];
        o[0] = p[0];
        o[1] = p[1];
        o[2] = p[2];
        o[3] = b.radius;
        o[4] = d[0];
        o[5] = d[1];
        o[6] = d[2];
        o[7] = b.speed;
        o[8] = b.size;
        o[9] = m as f32;
        o[10] = grains as f32;
        o[11] = Order::Heap as u32 as f32;
        o[14] = b.seed.unwrap_or(0.0);
        o[15] = dt as f32;
        o[16] = if b.held { 2.0 } else { 0.0 };
        self.order(f64::from(b.count), &o);
    }

    fn puff(&mut self, q: &mut Puff, dt: f64) {
        let b = q.burst.clone();
        let p = b.position;
        let d = b.direction;
        let r = f64::from(b.radius);
        let speed = f64::from(b.speed);
        let before = q.age;
        q.age += dt;
        let gone = |age: f64| if age >= 6.0 * q.time { 1.0 } else { 1.0 - (-age / q.time).exp() };
        q.owed += f64::from(b.count) * (gone(q.age) - gone(before));
        let count = (q.owed + 1e-3).floor();
        q.owed -= count;
        let place = [p[0], p[1], p[2], b.radius, d[0], d[1], d[2], b.speed];
        let spread = b.spread;
        let size = b.size;
        if b.kind == BurstKind::Drip {
            let mut o = [0.0f32; ORDER_FLOATS];
            o[0..8].copy_from_slice(&place);
            o[8] = spread;
            o[9] = size;
            o[10] = 0.0;
            o[11] = Order::Drip as u32 as f32;
            o[14] = q.seed as f32;
            o[15] = dt as f32;
            o[26] = q.age as f32;
            self.order(count, &o);
        } else if b.kind == BurstKind::Sand {
            // A grain of the burst stands for a pinch of sand: six grains, or crumbs where it is damp.
            let mut o = [0.0f32; ORDER_FLOATS];
            o[0..8].copy_from_slice(&place);
            o[8] = spread;
            o[9] = size;
            o[10] = b.moisture.unwrap_or(-1.0);
            o[11] = Order::Sand as u32 as f32;
            o[14] = q.seed as f32;
            o[15] = dt as f32;
            o[26] = q.age as f32;
            self.order((count * 6.0).min(1200.0), &o);
            if b.dust && before == 0.0 {
                // Its finest part hangs as a thin haze: a few wisps (mist marked as dust) left behind.
                let wisps = (f64::from(b.count) / 50.0).round().clamp(1.0, 4.0);
                let mut m = [0.0f32; ORDER_FLOATS];
                m[0] = p[0];
                m[1] = p[1];
                m[2] = p[2];
                m[3] = 0.6 * b.radius;
                m[4] = d[0];
                m[5] = d[1];
                m[6] = d[2];
                m[7] = (0.12 * speed) as f32;
                m[8] = 0.95;
                m[9] = (0.5 * r + 0.02) as f32;
                m[10] = 0.0;
                m[11] = Order::Mist as u32 as f32;
                m[14] = (q.seed + 0.41) as f32;
                m[15] = dt as f32;
                m[16] = 0.16;
                m[17] = 1.0;
                m[26] = q.age as f32;
                self.order(wisps, &m);
            }
        } else if b.kind == BurstKind::Sheaf {
            // All at once: the clouds and grains of one share of the sand.
            if before > 0.0 {
                return;
            }
            let m = f64::from(b.moisture.unwrap_or(0.0)).clamp(0.0, 1.0);
            let damp = ((m - 0.05) / 0.2).clamp(0.0, 1.0);
            let clouds = if b.crumbs { 0.0 } else { (f64::from(b.count) * (SHEAF_CLOUDS[0] + (SHEAF_CLOUDS[1] - SHEAF_CLOUDS[0]) * damp)).round().max(1.0) };
            let grain = OPTICAL_GRAIN[0] + (OPTICAL_GRAIN[1] - OPTICAL_GRAIN[0]) * ((m - 0.04) / 0.2).clamp(0.0, 1.0);
            let cover = if clouds > 0.0 { (0.75 * SOLID * f64::from(b.volume.unwrap_or(0.0))) / (grain * clouds) } else { 0.0 };
            let mut o = [0.0f32; ORDER_FLOATS];
            o[0..8].copy_from_slice(&place);
            o[8] = spread;
            o[9] = size;
            o[10] = m as f32;
            o[11] = Order::Sheaf as u32 as f32;
            o[14] = q.seed as f32;
            o[16] = cover as f32;
            o[17] = (clouds / f64::from(b.count)) as f32;
            if self.order(count, &o) {
                self.sheaves += 1;
            }
        } else {
            // Every sixth piece is a scrap of torn water, otherwise drops alone look like gravel.
            let mut o = [0.0f32; ORDER_FLOATS];
            o[0..8].copy_from_slice(&place);
            o[8] = spread;
            o[9] = size;
            o[10] = 0.3;
            o[11] = Order::Fan as u32 as f32;
            o[14] = q.seed as f32;
            o[15] = dt as f32;
            o[16] = 0.17;
            o[17] = (0.009 + 0.07 * r + 0.003 * speed).clamp(0.01, 0.06) as f32;
            o[26] = q.age as f32;
            o[27] = 0.0;
            self.order(count, &o);
        }
    }
}
