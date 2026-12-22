//! The whole way of a picture, with a made-up loader and, in place of the GPU, a system that answers for it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::time::TimeUpdateStrategy;
use sf_tunables_bevy::Tunables;
use sf_tunables_bevy::sf_tunables::{Def, Value};
use sf_view_bevy::Offscreen;

use crate::{DrawProbe, Picture, PicturePlugin, PictureState, Pictures, tunables};

/// Loads any `.box` file as a box with a light, a far level of detail and a hidden mesh beside it.
#[derive(TypePath)]
struct BoxLoader;

impl AssetLoader for BoxLoader {
    type Asset = WorldAsset;
    type Settings = ();
    type Error = std::io::Error;

    async fn load(&self, _: &mut dyn Reader, (): &(), cx: &mut LoadContext<'_>) -> Result<WorldAsset, std::io::Error> {
        let mesh = cx.add_labeled_asset("Mesh".to_owned(), Mesh::from(Cuboid::new(1.0, 1.0, 1.0)));
        let material = cx.add_labeled_asset("Material".to_owned(), StandardMaterial::default());
        let draw = (Mesh3d(mesh), MeshMaterial3d(material));
        let mut world = World::new();
        let root = world.spawn((Transform::from_xyz(5.0, 0.0, 0.0), Visibility::Inherited)).id();
        world.spawn((draw.clone(), Transform::default(), ChildOf(root)));
        world.spawn((PointLight::default(), Transform::default(), ChildOf(root)));
        let far = bevy::camera::visibility::VisibilityRange::abrupt(50.0, 100.0);
        world.spawn((draw.clone(), far, Transform::default(), ChildOf(root)));
        let hidden = world.spawn((Visibility::Hidden, Transform::default(), ChildOf(root))).id();
        world.spawn((draw, Visibility::Inherited, Transform::default(), ChildOf(hidden)));
        Ok(WorldAsset::new(world))
    }

    fn extensions(&self) -> &[&str] {
        &["box"]
    }
}

/// What the stand-in for the GPU does, and what it has drawn.
#[derive(Resource)]
struct Gpu {
    drawable: bool,
    pixel: [u8; 4],
    drawn: usize,
}

fn gpu(mut commands: Commands, mut gpu: ResMut<Gpu>, probe: Res<DrawProbe>, reads: Query<(Entity, &Readback)>, images: Res<Assets<Image>>) {
    probe.answer(gpu.drawable);
    for (entity, read) in &reads {
        let Readback::Texture(image) = read else { continue };
        let size = images.get(image).expect("target").size();
        commands.trigger(ReadbackComplete { entity, data: gpu.pixel.repeat((size.x * size.y) as usize) });
        commands.entity(entity).remove::<Readback>();
        gpu.drawn += 1;
    }
}

fn app(models: &Path, folder: Option<PathBuf>) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin { file_path: models.display().to_string(), ..default() }))
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<WorldAsset>()
        .register_type::<MeshMaterial3d<StandardMaterial>>()
        .register_asset_loader(BoxLoader)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
        .insert_resource(Gpu { drawable: true, pixel: [200, 100, 50, 255], drawn: 0 })
        .add_plugins(PicturePlugin { folder })
        .add_systems(PostUpdate, gpu);
    app
}

fn models(names: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("folder");
    for name in names {
        std::fs::write(dir.path().join(name), name).expect("model");
    }
    dir
}

fn set(app: &mut App, def: &Def<f32>, value: f64) {
    let mut store = app.world_mut().resource_mut::<Tunables>();
    let id = store.id_of(def).expect("registered").untyped();
    store.set(id, Value::Float(value)).expect("set");
}

