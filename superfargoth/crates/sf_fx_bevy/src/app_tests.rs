//! The effects drawn by the real renderer without a window, on whatever adapter there is, a CPU one too. Numbers only (something is
//! drawn there, nothing there); how it looks is the owner's.
//! The ones that read pictures back are ignored: the server's software adapter (Basic Render Driver) gave none within their limits.
//! Run them on a card: `test -p sf_fx_bevy --lib -- --ignored app_tests`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache, PipelineDescriptor, TextureFormat, TextureUsages};
use bevy::render::settings::WgpuSettings;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::shader::ShaderCacheError;
use bevy::time::TimeUpdateStrategy;
use bevy::window::ExitCondition;
use bevy_math::DVec3;
use sf_coords::WorldPos;
use sf_fx::{Blend, EffectDef, EmitterDef, Facing, Light, Shape, Spawn};
use sf_records::{RecordDb, RecordId};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::big_space::prelude::*;
use sf_world_bevy::{WorldspaceId, WorldspaceRoot, to_grid, world_grid};

use crate::effects::Variant;
use crate::pool::Births;
use crate::{FxKey, FxLibrary, FxPlace, FxPlugin, FxRequest, FxStats, ParticlesPlugin, PlayFx};

const SIZE: UVec2 = UVec2::new(240, 160);
/// The eye, far from the world's origin, looking along -Z. The picture is 12 m by 8 m in the plane 10 m before it.
const EYE: DVec3 = DVec3::new(40_000.0, 50.0, -20_000.0);

struct Shot(Vec<[u8; 4]>);

impl Shot {
    /// The most of each channel within `half` pixels of the place `right`, `up` metres from the middle.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn at(&self, right: f32, up: f32, half: i32) -> [u8; 3] {
        let (x, y) = ((120.0 + right * 20.0) as i32, (80.0 - up * 20.0) as i32);
        let mut most = [0; 3];
        for (x, y) in (y - half..y + half).flat_map(|y| (x - half..x + half).map(move |x| (x, y))) {
            if (0..240).contains(&x) && (0..160).contains(&y) {
                let p = self.0[(y * 240 + x) as usize];
                most = std::array::from_fn(|c| most[c].max(p[c]));
            }
        }
        most
    }

    fn lit(&self) -> usize {
        self.0.iter().filter(|p| p[..3].iter().any(|v| *v > 8)).count()
    }

    fn apart(&self, other: &Self) -> usize {
        self.0.iter().zip(&other.0).filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > 8)).count()
    }
}

struct Stage {
    app: App,
    target: Handle<Image>,
    root: Entity,
    origin: Entity,
    effects: Vec<(String, EffectDef)>,
}

fn there(right: f64, up: f64) -> WorldPos {
    WorldPos::from_f64(EYE + DVec3::new(right, up, -10.0))
}

/// A still card of 0.5 m that glows in `color`, for `life` seconds.
fn card(spawn: Spawn, color: [f32; 4], life: f32) -> EmitterDef {
    EmitterDef {
        spawn,
        shape: Shape::Point,
        speed: (0.0, 0.0),
        life_s: (life, life),
        gravity: 0.0,
        pull: [0.0; 3],
        drag: 0.0,
        wind: 0.0,
        size_m: vec![(0.0, 0.5)],
        grow_s: 0.0,
        fade_s: 0.0,
        color: vec![(0.0, color)],
        start_deg: (0.0, 0.0),
        spin_deg_s: 0.0,
        clings: false,
        blend: Blend::Blend,
        light: Light::Glow { nits: 0.0, on_screen: 1.0 },
        facing: Facing::Camera,
        stretch_s: 0.0,
        tall: 1.0,
        lean: 0.0,
        sway: None,
        lies_s: (0.0, 0.0),
        in_water: false,
        soft_m: 0.0,
        texture: None,
        erode: None,
        flipbook: None,
        volume: None,
        coronet: None,
        core: None,
        cover: None,
        capacity: 64,
        inherit_tint: true,
        inherit_size: true,
    }
}

const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];

