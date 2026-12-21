//! Surf audio checks without a sound device (`shore-sim.md` S9 "sector energies"): the octave sectors drive the surf
//! noise and its binaural image, packed frames and events carry defaults and clamps, mix overrides reach the output,
//! a dropped stone is heard, and the synth fades out when the frames stop.

use super::*;

fn frame(sectors: [(f64, f64, f64, f64); 8]) -> AudioFrame {
    let mut f = AudioFrame::default();
    f.position = [-4.0, 1.7, -2.0];
    f.forward = [0.0, 0.0, -1.0];
    f.sea_state = 0.42;
    f.wind = 3.2;
    f.shore_distance = 1.5;
    for i in 0..8 {
        let (breaking, swash, foam, distance) = sectors[i];
        f.sectors[i] = SurfSector { breaking, swash, foam, distance };
    }
    f
}

fn render_quarters(synth: &mut SurfSynth, packed: &[f32; FRAME_SIZE], blocks: usize) -> (f64, f64, f64) {
    let (mut sum_l, mut sum_r, mut peak) = (0.0, 0.0, 0.0f64);
    let mut out_l = [0.0f32; BLOCK];
    let mut out_r = [0.0f32; BLOCK];
    for _ in 0..blocks {
        synth.set_frame(packed, 0);
        synth.render(&mut out_l, &mut out_r, 0);
        for n in 0..BLOCK {
            let (l, r) = (f64::from(out_l[n]), f64::from(out_r[n]));
            assert!(l.is_finite() && r.is_finite(), "non-finite sample {l} {r}");
            sum_l += l * l;
            sum_r += r * r;
            peak = peak.max(l.abs()).max(r.abs());
        }
    }
    (sum_l, sum_r, peak)
}

/// A sector's breaking, swash and foam energies drive the surf: the louder side is heard on the ear facing it.
#[test]
fn sectors_drive_the_surf_and_its_direction() {
    let mut right_sector = [(0.0, 0.0, 0.0, 20.0); 8];
    right_sector[0] = (3.0, 2.0, 3.0, 4.0); // azimuth 0: local +x, the right ear
    let mut f = frame(right_sector);
    let mut packed = [0.0f32; FRAME_SIZE];
    pack_frame(&f, &mut packed);
    let mut synth = SurfSynth::new(SAMPLE_RATE, 7);
    let (el, er, peak) = render_quarters(&mut synth, &packed, 300);
    let rms = ((el + er) / (2.0 * 300.0 * BLOCK as f64)).sqrt();
    assert!(rms > 0.005, "breaking sector: rms {rms} peak {peak}");
    assert!(er > el * 1.05, "sector 0 (+x) is on the right ear: L {el} R {er}");
    assert!(synth.ring_count() > 0, "close water makes grains");
    synth.take_limiter();

    let mut left_sector = [(0.0, 0.0, 0.0, 20.0); 8];
    left_sector[4] = (3.0, 2.0, 3.0, 4.0); // azimuth pi: local -x, the left ear
    f = frame(left_sector);
    pack_frame(&f, &mut packed);
    let mut synth = SurfSynth::new(SAMPLE_RATE, 7);
    let (el, er, _) = render_quarters(&mut synth, &packed, 300);
    assert!(el > er * 1.05, "sector 4 (-x) is on the left ear: L {el} R {er}");

    // Still water with no energy anywhere is silent apart from the quiet distant bed.
    let quiet = frame([(0.0, 0.0, 0.0, 20.0); 8]);
    pack_frame(&quiet, &mut packed);
    let mut synth = SurfSynth::new(SAMPLE_RATE, 7);
    let (ql, qr, _) = render_quarters(&mut synth, &packed, 300);
    let quiet_rms = ((ql + qr) / (2.0 * 300.0 * BLOCK as f64)).sqrt();
    assert!(rms > quiet_rms * 4.0, "a breaking sector ({rms}) stands above the calm bed ({quiet_rms})");
}

