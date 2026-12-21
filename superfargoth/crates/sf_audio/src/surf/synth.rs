//! The complete sound of the beach, independent of Web Audio: feed it packed frames and events, render blocks of 128
//! stereo samples. A port of Swash `src/audio/dsp/synth.ts` at commit `3ff9796` (MIT), verbatim.

use super::events::EventField;
use super::master::Master;
use super::nature::Nature;
use super::spatial::Pose;
use super::surf::Surf;
use super::underwater::Underwater;
use super::wind::Wind;
use super::{
    AudioMix, BLOCK, EVENT_FLOATS, FRAME_DAYLIGHT, FRAME_DT, FRAME_FAUNA, FRAME_FIRE, FRAME_FIRE_X, FRAME_FIRE_Y, FRAME_FIRE_Z, FRAME_FORWARD_X,
    FRAME_FORWARD_Y, FRAME_FORWARD_Z, FRAME_SEA_STATE, FRAME_SHORE_DISTANCE, FRAME_SIZE, FRAME_SUBMERSION, FRAME_WIND, FRAME_X, FRAME_Y, FRAME_Z,
    Random, SurfTuning, clamp, follow_coef, smoothstep,
};

/// Without a new frame for this long the scene is assumed to be paused and fades out.
const STALE_SECONDS: f64 = 1.5;

#[derive(Clone, Debug)]
pub struct SurfSynth {
    pub sample_rate: f64,
    pose: Pose,
    surf: Surf,
    events: EventField,
    wind: Wind,
    underwater: Underwater,
    master: Master,
    /// Fire and animals of the place, silent on the open beach.
    nature: Nature,
    left: [f64; BLOCK],
    right: [f64; BLOCK],
    fade_in: f64,
    fade_out: f64,
    fade: f64,
    /// Seconds since the last frame.
    silence: f64,
    /// Overall level: at volume 1 the surf meets the target levels in `docs/notes/audio.md` (`surf.output_gain`).
    output_gain: f64,
}

impl SurfSynth {
    pub fn new(sample_rate: f64, seed: i32) -> Self {
        let mut rng = Random::new(seed);
        let block_rate = sample_rate / BLOCK as f64;
        let pose = Pose::new(block_rate);
        let surf = Surf::new(sample_rate, Random::new(rng.int()));
        let wind = Wind::new(sample_rate, Random::new(rng.int()));
        let underwater = Underwater::new(sample_rate, Random::new(rng.int()));
        let events = EventField::new(sample_rate, Random::new(rng.int()));
        let master = Master::new(sample_rate);
        // Drawn last from the generator, so the sounds of the beach keep their seeds.
        let nature = Nature::new(sample_rate, Random::new(rng.int()));
        Self {
            sample_rate,
            pose,
            surf,
            events,
            wind,
            underwater,
            master,
            nature,
            left: [0.0; BLOCK],
            right: [0.0; BLOCK],
            fade_in: follow_coef(0.12, block_rate),
            fade_out: follow_coef(0.9, block_rate),
            fade: 0.0,
            silence: f64::INFINITY,
            output_gain: SurfTuning::SWASH.output_gain,
        }
    }

    /// Takes the tunable values: copies of numbers into the layers, no lock, no allocation (the host calls it between blocks).
    pub fn set_tuning(&mut self, t: &SurfTuning) {
        self.surf.tune(t);
        self.events.tune(t);
        self.underwater.tune(t);
        self.wind.scale = t.wind_scale;
        self.output_gain = t.output_gain;
    }

    /// Takes a packed frame, see [`pack_frame`](super::pack_frame). `at` is the offset into `data`.
    pub fn set_frame(&mut self, data: &[f32], at: usize) {
        if data.len() < at + FRAME_SIZE {
            return;
        }
        self.pose.set_target(
            f64::from(data[at + FRAME_X]),
            f64::from(data[at + FRAME_Y]),
            f64::from(data[at + FRAME_Z]),
            f64::from(data[at + FRAME_FORWARD_X]),
            f64::from(data[at + FRAME_FORWARD_Y]),
            f64::from(data[at + FRAME_FORWARD_Z]),
        );
        self.underwater.target = f64::from(data[at + FRAME_SUBMERSION]);
        self.wind.speed = f64::from(data[at + FRAME_WIND]);
        self.surf.set_frame(data, at);
        let n = &mut self.nature;
        n.daylight = f64::from(data[at + FRAME_DAYLIGHT]);
        n.fauna = f64::from(data[at + FRAME_FAUNA]);
        n.fire_x = f64::from(data[at + FRAME_FIRE_X]);
        n.fire_y = f64::from(data[at + FRAME_FIRE_Y]);
        n.fire_z = f64::from(data[at + FRAME_FIRE_Z]);
        n.fire = f64::from(data[at + FRAME_FIRE]);
        n.shore = f64::from(data[at + FRAME_SHORE_DISTANCE]);
        let _ = data[at + FRAME_DT];
        let _ = data[at + FRAME_SEA_STATE];
        self.silence = 0.0;
    }