impl Stage {
    fn new(effects: Vec<(String, EmitterDef)>) -> Self {
        Self::with(effects, |_| {})
    }

    /// With the plugins `more` adds.
    fn with(effects: Vec<(String, EmitterDef)>, more: impl FnOnce(&mut App)) -> Self {
        let mut app = App::new();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let info = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("an adapter, llvmpipe will do").get_info();
        eprintln!("adapter: {} ({:?}, {:?})", info.name, info.backend, info.device_type);
        let files = std::env::temp_dir().join(format!("sf_fx_bevy_{}", std::process::id()));
        std::fs::create_dir_all(&files).unwrap();
        // Its left half is there, its right half is not.
        let half = Image::new(
            wgpu::Extent3d { width: 8, height: 8, depth_or_array_layers: 1 },
            wgpu::TextureDimension::D2,
            (0..64).flat_map(|i| if i % 8 < 4 { [255; 4] } else { [255, 255, 255, 0] }).collect(),
            TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::all(),
        );
        let file = files.join("half.png");
        if !file.exists() {
            half.try_into_dynamic().unwrap().save(&file).unwrap();
        }
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .set(AssetPlugin { file_path: files.to_string_lossy().into_owned(), ..default() })
                .set(RenderPlugin { render_creation: WgpuSettings { backends: Some(info.backend.into()), ..default() }.into(), ..default() })
                .disable::<TransformPlugin>()
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<PipelinedRenderingPlugin>(),
        )
        .add_plugins((sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins, TunablesPlugin, FxPlugin))
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
        more(&mut app);
        let world = app.world_mut();
        let mut image = Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let target = world.resource_mut::<Assets<Image>>().add(image);
        let root = world.spawn((BigSpaceRootBundle { grid: world_grid(), ..default() }, WorldspaceRoot { id: WorldspaceId::new("here"), layer: 3 }, Visibility::Visible)).id();
        let eye = to_grid(WorldPos::from_f64(EYE));
        let origin = world.spawn((FloatingOrigin, eye, ChildOf(root))).id();
        world.spawn((
            Camera3d::default(),
            Projection::from(PerspectiveProjection { fov: 2.0 * 0.4_f32.atan(), ..default() }),
            bevy::core_pipeline::tonemapping::Tonemapping::None,
            Msaa::Off,
            RenderTarget::Image(target.clone().into()),
            bevy::camera::visibility::RenderLayers::from_layers(&[0, 3]),
            eye,
            ChildOf(root),
        ));
        app.finish();
        app.cleanup();
        let mut stage = Self { app, target, root, origin, effects: Vec::new() };
        stage.tune("fx.enabled", "true");
        for (id, emitter) in effects {
            stage.set(&id, EffectDef { max_distance_m: 60.0, emitters: vec![emitter] });
        }
        stage
    }

    /// A tunable's override, as from the console; it holds from the second frame on.
    fn tune(&mut self, name: &str, value: &str) {
        self.app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
        self.run(2);
    }

    /// The file of `id` says `def` now.
    fn set(&mut self, id: &str, def: EffectDef) {
        self.effects.retain(|e| e.0 != id);
        self.effects.push((id.to_owned(), def));
        let mut db = RecordDb::new();
        sf_fx::register_kinds(&mut db).unwrap();
        let source = db.add_source("test", &[]);
        for (id, def) in &self.effects {
            db.define(source, RecordId::new(id), def.clone()).unwrap();
        }
        assert_eq!(self.app.world_mut().resource_mut::<FxLibrary>().0.refill(&db), Vec::<String>::new());
    }

    fn play(&mut self, id: &str, at: FxPlace, key: Option<u64>) {
        self.app.world_mut().write_message(FxRequest::Play(PlayFx { key: key.map(FxKey), ..PlayFx::new(RecordId::new(id), at) }));
    }

    fn stop(&mut self, key: u64) {
        self.app.world_mut().write_message(FxRequest::Stop(FxKey(key)));
    }

    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            self.app.update();
        }
    }

    fn stats(&self) -> FxStats {
        *self.app.world().resource::<FxStats>()
    }

    fn instances(&mut self) -> usize {
        self.app.world_mut().query::<&Births>().iter(self.app.world()).count()
    }

    /// Until `n` particles live and can be seen (a stream simulates before its shader draws); no pipeline may fail.
    fn wait(&mut self, n: u32) {
        let begin = Instant::now();
        while self.stats().particles < n || compiling(&self.app) {
            self.app.update();
            let failed = failures(&self.app);
            assert!(failed.is_empty(), "{failed:?}");
            assert!(begin.elapsed() < Duration::from_secs(120), "{:?}", self.stats());
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The picture now; time stands still while it is fetched.
    fn shoot(&mut self) -> Shot {
        let bytes = self.fetch(self.target.clone());
        let stride = bytes.len() / SIZE.y as usize;
        Shot(bytes.chunks_exact(stride).flat_map(|row| row.as_chunks::<4>().0[..SIZE.x as usize].to_vec()).collect())
    }

    /// What is in `picture` now.
    fn fetch(&mut self, picture: Handle<Image>) -> Vec<u8> {
        let got: Arc<Mutex<Vec<u8>>> = Arc::default();
        self.app.world_mut().resource_mut::<Time<Virtual>>().pause();
        let sink = got.clone();
        let reader = self.app.world_mut().spawn(Readback::texture(picture)).observe(move |e: On<ReadbackComplete>| e.data.clone_into(&mut sink.lock().unwrap())).id();
        for _ in 0..200 {
            self.app.update();
            if !got.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.app.world_mut().despawn(reader);
        self.app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        got.lock().unwrap().clone()
    }
}

/// Whether a pipeline that draws particles is not there yet.
fn compiling(app: &App) -> bool {
    let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
    cache.pipelines().any(|p| {
        let waits = !matches!(p.state, CachedPipelineState::Ok(_));
        waits && matches!(&p.descriptor, PipelineDescriptor::RenderPipelineDescriptor(d) if d.label.as_deref().is_some_and(|l| l.starts_with("hanabi:")))
    })
}

/// What is broken; a shader that has only not arrived yet is not.
fn failures(app: &App) -> Vec<String> {
    let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
    cache.pipelines().filter_map(|p| match &p.state {
        CachedPipelineState::Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable) => None,
        CachedPipelineState::Err(e) => Some(format!("{e} {e:?}")),
        _ => None,
    }).collect()
}

/// Every shader and every size there can be, each on its own place in one picture. A card with a picture shows its left half alone.
#[test]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
#[ignore = "needs a GPU adapter"]
fn every_variant_compiles_and_draws() {
    let variants: Vec<Variant> = Variant::all().collect();
    let effects = variants.iter().enumerate().map(|(i, v)| {
        let def = EmitterDef { blend: v.blend, facing: v.facing, texture: v.textured.then(|| "half.png".to_owned()), soft_m: if v.soft { 0.5 } else { 0.0 }, capacity: v.capacity, ..card(Spawn::Rate(20.0), GREEN, 2.0) };
        assert_eq!(Variant::of(&def), *v);
        (format!("v{i}"), def)
    });
    let mut stage = Stage::new(effects.collect());
    let place = |i: usize| ((i % 8) as f64 * 1.4 - 4.9, (i / 8) as f64 * 1.3 - 3.25);
    let empty = stage.shoot().lit();
    for i in 0..variants.len() {
        let (right, up) = place(i);
        stage.play(&format!("v{i}"), FxPlace::World(there(right, up)), Some(i as u64));
    }
    stage.wait(variants.len() as u32 * 20);
    stage.run(30);
    let shot = stage.shoot();
    let pipelines = {
        let cache = stage.app.sub_app(RenderApp).world().resource::<PipelineCache>();
        cache.pipelines().filter(|p| matches!(p.state, CachedPipelineState::Ok(_)) && format!("{:?}", p.descriptor).contains("hanabi:pipeline:")).count()
    };
    eprintln!("{} variants, {pipelines} pipelines of theirs, {} pixels lit, {empty} before", variants.len(), shot.lit());
    assert!(empty == 0 && pipelines >= 8, "{empty} {pipelines}");
    for (i, v) in variants.iter().enumerate() {
        let (right, up) = (place(i).0 as f32, place(i).1 as f32);
        assert!(shot.at(right - 0.1, up, 1)[1] > 60, "{v:?}: nothing drawn");
        assert_eq!(shot.at(right + 0.7, up, 2)[1], 0, "{v:?}: drawn beside its place");
        if v.textured && v.facing == Facing::Camera {
            assert!(shot.at(right + 0.12, up, 1)[1] < 20, "{v:?}: not its picture");
        }
    }
}

/// The check above can fail: a shader that is no shader is found.
#[test]
fn a_broken_shader_is_reported() {
    use bevy_hanabi::prelude::*;
    let mut stage = Stage::new(Vec::new());
    let mut asset = Variant::of(&card(Spawn::Burst(1), RED, 1.0)).asset();
    asset = asset.update(crate::effects::Broken);
    let handle = stage.app.world_mut().resource_mut::<Assets<EffectAsset>>().add(asset);
    let fog = stage.app.world().resource::<sf_render_order_bevy::TranslucentFog>().volume.clone();
    stage.app.world_mut().spawn((ParticleEffect::new(handle), EffectMaterial { images: vec![fog] }, to_grid(there(0.0, 0.0)), ChildOf(stage.root)));
    let begin = Instant::now();
    while failures(&stage.app).is_empty() && begin.elapsed() < Duration::from_secs(60) {
        stage.run(1);
        std::thread::sleep(Duration::from_millis(2));
    }
    let failed = failures(&stage.app);
    eprintln!("reported: {failed:.300?}");
    assert!(failed.len() == 1 && failed[0].contains("no_such_name"), "{failed:?}");
}

/// The first burst of a new shader is there to be seen, though it lives far shorter than the shader takes to compile. Then the origin
/// of the render space moves by some cells and the picture stays.
#[test]
#[ignore = "needs a GPU adapter"]
fn stays_put_when_the_origin_moves() {
    let moving = EmitterDef { speed: (0.5, 1.0), life_s: (0.3, 0.3), ..card(Spawn::Burst(20), RED, 0.3) };
    let mut stage = Stage::new(vec![("puff".to_owned(), moving), ("fire".to_owned(), card(Spawn::Rate(30.0), GREEN, 0.5))]);
    stage.play("puff", FxPlace::World(there(-2.0, 0.0)), None);
    stage.wait(20);
    stage.play("fire", FxPlace::World(there(2.0, 0.0)), Some(1));
    stage.run(8);
    let before = stage.shoot();
    assert!(before.at(-2.0, 0.0, 6)[0] > 60 && before.at(2.0, 0.0, 4)[1] > 60, "{:?} {:?}", before.at(-2.0, 0.0, 6), before.at(2.0, 0.0, 4));
    let at = |stage: &mut Stage| stage.app.world_mut().query_filtered::<&GlobalTransform, With<Births>>().iter(stage.app.world()).next().unwrap().translation();
    let was = at(&mut stage);
    let to = to_grid(WorldPos::from_f64(EYE + DVec3::new(900.0, 0.0, 1500.0)));
    let origin = stage.origin;
    stage.app.world_mut().entity_mut(origin).insert(to);
    let after = stage.shoot();
    let (moved, changed) = (was.distance(at(&mut stage)), before.apart(&after));
    eprintln!("the origin moved {moved:.0} m, {changed} pixels changed of {} lit", before.lit());
    assert!(moved > 500.0 && changed < 40, "{moved} {changed}");
    stage.run(30);
    let later = stage.shoot();
    assert!(later.at(-2.0, 0.0, 10)[0] == 0 && later.at(2.0, 0.0, 4)[1] > 60, "the burst is over, the fire burns where it was");
}

/// What it leaves along its way stays when it is gone, then its instance waits for the next one.
#[test]
#[ignore = "needs a GPU adapter"]
fn trail_outlives_its_emitter() {
    let mut stage = Stage::new(vec![("trail".to_owned(), EmitterDef { capacity: 512, ..card(Spawn::PerMetre(10.0), GREEN, 1.0) })]);
    let root = stage.root;
    let bolt = stage.app.world_mut().spawn((to_grid(there(-4.0, 0.0)), ChildOf(root))).id();
    stage.play("trail", FxPlace::Follow { entity: bolt, offset: Vec3::ZERO }, None);
    // Until it could be seen.
    for _ in 0..600 {
        stage.run(1);
        std::thread::sleep(Duration::from_millis(1));
    }
    for i in 1..=20 {
        stage.app.world_mut().entity_mut(bolt).insert(to_grid(there(-4.0 + 0.4 * f64::from(i), 0.0)));
        stage.run(1);
    }
    stage.app.world_mut().despawn(bolt);
    stage.run(5);
    let (shot, stats) = (stage.shoot(), stage.stats());
    eprintln!("{stats:?}, {} pixels lit", shot.lit());
    assert_eq!((stats.running, stats.idle), (1, 0));
    assert!((70..=80).contains(&stats.particles), "80 on 8 m: {stats:?}");
    for right in [-3.5, -1.0, 1.0, 3.5] {
        assert!(shot.at(right, 0.0, 3)[1] > 60 && shot.at(right, 1.5, 6)[1] == 0, "at {right}");
    }
    stage.run(70);
    assert_eq!((stage.stats(), stage.shoot().lit()), (FxStats { running: 0, idle: 1, particles: 0 }, 0));
    let bolt = stage.app.world_mut().spawn((to_grid(there(0.0, 0.0)), ChildOf(root))).id();
    stage.play("trail", FxPlace::Follow { entity: bolt, offset: Vec3::ZERO }, None);
    stage.run(2);
    assert_eq!((stage.instances(), stage.stats().idle), (1, 0), "the same instance again");
}

/// A saved file shows on what runs: its numbers at once, another shader too. A stop ends the births, the switch everything.
#[test]
#[ignore = "needs a GPU adapter"]
fn reload_applies_and_switch_off_clears() {
    let mut stage = Stage::new(vec![("fire".to_owned(), card(Spawn::Rate(30.0), RED, 0.5))]);
    let with = |e: EmitterDef| EffectDef { max_distance_m: 60.0, emitters: vec![e] };
    stage.play("fire", FxPlace::World(there(0.0, 0.0)), Some(7));
    stage.play("fire", FxPlace::World(there(0.0, 0.0)), None);
    stage.play("nothing", FxPlace::World(there(0.0, 0.0)), None);
    stage.play("fire", FxPlace::World(there(0.0, 80.0)), Some(8));
    stage.wait(10);
    stage.run(10);
    let red = stage.shoot().at(0.0, 0.0, 3);
    assert!(red[0] > 60 && red[1] == 0 && stage.stats().running == 1, "one of four may start: {red:?} {:?}", stage.stats());
    stage.set("fire", with(card(Spawn::Rate(30.0), GREEN, 0.5)));
    stage.run(2);
    let green = stage.shoot().at(0.0, 0.0, 3);
    assert!(green[1] > 60 && green[0] == 0 && stage.stats().running == 1, "{green:?}");
    stage.set("fire", with(EmitterDef { blend: Blend::Add, ..card(Spawn::Rate(30.0), RED, 0.5) }));
    stage.run(1);
    assert_eq!(stage.stats().running, 2, "the old particles live on beside the new shader's");
    stage.run(40);
    stage.wait(10);
    stage.run(10);
    let added = stage.shoot().at(0.0, 0.0, 3);
    assert!(added[0] > 60 && added[1] == 0 && stage.stats().running == 1, "{added:?} {:?}", stage.stats());

    stage.tune("fx.enabled", "false");
    stage.play("fire", FxPlace::World(there(0.0, 0.0)), Some(9));
    stage.run(2);
    assert_eq!((stage.instances(), stage.shoot().lit(), stage.stats()), (0, 0, FxStats::default()));
    stage.tune("fx.enabled", "true");
    stage.play("fire", FxPlace::World(there(0.0, 0.0)), Some(9));
    stage.wait(5);
    stage.stop(9);
    stage.run(40);
    assert_eq!(stage.stats().running, 0);
}

/// Within one frame too: a stop ends what came before it, not what comes after.
#[test]
#[ignore = "needs a GPU adapter"]
fn requests_of_one_frame_keep_their_order() {
    let mut stage = Stage::new(vec![("red".to_owned(), card(Spawn::Rate(30.0), RED, 0.2)), ("green".to_owned(), card(Spawn::Rate(30.0), GREEN, 0.2))]);
    let here = FxPlace::World(there(0.0, 0.0));
    stage.play("red", here, Some(1));
    stage.wait(3);
    stage.stop(1);
    stage.play("green", here, Some(1));
    stage.play("green", here, Some(2));
    stage.stop(2);
    stage.run(30);
    stage.wait(3);
    assert_eq!(stage.stats().running, 1, "the one asked for after its stop: {:?}", stage.stats());
    // The shader may still be compiling: it simulates before it can be seen.
    let (begin, mut shot) = (Instant::now(), [0; 3]);
    while shot == [0; 3] && begin.elapsed() < Duration::from_secs(60) {
        stage.run(5);
        shot = stage.shoot().at(0.0, 0.0, 3);
    }
    eprintln!("seen after {:?}", begin.elapsed());
    assert!(shot[1] > 60 && shot[0] == 0, "{shot:?}");
    stage.play("red", here, Some(1));
    stage.stop(1);
    stage.run(30);
    assert_eq!(stage.stats().running, 0, "played, then stopped: nothing is left");
}

/// Over budget the far ones give way, and the ones that wait cost no more than the budget allows.
#[test]
fn the_budget_keeps_the_nearest() {
    let mut stage = Stage::new(vec![("fire".to_owned(), card(Spawn::Rate(30.0), RED, 0.5))]);
    stage.tune("fx.max_instances", "3");
    for i in 0_u32..6 {
        let far = WorldPos::from_f64(EYE + DVec3::new(0.0, 0.0, -10.0 - 5.0 * f64::from(i)));
        stage.play("fire", FxPlace::World(far), Some(u64::from(i)));
    }
    stage.run(3);
    let mut far: Vec<f32> = stage.app.world_mut().query_filtered::<&GlobalTransform, With<Births>>().iter(stage.app.world()).map(|t| -t.translation().z).collect();
    far.sort_by(f32::total_cmp);
    let nearest = far[0];
    assert_eq!(far.iter().map(|f| (f - nearest).round()).collect::<Vec<_>>(), [0.0, 5.0, 10.0]);
    stage.tune("fx.distance_scale", "0.1");
    stage.play("fire", FxPlace::World(there(0.0, 0.0)), None);
    stage.play("fire", FxPlace::World(WorldPos::from_f64(EYE + DVec3::new(0.0, 0.0, -7.0))), Some(10));
    stage.play("fire", FxPlace::World(WorldPos::from_f64(EYE + DVec3::new(0.0, 0.0, -5.0))), Some(9));
    stage.tune("fx.max_instances", "9");
    assert_eq!(stage.stats().running, 4, "of the last three only the one at 5 m starts: 60 m by its file, 6 m by the tunable");
    // Each may have 15 alive at once.
    stage.tune("fx.max_particles", "20");
    stage.run(2);
    assert_eq!((stage.stats().running, stage.instances()), (1, 1));
}

/// A test player's app has no renderer: the particles must not ask for one when the app is finished.
#[test]
fn an_app_without_a_renderer_can_be_finished() {
    let mut app = App::new();
    app.add_plugins(AssetPlugin::default()).init_asset::<Mesh>().init_asset::<Image>().init_asset::<Shader>();
    app.add_plugins(ParticlesPlugin);
    app.finish();
    app.cleanup();
}

#[path = "standing_tests.rs"]
mod standing_tests;

/// A wall `behind` metres after the plane the cards are in, with the light of none.
fn wall(stage: &mut Stage, behind: f64) {
    let world = stage.app.world_mut();
    let mesh = world.resource_mut::<Assets<Mesh>>().add(Rectangle::new(12.0, 8.0));
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::BLACK, unlit: true, ..default() });
    let at = to_grid(WorldPos::from_f64(EYE + DVec3::new(0.0, 0.0, -10.0 - behind)));
    world.spawn((Mesh3d(mesh), MeshMaterial3d(material), at, ChildOf(stage.root)));
}

