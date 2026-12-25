//! `mw.particles.enabled` in a running game: off, nothing of the emitters is left or runs; on, they burn at once.

use std::time::Duration;

use mw_nif::anim::Timing;
use mw_nif::particles::ParticleSystem;
use sf_tunables_bevy::{SetBy, Tunables};

use super::*;

const FLAMES: usize = 3;

/// [`FLAMES`] nodes before the camera, each with one system of about ten particles.
fn scene() -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<StandardMaterial>()
        .init_asset::<ParticleMaterial>()
        .init_asset::<ShaderBuffer>()
        .init_asset::<NifAnimation>()
        .init_resource::<Time>()
        .init_resource::<Tunables>()
        .init_resource::<ParticleUpload>()
        .insert_resource(TranslucentFog { volume: Handle::default(), params: Vec4::ZERO })
        .insert_resource(TranslucentMedium { texels: Handle::default() })
        .init_resource::<ParticleBuffers>()
        .add_observer(release_slot);
    add_tunables(&mut app);
    gpu_particles::add_tunables(&mut app);
    add_update(&mut app);
    let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    let system = ParticleSystem {
        timing: Timing { stop: 1.0, ..Timing::default() },
        auto_play: true,
        local_space: true,
        max_particles: 16,
        birth_rate: 10.0,
        lifespan: 1.0,
        speed: 1.0,
        initial_size: 0.2,
        ..ParticleSystem::default()
    };
    let animation = NifAnimation { controllers: Vec::new(), particles: vec![system], materials: vec![material] };
    let animation = app.world_mut().resource_mut::<Assets<NifAnimation>>().add(animation);
    app.world_mut().spawn((Camera3d::default(), GlobalTransform::IDENTITY));
    for _ in 0..FLAMES {
        let emitter = ParticleEmitter { animation: animation.clone(), systems: vec![0] };
        app.world_mut().spawn((emitter, GlobalTransform::IDENTITY, Visibility::Inherited, InheritedVisibility::VISIBLE));
    }
    app
}

fn frame(app: &mut App) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(10));
    app.update();
    // What the visibility systems of a whole app would say.
    let mut seen = app.world_mut().query_filtered::<&mut InheritedVisibility, With<ParticleInstance>>();
    for mut visible in seen.iter_mut(app.world_mut()) {
        *visible = InheritedVisibility::VISIBLE;
    }
}

fn switch(app: &mut App, on: bool) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.0.id(ENABLED.name()).expect("registered");
    tunables.0.set_by(id, on.into(), SetBy::Console).unwrap();
}

fn alive(app: &mut App) -> Vec<usize> {
    app.world_mut().query::<&ParticleInstance>().iter(app.world()).map(|i| i.simulation.particles.len()).collect()
}

/// Bytes the render world is told to write this frame.
fn uploaded(app: &App) -> usize {
    app.world().resource::<ParticleUpload>().runs.iter().map(|r| r.1).sum()
}

#[test]
fn switched_off_no_emitter_is_left_and_nothing_is_uploaded() {
    let mut app = scene();
    for _ in 0..5 {
        frame(&mut app);
    }
    assert_eq!(alive(&mut app).len(), FLAMES);
    assert!(uploaded(&app) > 0, "burning");
    let end = app.world().resource::<ParticleBuffers>().end;

    switch(&mut app, false);
    // One that comes into view meanwhile waits.
    let first = app.world_mut().query::<&ParticleEmitter>().iter(app.world()).next().unwrap().clone();
    app.world_mut().spawn((first, GlobalTransform::IDENTITY, Visibility::Inherited, InheritedVisibility::VISIBLE));
    for f in 0..5 {
        frame(&mut app);
        assert!(alive(&mut app).is_empty(), "frame {f}");
        assert_eq!(uploaded(&app), 0, "frame {f}: the last upload is not sent again");
    }

    // The source changes while nobody follows it.
    let source = app.world().resource::<Assets<StandardMaterial>>().ids().next().unwrap();
    app.world_mut().resource_mut::<Assets<StandardMaterial>>().get_mut(source).unwrap().base_color = Color::BLACK;
    for _ in 0..4 {
        frame(&mut app);
    }

    switch(&mut app, true);
    frame(&mut app);
    let burning = alive(&mut app);
    assert_eq!(burning.len(), FLAMES + 1, "the late one too, each once");
    assert!(burning.iter().all(|&n| n > 5), "at once as if it had burned all along: {burning:?}");
    frame(&mut app);
    assert!(uploaded(&app) > 0);
    assert_eq!(app.world().resource::<ParticleBuffers>().end, end + 16, "the freed slots are taken again");
    let drawn = app.world_mut().query_filtered::<&MeshMaterial3d<ParticleMaterial>, With<ParticleInstance>>().iter(app.world()).next().unwrap().0.clone();
    assert_eq!(app.world().resource::<Assets<ParticleMaterial>>().get(&drawn).unwrap().base.base_color, Color::BLACK);
}

/// Off from the first frame (the command line): no emitter starts.
#[test]
fn off_from_the_start_none_starts() {
    let mut app = scene();
    switch(&mut app, false);
    for _ in 0..3 {
        frame(&mut app);
        assert!(alive(&mut app).is_empty());
    }
    switch(&mut app, true);
    frame(&mut app);
    assert_eq!(alive(&mut app).len(), FLAMES);
}

/// One that burns on the graphics card goes with the others, and its node starts anew.
#[test]
fn switched_off_an_emitter_on_the_graphics_card_goes_too() {
    let mut app = scene();
    frame(&mut app);
    let animation = app.world_mut().query::<&ParticleEmitter>().iter(app.world()).next().unwrap().animation.clone();
    let node = app.world_mut().query_filtered::<Entity, With<ParticlesStarted>>().iter(app.world()).next().unwrap();
    let flame = app.world_mut().spawn((gpu_particles::GpuEmitter { animation, system: 0, range: None }, ChildOf(node))).id();
    frame(&mut app);
    assert!(app.world().get_entity(flame).is_ok());
    switch(&mut app, false);
    frame(&mut app);
    assert!(app.world().get_entity(flame).is_err());
    assert!(app.world().get::<ParticlesStarted>(node).is_none());
}