    pub fn set_mix(&mut self, mix: &AudioMix) {
        let gain = |v: f64, old: f64| if v.is_finite() { clamp(v, 0.0, 8.0) } else { old };
        self.surf.gain_surf = gain(mix.surf, self.surf.gain_surf);
        self.surf.gain_foam = gain(mix.foam, self.surf.gain_foam);
        self.surf.gain_bed = gain(mix.bed, self.surf.gain_bed);
        self.wind.gain = gain(mix.wind, self.wind.gain);
        self.underwater.gain = gain(mix.underwater, self.underwater.gain);
        self.events.gain = gain(mix.events, self.events.gain);
    }

    /// Takes a packed event, see [`pack_event`](super::pack_event). `at` is the offset into `data`.
    pub fn trigger(&mut self, data: &[f32], at: usize) {
        if data.len() >= at + EVENT_FLOATS {
            self.events.trigger(data, at, &self.pose);
        }
    }

    /// Renders one block into `out_l`/`out_r` starting at `offset`. Never allocates.
    pub fn render(&mut self, out_l: &mut [f32], out_r: &mut [f32], offset: usize) {
        self.silence += BLOCK as f64 / self.sample_rate;
        let fade_target = if self.silence < STALE_SECONDS { 1.0 } else { 0.0 };
        let fade_start = self.fade;
        self.fade += (fade_target - fade_start) * if fade_target != 0.0 { self.fade_in } else { self.fade_out };

        self.left.fill(0.0);
        self.right.fill(0.0);
        self.pose.update();
        self.underwater.update();
        self.events.submersion = self.underwater.depth;
        self.events.watch(&self.pose, self.underwater.target);

        // Head just above the water and out at sea (negative shore distance): swimming.
        let afloat = smoothstep(0.5, 1.5, -self.surf.shore_distance)
            * smoothstep(0.9, 0.5, self.pose.y)
            * (1.0 - self.underwater.depth);
        self.events.lap(&self.pose, afloat * fade_target);

        let left = &mut self.left;
        let right = &mut self.right;
        self.surf.render(&self.pose, left, right);
        self.events.render(&self.pose, left, right);
        if self.surf.bubbles.render() {
            add(&self.surf.bubbles.left, &self.surf.bubbles.right, left, right);
        }
        if self.events.rings.render() {
            add(&self.events.rings.left, &self.events.rings.right, left, right);
        }
        let exposure = 1.0 - self.underwater.depth;
        self.wind.render(&self.pose, exposure, left, right);
        self.nature.render(&self.pose, exposure, left, right);
        let pose = self.pose.clone();
        // The shared water ring pool lives in the event field (wet events spawn into it too).
        let events = &mut self.events;
        self.underwater.render(&pose, left, right, &mut events.water_rings);

        let step = (self.fade - fade_start) / BLOCK as f64;
        let mut gain = fade_start * self.output_gain;
        let left = &mut self.left;
        let right = &mut self.right;
        for n in 0..BLOCK {
            gain += step * self.output_gain;
            left[n] *= gain;
            right[n] *= gain;
        }
        self.master.render(left, right, 0.16 * (1.0 - 0.6 * self.underwater.depth), out_l, out_r, offset);
    }

    pub fn ring_count(&self) -> usize {
        self.surf.bubbles.count + self.events.rings.count + self.events.water_rings.count
    }

    pub fn burst_count(&self) -> usize {
        self.events.bursts.active
    }

    pub fn take_limiter(&mut self) -> f64 {
        self.master.take_limiter()
    }
}

fn add(from_l: &[f64; BLOCK + super::rings::TAIL], from_r: &[f64; BLOCK + super::rings::TAIL], to_l: &mut [f64; BLOCK], to_r: &mut [f64; BLOCK]) {
    for n in 0..BLOCK {
        to_l[n] += from_l[n];
        to_r[n] += from_r[n];
    }
}