/// Before a wall a soft card fades and a hard one does not; away from it both are whole. The scene's depth is copied only meanwhile.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_soft_card_fades_before_a_wall() {
    for msaa in [Msaa::Off, Msaa::Sample4] {
        let shot = |behind: f64| {
            let soft = |textured: bool| EmitterDef { soft_m: 1.0, texture: textured.then(|| "half.png".to_owned()), ..card(Spawn::Burst(1), GREEN, 100.0) };
            let mut stage = Stage::new(vec![("hard".into(), card(Spawn::Burst(1), GREEN, 100.0)), ("soft".into(), soft(false)), ("picture".into(), soft(true)), ("rich".into(), EmitterDef { core: Some([0.0, 1.0, 0.0]), ..soft(false) })]);
            let mut views = stage.app.world_mut().query::<&mut Msaa>();
            for mut m in views.iter_mut(stage.app.world_mut()) {
                *m = msaa;
            }
            wall(&mut stage, behind);
            stage.run(3);
            let asks = |stage: &Stage| stage.app.world().resource::<sf_render_order_bevy::SceneDepth>().seen_by.is_some();
            assert!(!asks(&stage), "nothing soft runs yet");
            for (id, right) in [("hard", -3.0), ("soft", 0.0), ("picture", 3.0), ("rich", 1.5)] {
                stage.play(id, FxPlace::World(there(right, 0.0)), None);
            }
            stage.wait(4);
            stage.run(5);
            assert!(asks(&stage));
            let shot = stage.shoot();
            [-3.0, 0.0, 2.9, 1.5].map(|right| shot.at(right, 0.0, 2)[1])
        };
        let (near, far) = (shot(0.2), shot(5.0));
        eprintln!("{msaa:?}: near the wall {near:?}, away {far:?}");
        assert!(far.iter().all(|v| *v > 200), "{msaa:?} {far:?}");
        assert!(near[0] > 200, "{msaa:?} {near:?}");
        // At a fifth of its way 0.1 of it is left, 89 of 255 as sRGB.
        assert!(near[1..].iter().all(|v| (60..120).contains(v)), "{msaa:?} {near:?}");
    }
}

