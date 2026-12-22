//! The player's real body, dressed and armed, on a stage (`sf_stage_bevy`) at 1440p: whole, clear around it, never gone
//! while a piece changes, and what it costs. Run by hand: `cargo test -p mw_rpg_bevy wear_camera::gpu -- --ignored --nocapture`.
//! How good it looks is the owner's to judge.

use std::time::{Duration, Instant};

use bevy::camera::RenderTarget;
use bevy::diagnostic::{Diagnostic, DiagnosticsStore};
use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::TextureFormat;
use bevy::window::ExitCondition;
use sf_character::{CharacterState, Readiness};
use sf_character_bevy::{Character, CharacterReadiness, RoleLayers, StageCopy};
use sf_picture_bevy::{DrawProbe, LightSet, PicturePlugin};
use sf_records::RecordId;
use sf_stage_bevy::{StageCamera, StagePicture, StagePlugin, StageShot, StageView};

use super::*;

const SCREEN: UVec2 = UVec2::new(2560, 1440);
/// The node's share of the screen's width, as the Wear view's.
const SHARE: f32 = 0.55;

#[derive(Component, Default)]
struct Pixels(Vec<u8>);

/// The middle CPU time of a frame of the whole app and the last frame's GPU passes together, ms.
fn cost(app: &mut App) -> (f64, f64) {
    let mut cpu: Vec<f64> = (0..200)
        .map(|_| {
            let start = Instant::now();
            app.update();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    cpu.sort_by(f64::total_cmp);
    let store = app.world().resource::<DiagnosticsStore>();
    let gpu = store.iter().filter(|d| d.path().as_str().ends_with("elapsed_gpu")).filter_map(Diagnostic::average).sum();
    (cpu[cpu.len() / 2], gpu)
}

fn until(app: &mut App, what: &str, done: impl Fn(&App) -> bool, each: impl Fn(&App)) -> usize {
    let start = Instant::now();
    let mut frames = 0;
    while !done(app) {
        assert!(start.elapsed() < Duration::from_secs(120), "{what}");
        app.update();
        each(app);
        frames += 1;
        std::thread::sleep(Duration::from_millis(1));
    }
    frames
}

/// The parts of the body that the stage is to show.
fn parts(app: &mut App) -> Vec<Entity> {
    let mut parts: Vec<Entity> =
        app.world_mut().query_filtered::<(Entity, &Visibility), With<StageCopy>>().iter(app.world()).filter(|(_, v)| **v == Visibility::Visible).map(|(e, _)| e).collect();
    parts.sort_unstable();
    parts
}

/// The pixels of an image, read back from the GPU.
fn pixels(app: &mut App, image: Handle<Image>) -> Vec<u8> {
    let keep = |read: On<ReadbackComplete>, mut pixels: Query<&mut Pixels>| pixels.get_mut(read.entity).unwrap().0.clone_from(&read.data);
    let read = app.world_mut().spawn((Readback::texture(image), Pixels::default())).observe(keep).id();
    until(app, "its pixels", |app| !app.world().get::<Pixels>(read).unwrap().0.is_empty(), |_| {});
    let data = std::mem::take(&mut app.world_mut().get_mut::<Pixels>(read).unwrap().0);
    app.world_mut().despawn(read);
    data
}

/// Clothes or a held thing change (`what`): when the body has it, when the stage shows it, what each frame between waited
/// for; and the first picture that shows it is as whole as one 30 frames later.
#[allow(clippy::cast_precision_loss)] // pixels of a picture
fn change(app: &mut App, node: Entity, what: &str, apply: impl FnOnce(&mut World)) {
    let front = |app: &App| app.world().get::<StagePicture>(node).and_then(|p| p.image().cloned());
    let camera = app.world_mut().query_filtered::<Entity, With<StageCamera>>().single(app.world()).unwrap();
    let on = |app: &mut App, on: bool| app.world_mut().get_mut::<Camera>(camera).unwrap().is_active = on;
    let (old_front, old_parts) = (front(app), parts(app));
    apply(app.world_mut());
    let start = Instant::now();
    let ms = || start.elapsed().as_secs_f64() * 1000.0;
    let (mut frames, mut built, mut log) = (0, None, Vec::new());
    loop {
        app.update();
        frames += 1;
        assert!(front(app).is_some(), "{what}: a frame without a body");
        assert!(ms() < 20_000.0, "{what}: never shown");
        if front(app) != old_front {
            break;
        }
        if built.is_none() && parts(app) != old_parts {
            built = Some((frames, ms()));
        }
        if built.is_some() {
            let probe = app.world().resource::<DrawProbe>();
            let left = probe.left(camera);
            log.push(format!("{}/{}", left.uploading, left.compiling));
            if probe.drawable(camera) {
                // The picture the node gets next stays as this frame drew it.
                on(app, false);
            }
        }
    }
    let shown = ms();
    let (at, body_ms) = built.expect("the body changed first");
    log.dedup();
    let first = pixels(app, front(app).unwrap());
    on(app, true);
    for _ in 0..30 {
        app.update();
    }
    let later = pixels(app, front(app).unwrap());
    let covered = |data: &[u8]| data.iter().skip(3).step_by(4).filter(|a| **a > 127).count();
    let (was, is) = (covered(&first), covered(&later));
    let off = first.iter().zip(&later).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / (is * 4) as f64;
    println!(
        "{what}: on the body after {at} frames, {body_ms:.0} ms; on the stage {} frames, {:.0} ms later (uploads/pipelines waited for: {}); its first picture covers {was} px, 30 frames later {is}, {off:.2} of 255 apart",
        frames - at,
        shown - body_ms,
        log.join(" ")
    );
    assert!(was.abs_diff(is) * 200 < is && off < 1.0, "{what}: the first picture is whole");
}

#[test]
#[ignore = "needs a GPU adapter, the installed game and a bake"]
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)] // pixels of a picture; one linear run
fn gpu_the_players_dressed_body_stands_on_the_stage_at_1440p() {
    let (Some(baked), Some(game)) = (mw_testkit::bake(), mw_testkit::game()) else { return };
    let mut app = App::new();
    app.register_asset_source(bevy::asset::io::AssetSourceId::Default, sf_vfs::bevy::asset_source(game.vfs.clone()));
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>(),
    )
    .add_plugins((RenderDiagnosticsPlugin, mw_assets::MwAssetsPlugin { vfs: game.vfs.clone() }, PicturePlugin { folder: None }, StagePlugin));
    mw_actors_bevy::actors::add(&mut app, game.db.clone(), game.vfs.clone(), baked.store.clone(), baked.manifest.clone(), mw_physics::ClothMode::Authored);
    app.finish();
    app.cleanup();

    let worn = |extra: &[&str]| {
        let npc = game.db.get::<tes3::esp::Npc>(&RecordId::new("player")).expect("the player record");
        let own = npc.inventory.iter().map(|(_, id)| RecordId::new(id.as_str()));
        Some(own.chain(extra.iter().map(|id| RecordId::new(id))).collect::<Vec<_>>())
    };
    let dressed = Character::Record { kind: "NPC_".into(), id: RecordId::new("player"), state: CharacterState { worn: worn(&[]), held: None, person: None } };
    let held = mw_actors_bevy::held::EquippedHeld(vec!["iron dagger".to_owned()]);
    let layers = RoleLayers::first_person(true);
    let body = app.world_mut().spawn((dressed, (held, CharacterReadiness(Readiness::Drawn)), PlayerAvatar, layers, Transform::from_xyz(4.0, 2.0, -3.0), Visibility::Inherited)).id();
    let target = Image::new_target_texture(SCREEN.x, SCREEN.y, TextureFormat::Rgba8UnormSrgb, None);
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(target);
    let ui = app.world_mut().spawn((Camera2d, RenderTarget::Image(target.into()))).id();
    let left = Node { width: Val::Percent(SHARE * 100.0), height: Val::Percent(100.0), ..default() };
    let node = app.world_mut().spawn((left, UiTargetCamera(ui))).id();
    until(&mut app, "the body is built", |app| app.world().get::<CharacterBody>(body).is_some(), |_| {});
    for _ in 0..60 {
        app.update();
    }
    let without = cost(&mut app);

    let shot = StageShot { eye: Vec3::new(0.0, 1.5, 3.2), shown: Vec3::Y * 0.95, aim: Vec3::new(-1.38, 0.95, 0.0), fov_deg: 40.0 };
    let lights = LightSet::from_tunables(&app.world().resource::<Tunables>().0);
    app.world_mut().entity_mut(node).insert(StageView { subject: body, shot, blend_s: 0.0, lights, glow: LinearRgba::WHITE, glow_scale: Vec2::ONE, frame: Vec2::new(1.0 / SHARE, 1.0) });
    let picture = move |app: &App| app.world().get::<StagePicture>(node).and_then(|p| p.image().cloned());
    let opened = Instant::now();
    let camera = |app: &App| app.world().try_query_filtered::<Entity, With<StageCamera>>().and_then(|mut q| q.iter(app.world()).next());
    let (drawable, sharp) = (std::cell::Cell::new(0), std::cell::Cell::new(0));
    let count = |app: &App| {
        let probe = app.world().resource::<DrawProbe>();
        drawable.set(drawable.get() + usize::from(camera(app).is_some_and(|c| probe.drawable(c))));
        let waiting = app.world().get_resource::<sf_texture_bevy::TextureStreamer>().map_or(0, sf_texture_bevy::TextureStreamer::offscreen_waiting);
        sharp.set(sharp.get() + usize::from(waiting == 0));
    };
    let frames = until(&mut app, "the first picture", |app| picture(app).is_some(), count);
    println!("of {frames} frames: drawable in {}, textures sharp in {}", drawable.get(), sharp.get());
    println!("first picture after {frames} frames, {:.0} ms", opened.elapsed().as_secs_f64() * 1000.0);
    let with = cost(&mut app);
    println!("{SCREEN}, whole app: cpu {:.2} -> {:.2} ms, gpu {:.2} -> {:.2} ms", without.0, with.0, without.1, with.1);

    // In first person the head and the arms are on no camera's layer: the stage has them all the same.
    let copies = app.world_mut().query::<(&StageCopy, &Visibility)>().iter(app.world()).filter(|(_, v)| **v == Visibility::Visible).count();
    let first = picture(&app).unwrap();
    let size = app.world().resource::<Assets<Image>>().get(&first).unwrap().size();
    let data = pixels(&mut app, first);
    let on: Vec<UVec2> = (0..size.element_product()).filter(|i| data[*i as usize * 4 + 3] > 127).map(|i| UVec2::new(i % size.x, i / size.x)).collect();
    assert!(!on.is_empty(), "an empty picture");
    let (low, high) = on.iter().fold((size, UVec2::ZERO), |(low, high), p| (low.min(*p), high.max(*p)));
    let light: f64 = on.iter().map(|p| f64::from(data[(p.y * size.x + p.x) as usize * 4 + 1])).sum::<f64>() / on.len() as f64;
    println!("{copies} parts, {size} px, body from {low} to {high}, {:.1}% filled, mean green {light:.0}", on.len() as f32 / size.element_product() as f32 * 100.0);
    assert!(high.y - low.y > size.y / 2, "a whole body, head to feet");
    for corner in [UVec2::ZERO, UVec2::new(size.x - 1, 0), UVec2::new(0, size.y - 1), size - 1] {
        assert_eq!(data[(corner.y * size.x + corner.x) as usize * 4 + 3], 0, "clear at {corner}");
    }

    // Clothes change: the old picture stays until the new one is whole.
    // The world stands still, as under the inventory: two pictures of the same body are the same.
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    for (what, extra) in [
        ("a piece never seen", &["iron_cuirass"][..]),
        ("taken off", &[]),
        ("put on again", &["iron_cuirass"]),
        ("a second piece of the kind", &["iron_cuirass", "iron_greaves"]),
        ("a third", &["iron_cuirass", "iron_greaves", "iron boots"]),
        ("all off", &[]),
    ] {
        let worn = worn(extra);
        change(&mut app, node, what, |world| {
            if let Character::Record { state, .. } = &mut *world.get_mut::<Character>(body).unwrap() {
                state.worn = worn;
            }
        });
    }
    for (what, held) in [("another weapon", "iron longsword"), ("the dagger again", "iron dagger")] {
        change(&mut app, node, what, |world| {
            world.entity_mut(body).insert(mw_actors_bevy::held::EquippedHeld(vec![held.to_owned()]));
        });
    }
    // The double: as whole as the body it stands for, and another picture a moment later though the game is paused.
    app.world_mut().entity_mut(body).insert(StageDouble::default());
    let mut shots = Vec::new();
    for _ in 0..2 {
        for _ in 0..90 {
            app.update();
            std::thread::sleep(Duration::from_millis(8));
        }
        let image = picture(&app).unwrap();
        shots.push(pixels(&mut app, image));
    }
    let covered = |d: &[u8]| d.iter().skip(3).step_by(4).filter(|a| **a > 127).count();
    let changed = shots[0].iter().skip(3).step_by(4).zip(shots[1].iter().skip(3).step_by(4)).filter(|(a, b)| a.abs_diff(**b) > 127).count();
    println!("the double covers {} px, {} px a moment later, {changed} px of its outline differ", covered(&shots[0]), covered(&shots[1]));
    assert!(covered(&shots[0]) > on.len() / 2 && changed > 0);
    app.world_mut().despawn(node);
    app.update();
    app.update();
    assert_eq!(app.world_mut().query::<&StageCopy>().iter(app.world()).count(), 0, "gone with the node");
}
