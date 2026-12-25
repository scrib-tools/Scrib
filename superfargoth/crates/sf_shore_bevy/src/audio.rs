//! The surf audio bridge (`shore-sim.md` S9; Swash `src/audio/bridge.ts` at `3ff9796`, MIT): what the simulated shore
//! and the listener mean for the ears. Each frame the act of listening is written into [`sf_audio_bevy::surf::SurfAudio`]:
//! the listener's position, heading and submersion in the shore's local frame (the frame `SurfSense`'s sectors are in),
//! the eight sector energies from the GPU readback (`ShoreSectors`), the swell height as the sea state, the wind and the
//! signed distance to the waterline (a [`ShoreMap`] built once per square from the level's bed; Swash reads the sand
//! solver's baked origin map, which lives on the GPU here, S4a). `shore.audio` off (or no shore, or no camera) leaves
//! `SurfAudio::enabled` false so the synth fades out in 1.5 s.

use std::sync::Arc;

use bevy_camera::Camera;
use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3};
use bevy_transform::components::GlobalTransform;
use sf_audio::surf::{AudioFrame, ShoreMap, SurfSector, SurfTuning};
use sf_audio_bevy::surf::SurfAudio;
use sf_shore::tunables as t;
use sf_shore::{ShoreFrame, ShoreSettings, ShoreSetup};
use sf_tunables_bevy::Tunables;

use crate::render::{ShoreRuntime, ShoreSectors};

/// Cells per side of the shore map built from the bed (Swash's `ShoreMap` `SIZE`, `bridge.ts:12`).
const MAP_SIZE: usize = 256; // tunables: const (layout: cells per side, matches sf_audio shore_map SIZE)
/// Ears this far below the calm sea count as fully under when nobody says better (`bridge.ts:15`).
const UNDER: f64 = 0.25;

/// Signed distance to the waterline from a bed grid: sand height and distance to the waterline (`h = 0`)
/// in metres, positive inland (`bridge.ts:16-84`). The distance is a two-pass chamfer distance to the nearest bed cell
/// on the other side of the waterline; when the square is all land or all water the waterline lies outside it. The
/// bed is `cells` x `cells` row-major at `frame` (`dx` metres per cell); after a move the bed is the shifted CPU twin
/// in the grid's frame (`shore-sim.md` D3).
#[must_use]
pub(crate) fn shore_map_from_bed(bed: &[f32], cells: u32, frame: &ShoreFrame, dx: f32) -> ShoreMap {
    let n = cells as usize;
    let size = frame.size;
    let cells_f = cells as f32;
    let mut h = vec![0.0f32; MAP_SIZE * MAP_SIZE];
    if bed.len() == n * n {
        for j in 0..MAP_SIZE {
            let lz = ((j as f32 + 0.5) / MAP_SIZE as f32 - 0.5) * size;
            let cj = ((lz / dx + 0.5 * cells_f - 0.5).round() as i32).clamp(0, n as i32 - 1) as usize;
            for i in 0..MAP_SIZE {
                let lx = ((i as f32 + 0.5) / MAP_SIZE as f32 - 0.5) * size;
                let ci = ((lx / dx + 0.5 * cells_f - 0.5).round() as i32).clamp(0, n as i32 - 1) as usize;
                h[j * MAP_SIZE + i] = bed[cj * n + ci];
            }
        }
    }
    let dist = sf_shore::sand::signed_shore_distance(&h, MAP_SIZE as u32, size);
    let mut origin = Vec::with_capacity(MAP_SIZE * MAP_SIZE * 2);
    for k in 0..MAP_SIZE * MAP_SIZE {
        origin.push(h[k]);
        origin.push(dist[k]);
    }
    ShoreMap::new(&origin, MAP_SIZE, f64::from(size))
}

/// The shore map from a setup's bed (the pinned square and the tests).
#[cfg(test)]
#[must_use]
pub(crate) fn shore_map_from_setup(setup: &ShoreSetup) -> ShoreMap {
    shore_map_from_bed(&setup.bed, setup.cells, &setup.frame, setup.dx)
}

