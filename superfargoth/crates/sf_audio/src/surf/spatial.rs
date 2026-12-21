//! Binaural rendering with a spherical head after Brown and Duda (1998): interaural time difference, a one-pole head
//! shadow per ear, and a tone split that darkens what is behind the listener and what is far away.
//! A port of Swash `src/audio/dsp/spatial.ts` at commit `3ff9796` (MIT), verbatim.

use super::{BLOCK, TAU, clamp, flush, follow_coef, js_round, lowpass_coef};

const HEAD_RADIUS: f64 = 0.0875; // tunables: const (physics: radius of an average head) // tunables: const (physics: radius of an average head)
const SPEED_OF_SOUND: f64 = 343.0; // tunables: const (physics: speed of sound in air) // tunables: const (physics: speed of sound in air)
const HEAD_SECONDS: f64 = HEAD_RADIUS / SPEED_OF_SOUND;
/// Corner of the head shadow filter, 2c/a in rad/s.
const SHADOW_HZ: f64 = (2.0 * SPEED_OF_SOUND) / HEAD_RADIUS / TAU; // tunables: const (maths: head shadow corner 2c/a) // tunables: const (maths: head shadow corner 2c/a)
/// Corners of the low/mid/high split used for the front/back cue and for distance.
const MID_HZ: f64 = 750.0;
const HIGH_HZ: f64 = 3200.0;

/// Smoothed head position and orientation.
#[derive(Clone, Debug)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Unit vector through the right ear.
    pub right_x: f64,
    pub right_z: f64,
    pub forward_x: f64,
    pub forward_y: f64,
    pub forward_z: f64,
    /// Horizontal and vertical movement in m/s.
    pub speed: f64,
    /// Counts cuts and teleports, so that others can forget what they learned about the old place.
    pub jumps: i32,
    yaw: f64,
    pitch: f64,
    target_yaw: f64,
    target_pitch: f64,
    tx: f64,
    ty: f64,
    tz: f64,
    fresh: bool,
    follow: f64,
    speed_follow: f64,
    rate: f64,
}

impl Pose {
    pub fn new(block_rate: f64) -> Self {
        Self {
            x: 0.0,
            y: 1.7,
            z: 0.0,
            right_x: 1.0,
            right_z: 0.0,
            forward_x: 0.0,
            forward_y: 0.0,
            forward_z: -1.0,
            speed: 0.0,
            jumps: 0,
            yaw: -std::f64::consts::FRAC_PI_2,
            pitch: 0.0,
            target_yaw: -std::f64::consts::FRAC_PI_2,
            target_pitch: 0.0,
            tx: 0.0,
            ty: 1.7,
            tz: 0.0,
            fresh: true,
            follow: follow_coef(0.022, block_rate),
            speed_follow: follow_coef(0.18, block_rate),
            rate: block_rate,
        }
    }

    pub fn set_target(&mut self, x: f64, y: f64, z: f64, fx: f64, fy: f64, fz: f64) {
        let horizontal = (fx * fx + fz * fz).sqrt();
        let length = (horizontal * horizontal + fy * fy).sqrt();
        // Looking straight down leaves the heading undefined; keep the last one.
        if horizontal > 0.02 * length && length > 0.0 {
            self.target_yaw = fz.atan2(fx);
        }
        if length > 0.0 {
            self.target_pitch = fy.atan2(horizontal);
        }
        let jump = (x - self.tx).abs() + (y - self.ty).abs() + (z - self.tz).abs();
        self.tx = x;
        self.ty = y;
        self.tz = z;
        if self.fresh || jump > 4.0 {
            self.x = x;
            self.y = y;
            self.z = z;
            self.jumps += 1;
            if self.fresh {
                self.yaw = self.target_yaw;
                self.pitch = self.target_pitch;
            }
            self.fresh = false;
        }
    }

    pub fn update(&mut self) {
        let k = self.follow;
        let dx = (self.tx - self.x) * k;
        let dy = (self.ty - self.y) * k;
        let dz = (self.tz - self.z) * k;
        self.x += dx;
        self.y += dy;
        self.z += dz;
        let v = 8.0f64.min((dx * dx + dy * dy + dz * dz).sqrt() * self.rate);
        self.speed += (v - self.speed) * self.speed_follow;
        let mut turn = self.target_yaw - self.yaw;
        turn -= TAU * js_round(turn / TAU);
        self.yaw += turn * k;
        self.pitch += (self.target_pitch - self.pitch) * k;
        let c = self.yaw.cos();
        let s = self.yaw.sin();
        let cp = self.pitch.cos();
        self.right_x = -s;
        self.right_z = c;
        self.forward_x = c * cp;
        self.forward_y = self.pitch.sin();
        self.forward_z = s * cp;
    }
}