/// Smoke beside a lamp is lit by it, in its colour; smoke out of its reach is dark.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_lamp_lights_smoke_near_it() {
    let smoke = EmitterDef { light: Light::Lit, ..card(Spawn::Burst(1), [1.0, 1.0, 1.0, 1.0], 100.0) };
    let mut stage = Stage::new(vec![("smoke".into(), smoke)]);
    stage.app.insert_resource(GlobalAmbientLight { brightness: 0.0, ..default() });
    let light = PointLight { color: Color::linear_rgb(1.0, 0.0, 0.0), intensity: 4_000_000.0, range: 3.0, ..default() };
    let at = to_grid(WorldPos::from_f64(EYE + DVec3::new(-4.0, 0.0, -10.0)));
    stage.app.world_mut().spawn((light, at, ChildOf(stage.root)));
    for right in [-3.0, 3.0] {
        stage.play("smoke", FxPlace::World(there(right, 0.0)), None);
    }
    stage.wait(2);
    stage.run(5);
    let shot = stage.shoot();
    let (near, far) = (shot.at(-3.0, 0.0, 2), shot.at(3.0, 0.0, 2));
    assert!(near[0] > 60 && near[1] < 10, "{near:?}");
    assert_eq!(far, [0; 3]);
}

/// BG-577: with the camera's ambient at 0 and the sun behind the clouds, lit particles still get the light of the sky, at any hour;
/// where no sky is told, a share of the lights as before.
#[test]
fn the_sky_lights_lit_particles_without_a_sun() {
    use bevy_ecs::system::RunSystemOnce;
    let lit = EmitterDef { light: Light::Lit, ..card(Spawn::Burst(1), [1.0; 4], 1.0) };
    let mut world = World::new();
    world.insert_resource(GlobalAmbientLight { brightness: 0.0, ..default() });
    world.insert_resource(sf_render_order_bevy::TranslucentFog { volume: Handle::default(), params: sf_render_order_bevy::NO_FOG });
    world.init_resource::<sf_render_order_bevy::Landing>();
    let light = |world: &mut World| {
        let def = lit.clone();
        let at = WorldPos::from_f64(EYE);
        world.run_system_once(move |weather: crate::pool::Weather| weather.lights(None, 0.25, true).on(&def, at, 0.1, at)).unwrap()
    };
    assert_eq!(light(&mut world), Vec3::ZERO, "no sky, no sun");
    let lux = Vec3::new(300.0, 330.0, 400.0);
    world.insert_resource(sf_render_order_bevy::SkyIrradiance(Some(lux)));
    assert!((light(&mut world) - lux / std::f32::consts::PI).abs().max_element() < 1e-2, "as a white level surface sends it on");
}

