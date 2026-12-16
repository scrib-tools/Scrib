//! Stage copies ([`crate::stage`]): the entities headless, and the proof on the GPU that a second camera can draw a live
//! skinned body with its own light and nothing of the world, while the game's picture stays the same.

use std::time::{Duration, Instant};

use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::mesh::VertexAttributeValues;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::Msaa;
use bevy::window::ExitCondition;
use sf_view_bevy::{Offscreen, stage_layers};

use crate::stage::{OnStage, StageCopy, sync_stage_copies};

/// Pixels of a side of the test pictures (a multiple of 64: rows without padding).
const SIDE: u32 = 256;

#[derive(Component, Default)]
struct Pixels(Vec<u8>);

/// A body two metres high on one joint that is moved a metre to the right, as a live pose would.
fn body(app: &mut App) -> (Entity, Entity) {
    let world = app.world_mut();
    let mut mesh = Mesh::from(Cuboid::new(0.6, 2.0, 0.6));
    let n = mesh.count_vertices();
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(vec![[0; 4]; n]));
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[1.0, 0.0, 0.0, 0.0]; n]);
    let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
    let material = StandardMaterial { base_color: Color::srgb(0.8, 0.2, 0.2), alpha_mode: AlphaMode::Mask(0.5), ..default() };
    let material = world.resource_mut::<Assets<StandardMaterial>>().add(material);
    let inverse_bindposes = world.resource_mut::<Assets<SkinnedMeshInverseBindposes>>().add(vec![Mat4::IDENTITY]);
    // Hidden, as the player's body is under a camera pressed against it.
    let root = world.spawn((Transform::default(), Visibility::Hidden)).id();
    let joint = world.spawn((Transform::from_xyz(1.0, 0.0, 0.0), ChildOf(root))).id();
    let skin = SkinnedMesh { inverse_bindposes, joints: vec![joint] };
    let part = world.spawn((Mesh3d(mesh), MeshMaterial3d(material), skin, Transform::default(), Visibility::Inherited, ChildOf(root))).id();
    (root, part)
}

fn copies(app: &mut App) -> Vec<(Entity, Visibility)> {
    app.world_mut().query_filtered::<(Entity, &Visibility), With<StageCopy>>().iter(app.world()).map(|(e, v)| (e, *v)).collect()
}

/// Every part has one copy, also a part that comes later; what is hidden on its own stays hidden; all go with [`OnStage`].
#[test]
fn the_copies_carry_the_bodys_parts_and_go_with_the_view() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .add_systems(PostUpdate, sync_stage_copies);
    let (root, part) = body(&mut app);
    app.update();
    assert!(copies(&mut app).is_empty(), "nothing while the view is closed");
    app.world_mut().entity_mut(root).insert(OnStage(stage_layers()));
    app.update();
    app.update();
    let [(copy, shown)] = copies(&mut app)[..] else { panic!("one copy for one part") };
    assert_eq!(shown, Visibility::Visible, "seen though the body is hidden in the world");
    let w = app.world();
    assert_eq!(w.get::<SkinnedMesh>(copy).map(|s| &s.joints), w.get::<SkinnedMesh>(part).map(|s| &s.joints));
    assert_eq!((w.get::<Mesh3d>(copy), w.get::<RenderLayers>(copy)), (w.get::<Mesh3d>(part), Some(&stage_layers())));
    // An equip: another part comes, the old one goes.
    let draw = (w.get::<Mesh3d>(part).unwrap().clone(), w.get::<MeshMaterial3d<StandardMaterial>>(part).unwrap().clone());
    let hat = app.world_mut().spawn((draw, Transform::default(), Visibility::Hidden, ChildOf(root))).id();
    app.world_mut().despawn(part);
    app.update();
    assert_eq!(copies(&mut app).iter().map(|c| c.1).collect::<Vec<_>>(), [Visibility::Hidden], "not ready yet: not shown");
    app.world_mut().entity_mut(hat).insert(Visibility::Inherited);
    app.update();
    assert_eq!(copies(&mut app)[0].1, Visibility::Visible);
    app.world_mut().entity_mut(root).remove::<OnStage>();
    app.update();
    assert!(copies(&mut app).is_empty(), "gone with the view");
}