/// Direction of a source and what the head makes of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cues {
    /// Unit vector from the head to the source in world space.
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// Seconds by which the left ear lags the right one, negative when the source is on the left.
    pub itd: f64,
    /// High frequency weight of the shadow filter per ear.
    pub shadow_l: f64,
    pub shadow_r: f64,
    /// Front/back tone, linear gains above MID_HZ and HIGH_HZ.
    pub mid: f64,
    pub high: f64,
}

pub fn make_cues() -> Cues {
    Cues { x: 0.0, y: 0.0, z: -1.0, itd: 0.0, shadow_l: 0.76, shadow_r: 0.76, mid: 1.0, high: 1.0 }
}

fn shadow_at(incidence: f64) -> f64 {
    1.05 + 0.95 * (1.2 * incidence).cos()
}

/// Fills in what the two ears hear from the direction `x`, `y`, `z` of `out`.
pub fn cues_for(pose: &Pose, out: &mut Cues) {
    let (x, y, z) = (out.x, out.y, out.z);
    let lateral = clamp(x * pose.right_x + z * pose.right_z, -1.0, 1.0);
    let front = x * pose.forward_x + y * pose.forward_y + z * pose.forward_z;
    let right = lateral.acos();
    out.itd = HEAD_SECONDS * (lateral + std::f64::consts::FRAC_PI_2 - right);
    out.shadow_r = shadow_at(right);
    out.shadow_l = shadow_at(std::f64::consts::PI - right);
    out.mid = 1.0 - 0.06 * front;
    out.high = 0.825 + 0.275 * front;
}

/// Magnitude of the head shadow filter at one frequency, used for narrow band grains.
pub fn shadow_gain(shadow: f64, hz: f64) -> f64 {
    let x = hz / SHADOW_HZ;
    ((1.0 + shadow * shadow * x * x) / (1.0 + x * x)).sqrt()
}

/// Gain of the tone split at one frequency.
pub fn tone_gain(mid: f64, high: f64, hz: f64) -> f64 {
    let h = (hz * hz) / (hz * hz + HIGH_HZ * HIGH_HZ);
    let m = (hz * hz) / (hz * hz + MID_HZ * MID_HZ);
    1.0 + (mid - 1.0) * m + (high - mid) * h
}

/// Samples of the past kept for the delayed ear, enough for 0.66 ms at 96 kHz.
const HISTORY: usize = 80;
/// The interpolator looks two samples ahead, so both ears run that much late.
const AHEAD: usize = 2; // tunables: const (maths: the interpolator looks two samples ahead) // tunables: const (maths: the interpolator looks two samples ahead)

/// Renders one mono block to both ears. All parameters glide over the block, so turning never clicks.
#[derive(Clone, Debug)]
pub struct Spatializer {
    line: [f64; HISTORY + BLOCK],
    mid: f64,
    high: f64,
    lag: f64,
    sh_l: f64,
    sh_r: f64,
    mid_t: f64,
    high_t: f64,
    lag_t: f64,
    sh_l_t: f64,
    sh_r_t: f64,
    t1: f64,
    t2: f64,
    p_l: f64,
    p_r: f64,
    rate: f64,
    k_mid: f64,
    k_high: f64,
    k_shadow: f64,
}

