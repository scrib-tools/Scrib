//! The life of a place around the ears: a campfire, the insects and frogs of a tropical night, the birds of the day. All
//! synthesised, no samples, as the rest of the sound. Only where the frame asks for it: an open beach (fauna 0, no fire)
//! stays as it was. A port of Swash `src/audio/dsp/nature.ts` at commit `3ff9796` (MIT), verbatim.

use super::spatial::{Cues, Pose, Spatializer, cues_for, make_cues};
use super::{BLOCK, Random, TAU, Wander, clamp, flush, follow_coef, lowpass_coef, noise_gain, smoothstep};

/// Overall level of the animals, and of the fire at 1 m.
const FAUNA_LEVEL: f64 = 0.03;
const FIRE_LEVEL: f64 = 0.12;

/// A source in a fixed direction around the head, `distance` metres off.
#[derive(Clone, Debug)]
struct Voice {
    cues: Cues,
    space: Spatializer,
    mono: [f64; BLOCK],
    azimuth: f64,
    elevation: f64,
}

impl Voice {
    fn new(rate: f64, azimuth: f64, elevation: f64) -> Self {
        Self { cues: make_cues(), space: Spatializer::new(rate), mono: [0.0; BLOCK], azimuth, elevation }
    }

    fn aim_at(&mut self, pose: &Pose) {
        let c = self.elevation.cos();
        let cues = &mut self.cues;
        cues.x = c * self.azimuth.cos();
        cues.y = self.elevation.sin();
        cues.z = c * self.azimuth.sin();
        cues_for(pose, cues);
        self.space.aim(cues);
    }

    /// Spatialises `mono` and adds it to the ears.
    fn out(&mut self, out_l: &mut [f64; BLOCK], out_r: &mut [f64; BLOCK]) {
        self.space.render(&self.mono, out_l, out_r);
        self.mono.fill(0.0);
    }
}

/// A field cricket: chirps of three or four pulses of a pure tone, with a rest between chirps.
#[derive(Clone, Debug)]
struct Cricket {
    phase: f64,
    clock: f64,
    pitch: f64,
    pulses: u32,
    period: f64,
    level: f64,
    rate: f64,
}

impl Cricket {
    fn new(rate: f64, rng: &mut Random) -> Self {
        let pitch = rng.range(3900.0, 5100.0);
        let pulses = if rng.next() < 0.5 { 3 } else { 4 };
        let period = rng.range(0.42, 0.85);
        let level = rng.range(0.4, 1.0);
        let clock = rng.next() * period;
        Self { phase: 0.0, clock, pitch, pulses, period, level, rate }
    }

    fn render(&mut self, into: &mut [f64; BLOCK], gain: f64, rng: &mut Random) {
        let step = 1.0 / self.rate;
        let w = (TAU * self.pitch) / self.rate;
        let g = gain * self.level;
        for n in 0..BLOCK {
            self.clock += step;
            if self.clock >= self.period {
                self.clock -= self.period * rng.range(0.96, 1.04);
            }
            // Pulses of 17 ms, 32 ms apart, each a raised cosine.
            let k = self.clock / 0.032;
            let i = k.floor();
            let f = (k - i) * (0.032 / 0.017);
            let env = if i >= 0.0 && (i as u32) < self.pulses && f < 1.0 { 0.5 - 0.5 * (TAU * f).cos() } else { 0.0 };
            self.phase += w * (1.0 + 0.004 * env);
            if self.phase > TAU {
                self.phase -= TAU;
            }
            into[n] += g * env * self.phase.sin();
        }
    }
}

/// A tree cricket: a steady trill, a tone near 2.8 kHz switched on and off fifty times a second, swelling slowly.
#[derive(Clone, Debug)]
struct Trill {
    phase: f64,
    am: f64,
    swell: Wander,
    rate: f64,
    pitch: f64,
}

impl Trill {
    fn new(rate: f64, pitch: f64, block_rate: f64) -> Self {
        Self { phase: 0.0, am: 0.0, swell: Wander::new(4.0, block_rate), rate, pitch }
    }