fn smooth(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// One frame of hearing (`AudioBridge.update`, `bridge.ts:139-157`): the local-frame listener, the sectors, the swell
/// height as the sea state, wind, waterline distance and submersion.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub(crate) fn hearing(
    frame: &ShoreFrame,
    sea_level: f32,
    eye_w: Vec3,
    forward_w: Vec3,
    map: &mut ShoreMap,
    sectors: &[SurfSector; 8],
    swim_override: Option<f64>,
    settings: &ShoreSettings,
) -> AudioFrame {
    let eye_d = Vec2::new(eye_w.x - frame.at.x, eye_w.z - frame.at.y);
    let lx = eye_d.dot(frame.ex);
    let lz = eye_d.dot(frame.ez);
    let pos_y = f64::from(eye_w.y - sea_level);
    let fl = forward_w.x * frame.ex.x + forward_w.z * frame.ex.y;
    let fz = forward_w.x * frame.ez.x + forward_w.z * frame.ez.y;
    let shore_distance = map.at(f64::from(lx), f64::from(lz), 0.0);
    let submersion = swim_override.unwrap_or_else(|| smooth((0.0 - pos_y) / UNDER));
    AudioFrame {
        position: [f64::from(lx), pos_y, f64::from(lz)],
        forward: [f64::from(fl), f64::from(forward_w.y), f64::from(fz)],
        submersion,
        sea_state: settings.swell.height,
        wind: f64::from(settings.wind),
        shore_distance,
        dt: 0.0,
        daylight: 1.0,
        fauna: 0.0,
        fire: None,
        sectors: *sectors,
    }
}

/// The synth's values from the `shore.audio.*` tunables (registered by `ShoreSettings::read`, called first).
pub(crate) fn surf_tuning(store: &Tunables) -> Option<SurfTuning> {
    // Through the shortest decimal, so a default of 0.39 reaches the synth as 0.39, not as the f32's 0.38999998.
    let f = |d: &sf_tunables::Def<f32>| store.id_of(d).ok().map(|id| {
        let v = store.read(id);
        v.to_string().parse::<f64>().unwrap_or_else(|_| f64::from(v))
    });
    Some(SurfTuning {
        soft_limit: store.id_of(&t::AUDIO_SOFT_LIMIT).ok().map(|id| store.read(id))?,
        reference_distance: f(&t::AUDIO_REFERENCE_DISTANCE)?,
        soften_hz: f(&t::AUDIO_SOFTEN_HZ)?,
        contrast: f(&t::AUDIO_CONTRAST)?,
        contrast_seconds: f(&t::AUDIO_CONTRAST_SECONDS)?,
        settle_seconds: f(&t::AUDIO_SETTLE_SECONDS)?,
        grain_reach: f(&t::AUDIO_GRAIN_REACH)?,
        foam_margin: f(&t::AUDIO_FOAM_MARGIN)?,
        ear_height: f(&t::AUDIO_EAR_HEIGHT)?,
        output_gain: f(&t::AUDIO_OUTPUT_GAIN)?,
        deep_gain: f(&t::AUDIO_DEEP_GAIN)?,
        deep_width: f(&t::AUDIO_DEEP_WIDTH)?,
        wind_scale: f(&t::AUDIO_WIND_SCALE)?,
    })
}