impl Spatializer {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            line: [0.0; HISTORY + BLOCK],
            mid: 0.0,
            high: 0.0,
            lag: 0.0,
            sh_l: 0.76,
            sh_r: 0.76,
            mid_t: 0.0,
            high_t: 0.0,
            lag_t: 0.0,
            sh_l_t: 0.76,
            sh_r_t: 0.76,
            t1: 0.0,
            t2: 0.0,
            p_l: 0.0,
            p_r: 0.0,
            rate: sample_rate,
            k_mid: lowpass_coef(MID_HZ, sample_rate),
            k_high: lowpass_coef(HIGH_HZ, sample_rate),
            k_shadow: lowpass_coef(SHADOW_HZ, sample_rate),
        }
    }

    /// New target for the end of the next block.
    pub fn aim(&mut self, cues: &Cues) {
        self.mid_t = cues.mid;
        self.high_t = cues.high;
        let limit = (HISTORY - AHEAD - 2) as f64;
        self.lag_t = clamp(cues.itd * self.rate, -limit, limit);
        self.sh_l_t = cues.shadow_l;
        self.sh_r_t = cues.shadow_r;
    }

    /// Jump to the current target, for a source that starts from silence.
    pub fn snap(&mut self) {
        self.mid = self.mid_t;
        self.high = self.high_t;
        self.lag = self.lag_t;
        self.sh_l = self.sh_l_t;
        self.sh_r = self.sh_r_t;
        self.t1 = 0.0;
        self.t2 = 0.0;
        self.p_l = 0.0;
        self.p_r = 0.0;
        self.line.fill(0.0);
    }

    pub fn render(&mut self, input: &[f64; BLOCK], out_l: &mut [f64; BLOCK], out_r: &mut [f64; BLOCK]) {
        let step = 1.0 / BLOCK as f64;
        let line = &mut self.line;
        for i in 0..HISTORY {
            line[i] = line[BLOCK + i];
        }

        let mut mid = self.mid;
        let mut high = self.high;
        let mut t1 = self.t1;
        let mut t2 = self.t2;
        let d_mid = (self.mid_t - mid) * step;
        let d_high = (self.high_t - high) * step;
        let (k_mid, k_high) = (self.k_mid, self.k_high);
        for n in 0..BLOCK {
            let x = input[n];
            t1 += k_mid * (x - t1);
            t2 += k_high * (x - t2);
            line[HISTORY + n] = t1 + mid * (t2 - t1) + high * (x - t2);
            mid += d_mid;
            high += d_high;
        }
        self.mid = self.mid_t;
        self.high = self.high_t;
        self.t1 = flush(t1);
        self.t2 = flush(t2);

        // Only the far ear is delayed. When a source crosses the median plane the lag passes through zero, where both ears
        // are identical and may swap roles.
        let mut lag_end = self.lag_t;
        if self.lag * lag_end < 0.0 {
            lag_end = 0.0;
        }
        let left_is_far = self.lag + lag_end >= 0.0;
        let (near, far) = if left_is_far { (&mut *out_r, &mut *out_l) } else { (&mut *out_l, &mut *out_r) };
        let mut sh_near = if left_is_far { self.sh_r } else { self.sh_l };
        let mut sh_far = if left_is_far { self.sh_l } else { self.sh_r };
        let d_near = ((if left_is_far { self.sh_r_t } else { self.sh_l_t }) - sh_near) * step;
        let d_far = ((if left_is_far { self.sh_l_t } else { self.sh_r_t }) - sh_far) * step;
        let mut p_near = if left_is_far { self.p_r } else { self.p_l };
        let mut p_far = if left_is_far { self.p_l } else { self.p_r };
        let mut at = (HISTORY - AHEAD) as f64 - self.lag.abs();
        let d_at = 1.0 - (lag_end.abs() - self.lag.abs()) * step;
        let k = self.k_shadow;
        for n in 0..BLOCK {
            let x = line[HISTORY - AHEAD + n];
            p_near += k * (x - p_near);
            near[n] += p_near + sh_near * (x - p_near);
            sh_near += d_near;

            // Four point Hermite interpolation keeps the top octave intact while the lag moves.
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "at is 2..78")]
            let i = at as usize;
            let f = at - i as f64;
            let a = line[i - 1];
            let b = line[i];
            let c = line[i + 1];
            let d = line[i + 2];
            let c1 = 0.5 * (c - a);
            let c3 = 1.5 * (b - c) + 0.5 * (d - a);
            let y = ((c3 * f + (a - b + c1 - c3)) * f + c1) * f + b;
            p_far += k * (y - p_far);
            far[n] += p_far + sh_far * (y - p_far);
            sh_far += d_far;
            at += d_at;
        }
        self.lag = lag_end;
        self.sh_l = self.sh_l_t;
        self.sh_r = self.sh_r_t;
        let p_near = flush(p_near);
        let p_far = flush(p_far);
        if left_is_far {
            self.p_l = p_far;
            self.p_r = p_near;
        } else {
            self.p_l = p_near;
            self.p_r = p_far;
        }
    }
}