/// Mix overrides reach the layers: with the surf, bed and wind off a dropped stone is all there is, and with events
/// off too the same drop is silent.
#[test]
fn a_dropped_stone_is_heard_and_mix_overrides_silence_it() {
    let mut f = frame([(0.0, 0.0, 0.0, 20.0); 8]);
    f.wind = 0.0;
    f.shore_distance = 1.5;
    let mut packed = [0.0f32; FRAME_SIZE];
    pack_frame(&f, &mut packed);
    let mut event = [0.0f32; EVENT_FLOATS];
    let ev = AudioEvent { kind: SoundKind::RockWater, position: [-4.0, 0.0, -1.0], energy: 0.9, size: Some(0.2), wetness: None };
    assert!(pack_event(&ev, &mut event));

    let mut mix = AudioMix { surf: 0.0, foam: 0.0, bed: 0.0, wind: 0.0, underwater: 0.0, events: 1.0 };
    let mut synth = SurfSynth::new(SAMPLE_RATE, 3);
    synth.set_mix(&mix);
    synth.trigger(&event, 0);
    let mut out_l = [0.0f32; BLOCK];
    let mut out_r = [0.0f32; BLOCK];
    let mut peak = 0.0f64;
    for _ in 0..60 {
        synth.set_frame(&packed, 0);
        synth.render(&mut out_l, &mut out_r, 0);
        for n in 0..BLOCK {
            peak = peak.max(f64::from(out_l[n]).abs()).max(f64::from(out_r[n]).abs());
        }
    }
    assert!(peak > 1e-3, "the stone is heard: peak {peak}");
    assert!(synth.burst_count() > 0 || peak > 1e-3);

    mix.events = 0.0;
    let mut synth = SurfSynth::new(SAMPLE_RATE, 3);
    synth.set_mix(&mix);
    synth.trigger(&event, 0);
    let mut peak_off = 0.0f64;
    for _ in 0..60 {
        synth.set_frame(&packed, 0);
        synth.render(&mut out_l, &mut out_r, 0);
        for n in 0..BLOCK {
            peak_off = peak_off.max(f64::from(out_l[n]).abs()).max(f64::from(out_r[n]).abs());
        }
    }
    assert!(peak_off < peak * 0.05, "with the events layer off the drop is silent: {peak_off} vs {peak}");
}

/// Packed frames and events replace bad values with their defaults and clamp the rest (`audio/protocol.ts:88-141`).
#[test]
fn packed_values_are_clamped_and_defaulted() {
    let mut f = AudioFrame::default();
    f.position = [f64::NAN, 1e6, f64::NEG_INFINITY];
    f.forward = [2.0, -3.0, f64::NAN];
    f.submersion = -1.0;
    f.sea_state = 9.0;
    f.wind = -4.0;
    f.shore_distance = 5000.0;
    f.dt = 4.0;
    f.daylight = -0.5;
    f.fauna = 7.0;
    f.fire = Some(Fire { x: f64::NAN, y: 0.0, z: 0.0, strength: 3.0 });
    f.sectors[2] = SurfSector { breaking: f64::NAN, swash: 99.0, foam: -1.0, distance: 0.0 };
    let mut out = [0.0f32; FRAME_SIZE];
    pack_frame(&f, &mut out);
    let at = |k: usize| f64::from(out[k]);
    assert_eq!(at(FRAME_X), 0.0);
    assert_eq!(at(FRAME_Y), 1e4);
    assert_eq!(at(FRAME_Z), 0.0);
    assert_eq!(at(FRAME_FORWARD_X), 1.0);
    assert_eq!(at(FRAME_FORWARD_Y), -1.0);
    assert_eq!(at(FRAME_FORWARD_Z), -1.0);
    assert_eq!(at(FRAME_SUBMERSION), 0.0);
    assert_eq!(at(FRAME_SEA_STATE), 1.5);
    assert_eq!(at(FRAME_WIND), 0.0);
    assert_eq!(at(FRAME_SHORE_DISTANCE), 1e3);
    assert_eq!(at(FRAME_DT), 1.0);
    assert_eq!(at(FRAME_DAYLIGHT), 0.0);
    assert_eq!(at(FRAME_FAUNA), 1.0);
    assert_eq!(at(FRAME_FIRE_X), 0.0);
    assert_eq!(at(FRAME_FIRE), 1.0);
    let s = FRAME_SECTORS + 2 * SECTOR_STRIDE;
    assert_eq!(at(s), 0.0);
    assert_eq!(at(s + 1), 4.0);
    assert_eq!(at(s + 2), 0.0);
    assert!((at(s + 3) - 0.3).abs() < 1e-6);

    let mut ev = [0.0f32; EVENT_FLOATS];
    let e = AudioEvent { kind: SoundKind::StepWet, position: [0.0, 0.0, 0.0], energy: 5.0, size: None, wetness: None };
    assert!(pack_event(&e, &mut ev));
    assert_eq!(ev[EVENT_KIND], SoundKind::StepWet.index() as f32);
    assert_eq!(ev[EVENT_ENERGY], 1.0);
    assert_eq!(ev[EVENT_SIZE], 0.28);
    assert!((ev[EVENT_WETNESS] - 0.8).abs() < 1e-6);
    let e = AudioEvent { kind: SoundKind::StepDry, position: [0.0, 0.0, 0.0], energy: 0.5, size: Some(9.0), wetness: Some(-1.0) };
    assert!(pack_event(&e, &mut ev));
    assert_eq!(ev[EVENT_SIZE], 3.0);
    assert_eq!(ev[EVENT_WETNESS], 0.0);
    for (i, k) in SoundKind::ALL.iter().enumerate() {
        assert_eq!(SoundKind::from_index(i as i32), Some(*k));
    }
    assert_eq!(SoundKind::from_index(-1), None);
    assert_eq!(SoundKind::from_index(20), None);
}