/// Frames until `picture` is no longer waited for.
fn wait(app: &mut App, picture: &Picture) -> (PictureState, usize) {
    for frame in 0..5000 {
        match app.world_mut().resource_mut::<Pictures>().ask(picture, 0) {
            PictureState::Waiting => app.update(),
            done => return (done, frame),
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("still waiting");
}

fn drawn(app: &App) -> usize {
    app.world().resource::<Gpu>().drawn
}

fn count<F: bevy::ecs::query::QueryFilter>(app: &mut App) -> usize {
    app.world_mut().query_filtered::<(), F>().iter(app.world()).count()
}

#[test]
fn a_picture_is_drawn_once_then_comes_from_its_file_and_a_broken_file_is_drawn_again() {
    let (models, cache) = (models(&["a.box"]), tempfile::tempdir().expect("folder"));
    let folder = || Some(cache.path().join("pictures"));
    let picture = Picture::of("a.box", 8);
    let mut first = app(models.path(), folder());
    // The game is paused: the studio works all the same.
    first.world_mut().resource_mut::<Time<Virtual>>().pause();
    let (state, _) = wait(&mut first, &picture);
    let PictureState::Ready(image) = state else { panic!("{state:?}") };
    let data = first.world().resource::<Assets<Image>>().get(&image).expect("image").data.clone().expect("pixels");
    assert_eq!(data, [200, 100, 50, 255].repeat(64));
    assert_eq!(wait(&mut first, &picture).0, PictureState::Ready(image), "asked twice, one image");
    assert_eq!(drawn(&first), 1);

    let mut second = app(models.path(), folder());
    assert!(matches!(wait(&mut second, &picture).0, PictureState::Ready(_)));
    assert_eq!(drawn(&second), 0, "from the file");

    let files: Vec<_> = std::fs::read_dir(folder().expect("set")).expect("listed").map(|f| f.expect("file").path()).collect();
    assert_eq!(files.len(), 1);
    std::fs::write(&files[0], b"half a fi").expect("broken");
    let mut third = app(models.path(), folder());
    assert!(matches!(wait(&mut third, &picture).0, PictureState::Ready(_)));
    assert_eq!(drawn(&third), 1, "a broken file is drawn again");

    // A mod replaces the model's file; then a tunable changes the look.
    std::fs::write(models.path().join("a.box"), b"another model").expect("model");
    let mut fourth = app(models.path(), folder());
    wait(&mut fourth, &picture);
    assert_eq!(drawn(&fourth), 1, "a changed model is another picture");
    set(&mut fourth, &tunables::RIM_LUX, 1234.0);
    fourth.update();
    assert_eq!(fourth.world_mut().resource_mut::<Pictures>().ask(&picture, 0), PictureState::Waiting);
    wait(&mut fourth, &picture);
    assert_eq!(drawn(&fourth), 2, "a changed light is another picture");
}

#[test]
fn the_studio_holds_only_the_models_shown_meshes_and_is_gone_after() {
    let models = models(&["a.box"]);
    let mut app = app(models.path(), None);
    let picture = Picture::of("a.box", 8);
    app.world_mut().resource_mut::<Gpu>().drawable = false;
    for _ in 0..2000 {
        app.world_mut().resource_mut::<Pictures>().ask(&picture, 0);
        app.update();
        if count::<With<Mesh3d>>(&mut app) > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(count::<(With<Mesh3d>, With<MeshMaterial3d<StandardMaterial>>, With<Offscreen>, With<NotShadowCaster>)>(&mut app), 1);
    assert_eq!(count::<With<Mesh3d>>(&mut app), 1, "no hidden mesh, no far level");
    assert_eq!(count::<With<PointLight>>(&mut app), 0, "the model's own light stays out");
    assert_eq!(count::<(With<DirectionalLight>, With<Offscreen>)>(&mut app), 3);
    let order = app.world_mut().query_filtered::<&Camera, With<Offscreen>>().single(app.world()).expect("one camera").order;
    assert!(order > 0);
    app.world_mut().resource_mut::<Gpu>().drawable = true;
    assert!(matches!(wait(&mut app, &picture).0, PictureState::Ready(_)));
    app.update();
    app.update();
    assert_eq!(count::<With<Offscreen>>(&mut app), 0, "the studio is closed");
}

#[test]
fn what_cannot_be_drawn_fails_after_the_time_limit_and_the_next_one_is_drawn() {
    let models = models(&["a.box", "b.box"]);
    let mut app = app(models.path(), None);
    set(&mut app, &tunables::TIME_LIMIT, 0.5);
    // Never drawable, then drawn but all transparent: both end at the limit, 32 frames of 16 ms or more.
    app.world_mut().resource_mut::<Gpu>().drawable = false;
    let (state, frames) = wait(&mut app, &Picture::of("a.box", 8));
    assert_eq!(state, PictureState::Failed);
    assert!(frames >= 31, "{frames}");
    app.world_mut().resource_mut::<Gpu>().drawable = true;
    app.world_mut().resource_mut::<Gpu>().pixel = [0; 4];
    // The pixels are packed on another thread, which the clock of this test does not wait for: it stands until the second try.
    let empty = Picture::of("a.box", 9);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    for _ in 0..5000 {
        assert_eq!(app.world_mut().resource_mut::<Pictures>().ask(&empty, 0), PictureState::Waiting);
        app.update();
        if drawn(&app) > 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(drawn(&app) > 1, "an empty picture is tried again");
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
    assert_eq!(wait(&mut app, &empty).0, PictureState::Failed);
    assert_eq!(wait(&mut app, &Picture::of("missing.box", 8)).0, PictureState::Failed);
    app.world_mut().resource_mut::<Gpu>().pixel = [255; 4];
    assert!(matches!(wait(&mut app, &Picture::of("b.box", 8)).0, PictureState::Ready(_)));
    assert_eq!(wait(&mut app, &Picture::of("a.box", 8)).0, PictureState::Failed, "a failure stays");
}

#[test]
fn the_higher_priority_is_drawn_first_and_one_a_frame() {
    let names = ["a.box", "b.box", "c.box", "d.box"];
    let models = models(&names);
    let mut app = app(models.path(), None);
    let asked: Vec<(Picture, i32)> = names.iter().zip([0, 5, 1, 5]).map(|(n, p)| (Picture::of(*n, 8), p)).collect();
    // All loaded before the first frame, so that only the order decides.
    let handles: Vec<Handle<WorldAsset>> = names.iter().map(|n| app.world().resource::<AssetServer>().load(*n)).collect();
    while !handles.iter().all(|h| app.world().resource::<AssetServer>().is_loaded_with_dependencies(h)) {
        app.update();
        std::thread::sleep(Duration::from_millis(1));
    }
    // Each picture is drawn in its own shade, so that it tells when it was drawn: they are finished on other threads, two in
    // one frame now and then, in any order.
    let mut shades: Vec<Option<u8>> = vec![None; asked.len()];
    for _ in 0..5000 {
        for ((picture, priority), shade) in asked.iter().zip(&mut shades) {
            if let PictureState::Ready(image) = app.world_mut().resource_mut::<Pictures>().ask(picture, *priority) {
                let images = app.world().resource::<Assets<Image>>();
                *shade = Some(images.get(&image).and_then(|i| i.data.as_ref()).expect("pixels")[0]);
            }
        }
        if shades.iter().all(Option::is_some) {
            break;
        }
        let drawn_before = drawn(&app);
        app.world_mut().resource_mut::<Gpu>().pixel = [50 * (u8::try_from(drawn_before).expect("few") + 1), 100, 50, 255];
        app.update();
        assert!(drawn(&app) <= drawn_before + 1, "two in one frame");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(shades.iter().all(Option::is_some), "{shades:?}");
    let mut order: Vec<usize> = (0..shades.len()).collect();
    order.sort_by_key(|&i| shades[i]);
    assert_eq!(order, [1, 3, 2, 0], "{shades:?}");
}

/// The finished picture's pixels, kept before the render world takes them.
#[derive(Resource, Default)]
struct Finished(Option<Vec<u8>>);

fn keep_finished(asked: Option<Res<Asked>>, mut pictures: ResMut<Pictures>, images: Res<Assets<Image>>, mut finished: ResMut<Finished>) {
    let Some(asked) = asked else { return };
    if let PictureState::Ready(image) = pictures.ask(&asked.0, 0)
        && let Some(data) = images.get(&image).and_then(|i| i.data.clone())
    {
        finished.0 = Some(data);
    }
}

#[derive(Resource)]
struct Asked(Picture);

/// On the GPU: the box is opaque in the middle, the corners are transparent, and the rim light reaches a black one.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_drawn_box_is_opaque_inside_and_the_corners_are_transparent() {
    use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
    use bevy::window::ExitCondition;
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins(PicturePlugin { folder: None })
    .init_resource::<Finished>()
    .add_systems(Last, keep_finished);
    app.finish();
    app.cleanup();
    let mut scene = World::new();
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(0.02, 0.02, 0.02));
    let black = StandardMaterial { base_color: Color::srgb(0.02, 0.02, 0.02), ..default() };
    let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(black);
    scene.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default()));
    let scene = app.world_mut().resource_mut::<Assets<WorldAsset>>().add(WorldAsset::new(scene));
    let picture = Picture { model: crate::Model::Scene(scene), ..Picture::of("", 64) };
    app.insert_resource(Asked(picture.clone()));
    let mut frames = 0;
    while matches!(app.world_mut().resource_mut::<Pictures>().ask(&picture, 0), PictureState::Waiting) {
        app.update();
        frames += 1;
        std::thread::sleep(Duration::from_millis(2));
    }
    let data = app.world_mut().resource_mut::<Finished>().0.take().unwrap_or_else(|| panic!("no picture after {frames} frames"));
    let at = |x: usize, y: usize| &data[(y * 64 + x) * 4..][..4];
    println!("frames {frames}, middle {:?}, brightest {:?}", at(32, 32), data.as_chunks::<4>().0.iter().map(|p| p[0]).max());
    assert_eq!(at(32, 32)[3], 255);
    assert!(at(32, 32)[0] > 0, "lit");
    for (x, y) in [(0, 0), (63, 0), (0, 63), (63, 63)] {
        assert_eq!(at(x, y)[3], 0, "corner {x} {y}");
    }
}