/// Fills [`SurfAudio`] from the shore's state each frame (after the spray drive, which reads the active camera). Does
/// nothing when the audio plugin is not in the app.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_shore_audio(
    audio: Option<ResMut<SurfAudio>>,
    runtime: Option<Res<ShoreRuntime>>,
    sectors: Option<Res<ShoreSectors>>,
    cameras: Query<(&GlobalTransform, &Camera), sf_view_bevy::GameView>,
    mut tunables: ResMut<Tunables>,
    mut maps: Local<Option<(Arc<ShoreSetup>, u64, ShoreMap)>>,
    water_frame: Option<Res<sf_water_bevy::WaterFrame>>,
) {
    let Some(mut audio) = audio else { return };
    // The runtime's setup: the pinned square's or the moving window's (D3: both are heard).
    let Some(rt) = runtime else {
        audio.enabled = false;
        return;
    };
    let Ok(settings) = ShoreSettings::read(&mut tunables.0) else { return };
    if let Some(tuning) = surf_tuning(&tunables) {
        audio.tuning = tuning;
    }
    if !settings.audio {
        audio.enabled = false;
        return;
    }
    let Some((transform, _)) = cameras.iter().find(|(_, c)| c.is_active) else {
        audio.enabled = false;
        return;
    };
    let setup = &rt.square;
    let stale = !matches!(maps.as_ref(), Some((arc, generation, _)) if Arc::ptr_eq(arc, setup) && *generation == rt.grid_gen);
    if stale {
        // D3: the map rebuilds from the (shifted) bed in the grid's current frame when the grid moves.
        let dx = rt.grid_frame.size / setup.cells as f32;
        let map = rt.heard.clone().unwrap_or_else(|| shore_map_from_bed(&rt.grid_bed, setup.cells, &rt.grid_frame, dx));
        *maps = Some((Arc::clone(setup), rt.grid_gen, map));
    }
    let map = &mut maps.as_mut().expect("built above").2;
    // S5: world space (render space + the floating origin), as the grid frame is.
    let eye_w = transform.translation() + crate::render::origin_offset(water_frame.as_deref());
    let forward_w = transform.rotation() * Vec3::NEG_Z;
    let secs = sectors.as_ref().map_or([SurfSector::default(); 8], |s| s.sectors);
    let daylight = audio.frame.daylight;
    let fauna = audio.frame.fauna;
    let fire = audio.frame.fire;
    let next = hearing(&rt.grid_frame, setup.sea_level, eye_w, forward_w, map, &secs, None, &settings);
    let mut f = next;
    // Daylight, animals and the fire are the place's, not the shore's: keep what the host set.
    f.daylight = daylight;
    f.fauna = fauna;
    f.fire = fire;
    audio.frame = f;
    audio.enabled = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::ShoreSquare;
    use bevy_app::{App, Update};
    use bevy_camera::Camera;
    use bevy_transform::components::GlobalTransform;
    use sf_shore::ShoreSettings;
    use sf_tunables::SetBy;
    use sf_tunables::Tunables as Store;
    use sf_tunables_bevy::Tunables;

    fn settings() -> ShoreSettings {
        let mut store = Store::default();
        ShoreSettings::read(&mut store).expect("registers")
    }

    /// D3: the audio map rebuilds from the shifted bed in the moved grid's frame: a world point keeps its signed
    /// distance when expressed in either grid frame.
    #[test]
    fn the_map_rebuilds_from_the_shifted_bed_in_the_moved_frame() {
        let setup = crate::gpu_tests::beach_setup();
        let cells = setup.cells;
        let dx = setup.dx;
        let n = cells as usize;
        let shift = 4i32;
        let mut moved_bed = vec![0.0f32; n * n];
        for j in 0..n {
            for i in 0..n {
                let sj = j as i32 + shift;
                moved_bed[j * n + i] = if sj < n as i32 { setup.bed[sj as usize * n + i] } else { -2.4 };
            }
        }
        let frame = ShoreFrame { at: setup.frame.at + setup.frame.ez * (shift as f32 * dx), ..setup.frame };
        let mut a = shore_map_from_bed(&setup.bed, cells, &setup.frame, dx);
        let mut b = shore_map_from_bed(&moved_bed, cells, &frame, dx);
        let d = shift as f32 * dx;
        for z in [-10.0f32, 0.0, 8.0, 14.0] {
            let av = a.at(0.0, f64::from(z), 0.0);
            let bv = b.at(0.0, f64::from(z - d), 0.0);
            assert!((av - bv).abs() < 1.5, "z {z}: {av} vs {bv}");
        }
    }

    /// The shore map built from the bed is positive inland and negative over the sea (`bridge.ts:16-84`).
    #[test]
    fn the_map_from_the_bed_signs_distance_to_the_waterline() {
        let setup = crate::gpu_tests::beach_setup();
        let mut map = shore_map_from_setup(&setup);
        // The test beach rises 1:20: bed = -2.4 + (z + 36) / 20, waterline at z = 12.
        let at_shore = map.at(0.0, 12.0, 0.0);
        let inland = map.at(0.0, 20.0, 0.0);
        let sea = map.at(0.0, 0.0, 0.0);
        assert!(at_shore.abs() < 1.5, "at the waterline: {at_shore}");
        assert!((inland - 8.0).abs() < 2.5, "8 m inland: {inland}");
        assert!((sea + 12.0).abs() < 3.0, "12 m out at sea: {sea}");
    }

    /// Hearing is packed in the shore's local frame: the listener, heading, submersion, sea state, wind and sectors.
    #[test]
    fn hearing_puts_the_listener_in_the_local_frame() {
        let setup = crate::gpu_tests::beach_setup();
        let mut map = shore_map_from_setup(&setup);
        let s = settings();
        let mut sectors = [SurfSector::default(); 8];
        sectors[3] = SurfSector { breaking: 0.7, swash: 0.2, foam: 0.4, distance: 6.0 };
        let frame = &setup.frame;
        let eye_w = Vec3::new(frame.at.x, 1.7, frame.at.y);
        let forward_w = Vec3::new(0.0, 0.0, -1.0);
        let f = hearing(frame, 0.0, eye_w, forward_w, &mut map, &sectors, None, &s);
        assert!(f.position[0].abs() < 1e-4 && f.position[2].abs() < 1e-4, "{:?}", f.position);
        assert!((f.position[1] - 1.7).abs() < 1e-4);
        // The test beach faces +Z: forward -Z is along local -Z, away from the beach.
        assert!((f.forward[0]).abs() < 1e-4 && (f.forward[2] + 1.0).abs() < 1e-4, "{:?}", f.forward);
        assert_eq!(f.sectors, sectors);
        assert!((f.sea_state - s.swell.height).abs() < 1e-6);
        assert!((f.wind - 3.2).abs() < 1e-5);
        assert_eq!(f.submersion, 0.0, "ears 1.7 m above the sea");
        // Ears 0.25 m under count as fully submerged; a swim overrides.
        let under = hearing(frame, 0.0, Vec3::new(frame.at.x, -0.25, frame.at.y), forward_w, &mut map, &sectors, None, &s);
        assert!((under.submersion - 1.0).abs() < 1e-6, "{}", under.submersion);
        let swim = hearing(frame, 0.0, eye_w, forward_w, &mut map, &sectors, Some(0.4), &s);
        assert_eq!(swim.submersion, 0.4);
        // The packed frame fits the synth's wire format.
        let mut packed = [0.0f32; sf_audio::surf::FRAME_SIZE];
        sf_audio::surf::pack_frame(&f, &mut packed);
        assert_eq!(packed[sf_audio::surf::FRAME_SECTORS + 3 * 4], 0.7);
    }

    /// The `shore.audio.*` values equal Swash's (what the synth ran on before they were declared) and an override reaches
    /// the synth's tuning, and from there the sound.
    #[test]
    fn the_surf_tunables_default_to_swash_and_an_override_reaches_the_synth() {
        let mut store = Tunables(Store::default());
        for d in sf_shore::TUNABLES {
            store.0.register_any(*d).expect("registers");
        }
        assert_eq!(surf_tuning(&store), Some(SurfTuning::SWASH), "defaults are the old constants");
        let id = store.id_of(&t::AUDIO_OUTPUT_GAIN).expect("registered");
        store.write(id, 0.5, SetBy::User).expect("in range");
        let tuned = surf_tuning(&store).expect("reads");
        assert_eq!(tuned.output_gain, 0.5);
        // The same wind blows quieter through the synth at half the output gain.
        let level = |tuning: &SurfTuning| {
            let mut synth = sf_audio::surf::SurfSynth::new(sf_audio::surf::SAMPLE_RATE, 1);
            synth.set_tuning(tuning);
            let mut frame = [0.0f32; sf_audio::surf::FRAME_SIZE];
            sf_audio::surf::pack_frame(&AudioFrame { wind: 12.0, dt: 0.01, ..AudioFrame::default() }, &mut frame);
            let (mut l, mut r) = ([0.0f32; sf_audio::surf::BLOCK], [0.0f32; sf_audio::surf::BLOCK]);
            let mut peak = 0.0f32;
            for _ in 0..400 {
                synth.set_frame(&frame, 0);
                synth.render(&mut l, &mut r, 0);
                peak = l.iter().chain(r.iter()).fold(peak, |m, v| m.max(v.abs()));
            }
            peak
        };
        let (full, half) = (level(&SurfTuning::SWASH), level(&tuned));
        assert!(full > 1e-4 && half < full * 0.8, "full {full} half {half}");
    }

    /// The `shore.audio` override reaches the bridge: on fills `SurfAudio`, off sets `enabled` false (the synth fades out).
    #[test]
    fn the_audio_switch_override_reaches_the_bridge() {
        let setup = Arc::new(crate::gpu_tests::beach_setup());
        let mut store = Tunables(Store::default());
        for d in sf_shore::TUNABLES {
            store.0.register_any(*d).expect("registers");
        }
        let mut app = App::new();
        let entities = [app.world_mut().spawn_empty().id(), app.world_mut().spawn_empty().id(), app.world_mut().spawn_empty().id()];
        app.insert_resource(store)
            .insert_resource(SurfAudio::default())
            .insert_resource(ShoreSquare(Arc::clone(&setup)))
            .insert_resource(ShoreRuntime::for_test(Arc::clone(&setup), entities))
            .add_systems(Update, drive_shore_audio);
        // Standing at the square's middle, 1.7 m above the sea, looking out to sea (-Z).
        app.world_mut().spawn((GlobalTransform::from_translation(Vec3::new(setup.frame.at.x, 1.7, setup.frame.at.y)), Camera::default(), bevy_camera::Camera3d::default()));
        app.update();
        let frame = app.world().resource::<SurfAudio>().frame.clone();
        assert!(app.world().resource::<SurfAudio>().enabled, "on by default");
        assert!((frame.position[1] - 1.7).abs() < 1e-4 && frame.position[0].abs() < 1e-4, "{:?}", frame.position);
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&sf_shore::tunables::AUDIO).expect("registered");
            t.write(id, false, SetBy::User).expect("in range");
        }
        app.update();
        assert!(!app.world().resource::<SurfAudio>().enabled, "off silences the bridge");
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            let id = t.id_of(&sf_shore::tunables::AUDIO).expect("registered");
            t.write(id, true, SetBy::User).expect("in range");
        }
        app.update();
        assert!(app.world().resource::<SurfAudio>().enabled, "on again");
    }
}