    fn render(&mut self, into: &mut [f64; BLOCK], gain: f64, rng: &mut Random) {
        self.swell.step(rng);
        let g = gain * clamp(0.6 + 0.35 * self.swell.value, 0.1, 1.2);
        let w = (TAU * self.pitch) / self.rate;
        let wa = (TAU * 48.0) / self.rate;
        for n in 0..BLOCK {
            self.phase += w;
            if self.phase > TAU {
                self.phase -= TAU;
            }
            self.am += wa;
            if self.am > TAU {
                self.am -= TAU;
            }
            let pulse = 0.0f64.max(self.am.sin());
            into[n] += g * pulse * pulse * self.phase.sin();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallKind {
    Frog,
    Dove,
    Bird,
}

#[derive(Clone, Copy, Debug)]
struct Note {
    start: f64,
    length: f64,
    from: f64,
    to: f64,
    level: f64,
    harmonic: f64,
}

/// One call at a time: a frog's peeps by night, a dove's coo or a small bird's twitter by day.
#[derive(Clone, Debug)]
struct Caller {
    voice: Voice,
    notes: Vec<Note>,
    time: f64,
    rest: f64,
    phase: f64,
    distance: f64,
    rate: f64,
    kind: CallKind,
}

impl Caller {
    fn new(rate: f64, kind: CallKind, rng: &mut Random) -> Self {
        Self {
            voice: Voice::new(rate, 0.0, 0.05),
            notes: Vec::new(),
            time: 0.0,
            rest: rng.range(0.5, 6.0),
            phase: 0.0,
            distance: 20.0,
            rate,
            kind,
        }
    }

    fn compose(&mut self, rng: &mut Random) {
        if self.kind == CallKind::Dove {
            // A soft, low "hoo, hoo-hoo-ooo", falling a little at the end.
            self.distance = rng.range(14.0, 35.0);
            let base = rng.range(430.0, 560.0);
            let mut t = 0.0;
            let pattern = [0.35, 0.2, 0.2, 0.55];
            for (i, length) in pattern.iter().enumerate() {
                self.notes.push(Note {
                    start: t,
                    length: *length,
                    from: base * if i == 3 { 1.06 } else { 1.0 },
                    to: base * if i == 3 { 0.9 } else { 0.98 },
                    level: 1.0,
                    harmonic: 0.12,
                });
                t += length + if i == 0 { 0.32 } else { 0.08 };
            }
        } else if self.kind == CallKind::Bird {
            // A small bird: a run of quick notes, each a fast glide up or down.
            self.distance = rng.range(9.0, 30.0);
            let count = 4 + (rng.next() * 6.0).floor() as i32;
            let high = rng.range(3200.0, 5600.0);
            let mut t = 0.0;
            for _ in 0..count {
                let length = rng.range(0.035, 0.09);
                let up = rng.next() < 0.5;
                let f = high * rng.range(0.85, 1.1);
                let level = rng.range(0.4, 0.8);
                let gap = rng.range(0.04, 0.11);
                self.notes.push(Note {
                    start: t,
                    length,
                    from: if up { f * 0.75 } else { f * 1.15 },
                    to: if up { f * 1.1 } else { f * 0.8 },
                    level,
                    harmonic: 0.05,
                });
                t += length + gap;
            }
        } else {
            // A tree frog: a bout of short rising peeps.
            self.distance = rng.range(10.0, 30.0);
            let count = 2 + (rng.next() * 5.0).floor() as i32;
            let f = rng.range(2000.0, 2700.0);
            let mut t = 0.0;
            for _ in 0..count {
                self.notes.push(Note { start: t, length: 0.1, from: f * 0.82, to: f, level: 0.7, harmonic: 0.25 });
                t += rng.range(0.25, 0.4);
            }
        }
    }

    /// `gain` 0 lets the current call finish and starts no new one.
    fn render(&mut self, pose: &Pose, gain: f64, rng: &mut Random) -> bool {
        let step = BLOCK as f64 / self.rate;
        if self.notes.is_empty() {
            self.rest -= step;
            if self.rest > 0.0 || gain <= 0.001 {
                return false;
            }
            self.compose(rng);
            self.voice.azimuth = rng.range(0.0, TAU);
            self.voice.elevation = if self.kind == CallKind::Frog { 0.02 } else { rng.range(0.1, 0.45) };
            self.voice.space.snap();
        }
        self.voice.aim_at(pose);
        let level = (gain * if self.kind == CallKind::Frog { 6.0 } else { 11.0 }) / self.distance.max(3.0);
        let dt = 1.0 / self.rate;
        let mut alive = false;
        for n in 0..BLOCK {
            let t = self.time + n as f64 * dt;
            let mut x = 0.0;
            for note in &self.notes {
                let u = (t - note.start) / note.length;
                if !(0.0..1.0).contains(&u) {
                    continue;
                }
                alive = true;
                let env = (std::f64::consts::PI * (u * 4.0).min(1.0)).sin() * if u < 0.25 { 1.0 } else { (1.0 - (u - 0.25) / 0.75).powf(0.7) };
                let f = note.from + (note.to - note.from) * u;
                self.phase += (TAU * f) / self.rate;
                x += note.level * env * (self.phase.sin() + note.harmonic * (2.0 * self.phase).sin());
                break;
            }
            self.voice.mono[n] = x * level;
        }
        self.time += step;
        let end = self.notes.last().map_or(0.0, |n| n.start + n.length);
        if self.time > end {
            self.notes.clear();
            self.time = 0.0;
            self.rest = match self.kind {
                CallKind::Dove => rng.range(6.0, 16.0),
                CallKind::Bird => rng.range(2.5, 9.0),
                CallKind::Frog => rng.range(1.5, 7.0),
            };
        }
        alive || !self.notes.is_empty()
    }
}

/// The campfire: roar, crackles, pops and hisses, mono, placed at the fire.
#[derive(Clone, Debug)]
struct Fire {
    voice: Voice,
    roar1: f64,
    roar2: f64,
    crack: f64,
    crack_lp: f64,
    hiss: f64,
    hiss_lp: f64,
    pop: f64,
    pop_phase: f64,
    pop_pitch: f64,
    seed: i32,
    breath: Wander,
    k_roar1: f64,
    k_roar2: f64,
    k_crack: f64,
    k_hiss: f64,
    density: f64,
    rate: f64,
}

impl Fire {
    fn new(rate: f64, rng: &mut Random) -> Self {
        Self {
            voice: Voice::new(rate, 0.0, 0.05),
            roar1: 0.0,
            roar2: 0.0,
            crack: 0.0,
            crack_lp: 0.0,
            hiss: 0.0,
            hiss_lp: 0.0,
            pop: 0.0,
            pop_phase: 0.0,
            pop_pitch: 300.0,
            seed: rng.int(),
            breath: Wander::new(1.2, rate / BLOCK as f64),
            k_roar1: lowpass_coef(120.0, rate),
            k_roar2: lowpass_coef(420.0, rate),
            k_crack: lowpass_coef(1800.0, rate),
            k_hiss: lowpass_coef(5000.0, rate),
            density: noise_gain(rate),
            rate,
        }
    }

    fn render(&mut self, pose: &Pose, x: f64, y: f64, z: f64, strength: f64, rng: &mut Random) {
        let (dx, dy, dz) = (x - pose.x, y - pose.y, z - pose.z);
        let d = 0.6f64.max((dx * dx + dy * dy + dz * dz).sqrt());
        {
            let v = &mut self.voice;
            v.cues.x = dx / d;
            v.cues.y = dy / d;
            v.cues.z = dz / d;
            cues_for(pose, &mut v.cues);
            v.space.aim(&v.cues);
        }
        self.breath.step(rng);
        let level = (FIRE_LEVEL * strength) / d;
        let roar = level * 0.55 * clamp(1.0 + 0.35 * self.breath.value, 0.3, 1.8) * self.density;
        // Crackles: a few dozen a second at full fire, their sizes spread wide; pops and hisses now and then.
        let per_sample = (18.0 * strength) / self.rate;
        let pop_chance = (0.35 * strength * BLOCK as f64) / self.rate;
        if rng.next() < pop_chance {
            self.pop = level * rng.range(0.4, 1.0);
            self.pop_pitch = rng.range(180.0, 420.0);
        }
        if rng.next() < pop_chance * 0.5 {
            self.hiss = level * rng.range(0.1, 0.25);
        }
        let crack_decay = (-1.0 / (0.0016 * self.rate)).exp();
        let pop_decay = (-1.0 / (0.012 * self.rate)).exp();
        let hiss_decay = (-1.0 / (0.5 * self.rate)).exp();
        let (mut roar1, mut roar2, mut crack, mut crack_lp, mut hiss, mut hiss_lp, mut pop, mut pop_phase, mut seed) =
            (self.roar1, self.roar2, self.crack, self.crack_lp, self.hiss, self.hiss_lp, self.pop, self.pop_phase, self.seed);
        let (k_roar1, k_roar2, k_crack, k_hiss) = (self.k_roar1, self.k_roar2, self.k_crack, self.k_hiss);
        let w_pop = (TAU * self.pop_pitch) / self.rate;
        let mono = &mut self.voice.mono;
        for n in 0..BLOCK {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let white = f64::from(seed) * 4.656612873077393e-10;
            roar1 += k_roar1 * (white - roar1);
            roar2 += k_roar2 * (white - roar2);
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            if f64::from(seed as u32) / 4294967296.0 < per_sample {
                let u = rng.next();
                let sign = if rng.next() < 0.5 { 1.0 } else { -1.0 };
                crack += level * 2.2 * u * u * u * sign;
            }
            crack *= crack_decay;
            // A click rings briefly in the wood: bright, with the lowest part taken out.
            crack_lp += k_crack * (crack * white - crack_lp);
            let click = crack * white - crack_lp;
            pop_phase += w_pop;
            pop *= pop_decay;
            hiss *= hiss_decay;
            hiss_lp += k_hiss * (white - hiss_lp);
            mono[n] = roar * (3.2 * roar1 + 0.8 * roar2) + click + pop * pop_phase.sin() * 1.5 + hiss * (white - hiss_lp);
        }
        self.roar1 = flush(roar1);
        self.roar2 = flush(roar2);
        self.crack = flush(crack);
        self.crack_lp = flush(crack_lp);
        self.hiss = flush(hiss);
        self.hiss_lp = flush(hiss_lp);
        self.pop = flush(pop);
        self.pop_phase = pop_phase % TAU;
        self.seed = seed;
    }
}

#[derive(Clone, Debug)]
pub struct Nature {
    pub gain: f64,
    pub daylight: f64,
    pub fauna: f64,
    pub fire_x: f64,
    pub fire_y: f64,
    pub fire_z: f64,
    pub fire: f64,
    /// Metres to the waterline, positive inland: out on the water the wood falls back.
    pub shore: f64,
    rng: Random,
    crickets: Vec<(Voice, Cricket)>,
    trills: Vec<(Voice, Trill)>,
    callers: Vec<Caller>,
    fire_sound: Fire,
    follow: f64,
    night: f64,
    day: f64,
    near: f64,
    bed_l: f64,
    bed_r: f64,
    bed2_l: f64,
    bed2_r: f64,
    k_bed: f64,
    bed_swell: Wander,
    density: f64,
}

impl Nature {
    pub fn new(rate: f64, rng: Random) -> Self {
        let block_rate = rate / BLOCK as f64;
        let mut rng = rng;
        let mut crickets = Vec::with_capacity(6);
        for i in 0..6 {
            let azimuth = (i as f64 / 6.0) * TAU + rng.range(-0.3, 0.3);
            let voice = Voice::new(rate, azimuth, 0.02);
            let cricket = Cricket::new(rate, &mut rng);
            crickets.push((voice, cricket));
        }
        let mut trills = Vec::with_capacity(2);
        for (a, f) in [(0.7, 2750.0), (3.9, 2950.0)] {
            trills.push((Voice::new(rate, a, 0.15), Trill::new(rate, f, block_rate)));
        }
        let callers = vec![
            Caller::new(rate, CallKind::Frog, &mut rng),
            Caller::new(rate, CallKind::Frog, &mut rng),
            Caller::new(rate, CallKind::Dove, &mut rng),
            Caller::new(rate, CallKind::Bird, &mut rng),
            Caller::new(rate, CallKind::Bird, &mut rng),
        ];
        let fire_sound = Fire::new(rate, &mut rng);
        Self {
            gain: 1.0,
            daylight: 1.0,
            fauna: 0.0,
            fire_x: 0.0,
            fire_y: 0.0,
            fire_z: 0.0,
            fire: 0.0,
            shore: 10.0,
            rng,
            crickets,
            trills,
            callers,
            fire_sound,
            follow: follow_coef(1.5, block_rate),
            night: 0.0,
            day: 0.0,
            near: 0.0,
            bed_l: 0.0,
            bed_r: 0.0,
            bed2_l: 0.0,
            bed2_r: 0.0,
            k_bed: lowpass_coef(5200.0, rate),
            bed_swell: Wander::new(6.0, block_rate),
            density: noise_gain(rate),
        }
    }

    /// `exposure` is 1 in the open air, 0 under water.
    pub fn render(&mut self, pose: &Pose, exposure: f64, out_l: &mut [f64; BLOCK], out_r: &mut [f64; BLOCK]) {
        let k = self.follow;
        // The wood is loudest at the back of the beach and fades over the water.
        let near = smoothstep(-45.0, 4.0, self.shore);
        self.near += (near - self.near) * k;
        let life = self.fauna * self.gain * exposure * (0.25 + 0.75 * self.near);
        self.night += (smoothstep(0.55, 0.1, self.daylight) - self.night) * k;
        self.day += (smoothstep(0.25, 0.8, self.daylight) - self.day) * k;
        let night = life * self.night;
        let day = life * self.day;

        if night > 1e-4 {
            for (voice, cricket) in &mut self.crickets {
                voice.aim_at(pose);
                cricket.render(&mut voice.mono, FAUNA_LEVEL * 0.55 * night, &mut self.rng);
                voice.out(out_l, out_r);
            }
            for (voice, trill) in &mut self.trills {
                voice.aim_at(pose);
                trill.render(&mut voice.mono, FAUNA_LEVEL * 0.22 * night, &mut self.rng);
                voice.out(out_l, out_r);
            }
            // The chorus of the whole island, far off: a hiss around 4 to 5 kHz that breathes slowly.
            self.bed_swell.step(&mut self.rng);
            let g = FAUNA_LEVEL * 0.35 * night * clamp(1.0 + 0.3 * self.bed_swell.value, 0.4, 1.6) * self.density;
            let (mut bed_l, mut bed_r, mut bed2_l, mut bed2_r) = (self.bed_l, self.bed_r, self.bed2_l, self.bed2_r);
            let kb = self.k_bed;
            let mut s1 = self.rng.int();
            let mut s2 = self.rng.int();
            for n in 0..BLOCK {
                s1 = s1.wrapping_mul(1664525).wrapping_add(1013904223);
                s2 = s2.wrapping_mul(1664525).wrapping_add(1013904223);
                let a = f64::from(s1) * 4.656612873077393e-10;
                let b = f64::from(s2) * 4.656612873077393e-10;
                bed_l += kb * (a - bed_l);
                bed2_l += kb * (bed_l - bed2_l);
                bed_r += kb * (b - bed_r);
                bed2_r += kb * (bed_r - bed2_r);
                // A band: the lowpassed noise minus its own smoother copy.
                out_l[n] += g * (bed_l - bed2_l) * 2.5;
                out_r[n] += g * (bed_r - bed2_r) * 2.5;
            }
            self.bed_l = flush(bed_l);
            self.bed_r = flush(bed_r);
            self.bed2_l = flush(bed2_l);
            self.bed2_r = flush(bed2_r);
        }
        for i in 0..self.callers.len() {
            let gain = if i == 0 || i == 1 { night } else { day * if i == 2 { 1.0 } else { 0.7 } };
            let caller = &mut self.callers[i];
            if caller.render(pose, FAUNA_LEVEL * gain, &mut self.rng) {
                caller.voice.out(out_l, out_r);
            }
        }
        if self.fire > 1e-3 {
            let (fx, fy, fz, strength) = (self.fire_x, self.fire_y, self.fire_z, self.fire * self.gain * exposure);
            self.fire_sound.render(pose, fx, fy, fz, strength, &mut self.rng);
            self.fire_sound.voice.out(out_l, out_r);
        }
    }
}
