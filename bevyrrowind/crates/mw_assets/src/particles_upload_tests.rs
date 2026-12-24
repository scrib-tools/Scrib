//! The particle buffer upload (`upload_particles`, `ParticleUpload`): what reaches the GPU equals
//! `ParticleBuffers::data` after every frame, the asset carries the buffer only when it grows,
//! and a frame's write moves only the written runs.

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::render::storage::{ShaderBuffer, ShaderBufferData};
use mw_nif::glam::{Vec3, Vec4};
use mw_nif::particles::Particle;

use super::{BUFFER_CHUNK, GpuParticle, ParticleBuffers, ParticleUpload, Slot, UploadGap, join_runs, upload_particles};

fn world() -> World {
    let mut world = World::new();
    world.init_resource::<Assets<ShaderBuffer>>();
    world.init_resource::<ParticleUpload>();
    world.init_resource::<UploadGap>();
    let buffers = ParticleBuffers::from_world(&mut world);
    world.insert_resource(buffers);
    world
}

fn particles(n: usize, seed: f32) -> Vec<Particle> {
    (0..n)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let f = seed + i as f32;
            Particle { position: Vec3::new(f, f + 0.5, -f), velocity: Vec3::ZERO, age: 0.0, lifetime: 1.0, size: 0.1 * f, color: Vec4::splat(0.25), angle: f }
        })
        .collect()
}

fn asset_bytes(world: &World) -> Vec<u8> {
    let buffers = world.resource::<ParticleBuffers>();
    match &world.resource::<Assets<ShaderBuffer>>().get(&buffers.buffer).unwrap().data {
        ShaderBufferData::Initialized { data, .. } => data.to_vec(),
        ShaderBufferData::Uninitialized(_) => Vec::new(),
    }
}

fn data_bytes(data: &[GpuParticle]) -> Vec<u8> {
    data.iter().flatten().flat_map(|w| w.to_le_bytes()).collect()
}

/// The GPU buffer as the render world would hold it: rebuilt from the asset when the asset
/// changed (`prepare_assets`), then patched with this frame's `ParticleUpload` (`write_particle_upload`).
struct Gpu {
    bytes: Vec<u8>,
    asset_seen: Vec<u8>,
    asset_uploads: usize,
    range_bytes: usize,
}

impl Gpu {
    fn new(world: &World) -> Self {
        let bytes = asset_bytes(world);
        Self { asset_seen: bytes.clone(), bytes, asset_uploads: 0, range_bytes: 0 }
    }

    fn frame(&mut self, world: &mut World) {
        world.run_system_once(upload_particles).unwrap();
        let asset = asset_bytes(world);
        if asset != self.asset_seen {
            self.bytes.clone_from(&asset);
            self.asset_seen = asset;
            self.asset_uploads += 1;
        }
        let upload = world.resource::<ParticleUpload>();
        for (offset, bytes) in upload.writes() {
            let at = usize::try_from(offset).unwrap();
            assert!(at + bytes.len() <= self.bytes.len(), "range past the buffer");
            self.bytes[at..at + bytes.len()].copy_from_slice(bytes);
            self.range_bytes += bytes.len();
        }
        let want = data_bytes(&world.resource::<ParticleBuffers>().data);
        assert_eq!(self.bytes, want, "the GPU buffer differs from the particle data");
    }
}

#[test]
fn gpu_buffer_matches_the_data_every_frame() {
    let mut world = world();
    let mut gpu = Gpu::new(&world);
    let mut written = [0u32; 8];
    let mut slots: Vec<Slot> = Vec::new();
    // Frame 1: eight emitters of 64 particles start (fits the first chunk).
    {
        let mut b = world.resource_mut::<ParticleBuffers>();
        for _ in 0..8 {
            slots.push(b.allocate(40));
        }
    }
    gpu.frame(&mut world);
    // Frames 2-20: a few emitters write, shrinking and growing their counts; one is freed and its slot reused.
    for frame in 0..19_usize {
        {
            let mut b = world.resource_mut::<ParticleBuffers>();
            for (i, slot) in slots.iter().enumerate() {
                if (i + frame).is_multiple_of(3) {
                    #[allow(clippy::cast_precision_loss)]
                    let p = particles(((frame * 7 + i * 5) % 40) + usize::from(frame.is_multiple_of(4)), frame as f32);
                    b.write(*slot, &p, &mut written[i]);
                }
            }
            if frame == 6 {
                b.release(slots[2]);
                slots[2] = b.allocate(33);
                written[2] = 0;
            }
        }
        gpu.frame(&mut world);
    }
    // Growth past the first chunk: the asset carries the whole buffer once.
    let before = gpu.asset_uploads;
    {
        let mut b = world.resource_mut::<ParticleBuffers>();
        let big = b.allocate(BUFFER_CHUNK);
        let mut w = 0;
        b.write(big, &particles(100, 3.0), &mut w);
        b.write(slots[0], &particles(3, 9.0), &mut written[0]);
    }
    gpu.frame(&mut world);
    assert_eq!(gpu.asset_uploads, before + 1, "growth goes through the asset");
    // And writes after it go by range again.
    {
        let mut b = world.resource_mut::<ParticleBuffers>();
        b.write(slots[5], &particles(12, 1.0), &mut written[5]);
    }
    gpu.frame(&mut world);
    assert_eq!(gpu.asset_uploads, before + 1);
    // A frame with no write sends nothing.
    let sent = gpu.range_bytes;
    gpu.frame(&mut world);
    assert_eq!(gpu.range_bytes, sent);
}