/// The same seed renders the same samples; after the frames stop the synth fades out (`synth.ts:14,38`).
#[test]
fn deterministic_and_fades_out_without_frames() {
    let mut f = frame([(0.0, 0.0, 0.0, 20.0); 8]);
    f.sectors[1] = SurfSector { breaking: 3.0, swash: 1.0, foam: 2.0, distance: 5.0 };
    let mut packed = [0.0f32; FRAME_SIZE];
    pack_frame(&f, &mut packed);
    let (mut l1, mut r1) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let (mut l2, mut r2) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    let mut a = SurfSynth::new(SAMPLE_RATE, 11);
    let mut b = SurfSynth::new(SAMPLE_RATE, 11);
    for _ in 0..20 {
        a.set_frame(&packed, 0);
        a.render(&mut l1, &mut r1, 0);
        b.set_frame(&packed, 0);
        b.render(&mut l2, &mut r2, 0);
    }
    assert_eq!(l1, l2);
    assert_eq!(r1, r2);
    let mut out_l = [1.0f32; BLOCK];
    let mut out_r = [1.0f32; BLOCK];
    for _ in 0..4000 {
        a.render(&mut out_l, &mut out_r, 0); // 10.7 s without a frame
    }
    let peak = out_l.iter().chain(out_r.iter()).fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak < 1e-3, "faded out after 10.7 s without frames: peak {peak}");
}

/// The waterline map is positive inland and negative over the sea, and rises with the sea level (`bridge.ts:16-84`).
#[test]
fn shore_map_signs_distance_to_the_waterline() {
    let width = 256usize;
    let domain = 72.0f64;
    let mut origin = Vec::with_capacity(width * width * 2);
    for y in 0..width {
        for x in 0..width {
            let wx = (x as f64 + 0.5) / width as f64 * domain - 0.5 * domain;
            let wy = (y as f64 + 0.5) / width as f64 * domain - 0.5 * domain;
            // Sand rises 1:10 inland from a shore near x = 0 that leans a little with z.
            let d = wx + 0.05 * wy;
            let h = wx / 10.0;
            origin.push(h as f32);
            origin.push(d as f32);
        }
    }
    let mut map = ShoreMap::new(&origin, width, domain);
    let inland = map.at(20.0, 0.0, 0.0);
    let sea = map.at(-20.0, 0.0, 0.0);
    assert!((inland - 20.0).abs() < 4.0, "inland 20 m: {inland}");
    assert!((sea + 20.0).abs() < 4.0, "sea 20 m: {sea}");
    let higher = map.at(20.0, 0.0, 1.0);
    assert!(higher < inland, "a higher sea moves the waterline inland: {higher} vs {inland}");
}

/// The tunable values default to Swash's constants (what the synth ran on before they were declared), and handing the
/// synth another set changes what it renders (`set_tuning`: no lock, no allocation, only numbers).
#[test]
fn the_surf_tuning_defaults_to_swash_and_an_override_changes_the_sound() {
    let t = SurfTuning::default();
    assert_eq!(
        (t.soft_limit, t.reference_distance, t.soften_hz, t.contrast, t.contrast_seconds, t.settle_seconds),
        (44, 1.5, 8500.0, 1.5, 14.0, 0.6)
    );
    assert_eq!((t.grain_reach, t.foam_margin, t.ear_height, t.output_gain, t.deep_gain, t.deep_width, t.wind_scale), (7.0, 1.2, 1.5, 1.0, 0.39, 0.2, 0.00052));
    let mut f = AudioFrame::default();
    f.wind = 12.0;
    let mut packed = [0.0f32; FRAME_SIZE];
    pack_frame(&f, &mut packed);
    let level = |tuning: Option<SurfTuning>| {
        let mut synth = SurfSynth::new(SAMPLE_RATE, 1);
        if let Some(tuning) = tuning {
            synth.set_tuning(&tuning);
        }
        render_quarters(&mut synth, &packed, 600).2
    };
    let (base, same) = (level(None), level(Some(SurfTuning::default())));
    assert_eq!(base, same, "the defaults change nothing");
    let louder = level(Some(SurfTuning { wind_scale: 4.0 * SurfTuning::default().wind_scale, ..SurfTuning::default() }));
    assert!(louder > base * 1.05, "a stronger wind scale is heard: {louder} vs {base}");
}