fn camera(app: &mut App, order: isize, clear: Color, extra: impl Bundle) -> Entity {
    let mut image = Image::new_target_texture(SIDE, SIDE, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    let at = Transform::from_xyz(0.0, 0.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y);
    let view = (Camera3d::default(), Camera { order, clear_color: clear.into(), ..default() }, RenderTarget::Image(image.clone().into()), at);
    let camera = app.world_mut().spawn((view, Hdr, Msaa::Off, Tonemapping::KhronosPbrNeutral, extra)).id();
    let keep = |read: On<ReadbackComplete>, mut pixels: Query<&mut Pixels>| pixels.get_mut(read.entity).unwrap().0.clone_from(&read.data);
    app.world_mut().entity_mut(camera).insert((Readback::texture(image), Pixels::default())).observe(keep);
    camera
}

/// Frames until pipelines and readbacks are through, then the pixels of `cameras`.
fn pictures<const N: usize>(app: &mut App, cameras: [Entity; N]) -> [Vec<u8>; N] {
    let start = Instant::now();
    let mut frames = 0;
    while frames < 60 || start.elapsed() < Duration::from_secs(3) {
        app.update();
        frames += 1;
        std::thread::sleep(Duration::from_millis(2));
    }
    cameras.map(|c| app.world().get::<Pixels>(c).unwrap().0.clone())
}

fn pixel(data: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * SIDE + x) * 4) as usize;
    data[i..i + 4].try_into().unwrap()
}

/// The world has a strong sun, flat light, fog, a sky colour and a wall before the body. The stage's picture has none of
/// them: it does not change when they do, is clear around the body, and the body is where its joint puts it. The game's
/// picture is the same to the byte with and without the stage.
#[test]
#[ignore = "needs a GPU; run by hand"]
fn a_second_camera_draws_the_live_body_with_its_own_light_and_nothing_of_the_world() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_systems(PostUpdate, sync_stage_copies.before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
    app.finish();
    app.cleanup();
    let (root, _) = body(&mut app);
    let wall = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(20.0, 20.0, 0.1));
    let grey = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(Color::srgb(0.2, 0.6, 0.3));
    app.world_mut().spawn((Mesh3d(wall), MeshMaterial3d(grey), Transform::from_xyz(0.0, 0.0, 2.0)));
    let sun = app.world_mut().spawn((DirectionalLight { illuminance: 50_000.0, ..default() }, Transform::default())).id();
    let fog = DistanceFog { color: Color::srgb(0.9, 0.5, 0.1), falloff: FogFalloff::Linear { start: 0.0, end: 8.0 }, ..default() };
    let game = camera(&mut app, 0, Color::srgb(0.3, 0.5, 0.9), fog);
    let [before] = pictures(&mut app, [game]);

    app.world_mut().entity_mut(root).insert(OnStage(stage_layers()));
    let own = (Exposure { ev100: 9.7 }, AmbientLight { brightness: 150.0, ..default() }, stage_layers(), Offscreen);
    let stage = camera(&mut app, 99, Color::NONE, own);
    let key = app.world_mut().spawn((DirectionalLight { illuminance: 3500.0, ..default() }, stage_layers(), Offscreen, Transform::default())).id();
    let [after, lit] = pictures(&mut app, [game, stage]);
    assert!(!before.is_empty() && before == after, "the game's picture is the same beside a stage");

    // The joint stands one metre to the right: 5 m away under a 45 degree lens that is x = 190 of 256.
    let on = pixel(&lit, 190, 128);
    assert_eq!(on[3], 255, "the body is there, though a wall stands before it and the world hides it: {on:?}");
    assert!(on[0] > 60 && on[0] > on[1] * 2, "in its own colour: {on:?}");
    for (x, y) in [(0, 0), (255, 0), (0, 255), (255, 255), (128, 128), (60, 128)] {
        assert_eq!(pixel(&lit, x, y), [0; 4], "clear at {x} {y}: no wall, no sky, no fog");
    }

    app.world_mut().get_mut::<DirectionalLight>(sun).unwrap().illuminance = 0.0;
    let [night, lit_at_night] = pictures(&mut app, [game, stage]);
    assert!(night != after && lit_at_night == lit, "the sun lights the world only");
    app.world_mut().get_mut::<DirectionalLight>(key).unwrap().illuminance = 0.0;
    let [night_again, dim] = pictures(&mut app, [game, stage]);
    assert!(night_again == night && dim != lit, "the key light lights the stage only");
    println!("body pixel: key on {on:?}, key off {:?}", pixel(&dim, 190, 128));
}