#[path = "landing_tests.rs"]
mod landing_tests;

#[path = "flame_tests.rs"]
mod flame_tests;
#[path = "coronet_tests.rs"]
mod coronet_tests;

#[path = "book_tests.rs"]
mod book_tests;

#[path = "rich_tests.rs"]
mod rich_tests;

#[path = "loose_tests.rs"]
mod loose_tests;
#[path = "water_tests.rs"]
mod water_tests;

/// How much of an effect one sees against a wall of a plain colour in the same light: `FX_FILE` names a file of `sf.fx.effect` records (its whole path).
/// A line per wall and moment: the area that differs by more than 10 of 255 levels, how much of it lies more than 0.35 m aside (where the
/// back of who struck, seen from behind, no longer hides it), and the most any pixel differs.
#[test]
#[ignore = "measurement: needs a GPU adapter and FX_FILE"]
fn how_much_a_burst_shows() {
    let Ok(file) = std::env::var("FX_FILE") else { return };
    let mut db = RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    let source = db.add_source("file", &[]);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(sf_records::apply_record_file(&mut db, source, &text, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
    let mut stage = Stage::new(vec![]);
    // Two metres before the eye a pixel is a centimetre wide.
    let near = WorldPos::from_f64(EYE + DVec3::new(0.0, 0.0, -2.0));
    let effects: Vec<(String, EffectDef)> = db.iter::<EffectDef>().map(|(id, def)| (id.as_str().to_owned(), def.clone())).collect();
    for (id, mut def) in effects {
        for emitter in &mut def.emitters {
            // Its own colour on screen, as the wall's: both in the same light.
            emitter.light = Light::Glow { nits: 0.0, on_screen: 1.0 };
        }
        stage.set(&id, def);
        for (wall, grey) in [("dark", 0.08), ("middle", 0.25), ("light", 0.5)] {
            stage.app.insert_resource(ClearColor(Color::linear_rgb(grey, grey, grey)));
            stage.run(120);
            let empty = stage.shoot();
            // The first one waits for its shaders.
            let play = |stage: &mut Stage| {
                let asked = PlayFx { dir: Vec3::Z, ..PlayFx::new(RecordId::new(&id), FxPlace::World(near)) };
                stage.app.world_mut().write_message(FxRequest::Play(asked));
            };
            play(&mut stage);
            stage.wait(1);
            stage.run(120);
            play(&mut stage);
            let mut now = 0;
            for frame in [3, 6, 12, 24, 36, 48] {
                stage.run(frame - now);
                now = frame;
                let shot = stage.shoot();
                let off = |(a, b): (&[u8; 4], &[u8; 4])| (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0);
                let apart: Vec<u8> = shot.0.iter().zip(&empty.0).map(off).collect();
                let shows: Vec<usize> = apart.iter().enumerate().filter(|(_, d)| **d > 10).map(|(i, _)| i % 240).collect();
                let aside = shows.iter().filter(|x| x.abs_diff(120) > 35).count();
                let most = apart.iter().max().unwrap();
                eprintln!("{id} | {wall} wall | frame {frame} of 60 | {} cm2, {aside} aside | most {most}", shows.len());
            }
        }
    }
}