#[test]
fn one_write_uploads_only_its_slot() {
    let mut world = world();
    let mut gpu = Gpu::new(&world);
    let slots: Vec<Slot> = {
        let mut b = world.resource_mut::<ParticleBuffers>();
        (0..16).map(|_| b.allocate(64)).collect()
    };
    gpu.frame(&mut world);
    let uploads = gpu.asset_uploads;
    let mut written = 0;
    world.resource_mut::<ParticleBuffers>().write(slots[9], &particles(10, 2.0), &mut written);
    gpu.frame(&mut world);
    let upload = world.resource::<ParticleUpload>();
    assert_eq!(upload.runs, [(u64::from(slots[9].first) * 48, 10 * 48)]);
    assert_eq!(upload.bytes.len(), 10 * 48);
    assert_eq!(gpu.asset_uploads, uploads, "a write within the buffer leaves the asset alone");
    // Shrinking to 4 clears the 6 stale particles: they are part of the span.
    world.resource_mut::<ParticleBuffers>().write(slots[9], &particles(4, 5.0), &mut written);
    gpu.frame(&mut world);
    assert_eq!(world.resource::<ParticleUpload>().bytes.len(), 10 * 48);
}

/// Two emitters at the two ends of a large buffer: only what they wrote goes up, not what lies between.
/// With the largest gap everything between them does, in one write.
#[test]
fn far_apart_writes_leave_what_lies_between_alone() {
    let mut world = world();
    let mut gpu = Gpu::new(&world);
    let slots: Vec<Slot> = {
        let mut b = world.resource_mut::<ParticleBuffers>();
        (0..600).map(|_| b.allocate(64)).collect()
    };
    gpu.frame(&mut world);
    let mut written = [0; 2];
    for (gap, runs, bytes) in [(256, 2, 2 * 10 * 48), (1_000_000, 1, (599 * 64 + 10) * 48)] {
        world.resource_mut::<UploadGap>().0 = gap;
        {
            let mut b = world.resource_mut::<ParticleBuffers>();
            b.write(slots[599], &particles(10, 2.0), &mut written[0]);
            b.write(slots[0], &particles(10, 7.0), &mut written[1]);
        }
        gpu.frame(&mut world);
        let upload = world.resource::<ParticleUpload>();
        assert_eq!((upload.runs.len(), upload.bytes.len()), (runs, bytes), "gap {gap}");
    }
}

#[test]
fn runs_join_when_they_touch_overlap_or_nearly_meet() {
    let joined = |runs: &[(u32, u32)], gap| {
        let mut runs = runs.to_vec();
        join_runs(&mut runs, gap);
        runs
    };
    assert_eq!(joined(&[(40, 50), (0, 10), (10, 20)], 0), [(0, 20), (40, 50)]);
    assert_eq!(joined(&[(0, 30), (5, 10), (29, 31)], 0), [(0, 31)], "one inside another keeps the longer end");
    assert_eq!(joined(&[(0, 10), (20, 30), (41, 50)], 10), [(0, 30), (41, 50)]);
    assert_eq!(joined(&[], 10), []);
}

/// The live tunable reaches the upload.
#[test]
fn the_gap_follows_its_tunable() {
    use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin};
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    super::add_tunables(&mut app);
    app.update();
    assert_eq!(app.world().resource::<UploadGap>().0, 256);
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id_of(&super::UPLOAD_GAP).unwrap();
    tunables.write(id, 7, SetBy::Code).unwrap();
    app.update();
    assert_eq!(app.world().resource::<UploadGap>().0, 7);
}

/// Bytes moved per frame before and after, for a town-sized buffer (600 emitter slots) where 40
/// emitters in view write: clustered (one streamed-in block) and scattered over the whole buffer (the
/// worst case for one span: it was then the whole buffer). The old path copied the whole buffer three times a
/// frame (into the asset, a fresh clone at extract, a staging buffer of the full size); the new one
/// copies the written runs into reused vectors and stages only it. Times the main-world part only (the
/// render part needs a GPU).
#[test]
#[ignore = "measurement: particle upload bytes and main-world time per frame"]
fn measure_particle_upload() {
    for (name, stride) in [("clustered", 1_usize), ("scattered", 15)] {
        let mut world = world();
        let slots: Vec<Slot> = {
            let mut b = world.resource_mut::<ParticleBuffers>();
            (0..600).map(|_| b.allocate(64)).collect()
        };
        world.run_system_once(upload_particles).unwrap();
        let full = world.resource::<ParticleBuffers>().data.len() * 48;
        let mut written = vec![0u32; slots.len()];
        let mut times = Vec::new();
        let mut bytes = 0;
        for frame in 0..200 {
            {
                let mut b = world.resource_mut::<ParticleBuffers>();
                for k in 0..40 {
                    let i = (300 + k * stride + frame % 3) % slots.len();
                    b.write(slots[i], &particles(30, 1.0), &mut written[i]);
                }
            }
            let t = std::time::Instant::now();
            world.run_system_once(upload_particles).unwrap();
            times.push(t.elapsed().as_secs_f64() * 1e6);
            bytes += world.resource::<ParticleUpload>().bytes.len();
        }
        times.sort_by(f64::total_cmp);
        println!("{name}: buffer {full} B (old path: x3 a frame), sent {} B a frame, upload_particles median {:.1} us", bytes / 200, times[times.len() / 2]);
    }
}
