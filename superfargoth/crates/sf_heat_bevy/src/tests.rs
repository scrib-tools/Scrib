use std::borrow::Cow;
use std::time::Duration;

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{RenderTargetInfo, Viewport};
use bevy::prelude::*;
use bevy::render::render_resource::ShaderType;
use bevy::time::TimeUpdateStrategy;
use sf_heat::HeatDef;
use sf_records::{RecordDb, RecordId};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use wesl::syntax::{ModulePath, PathOrigin};

use crate::{HeatLibrary, HeatPicture, HeatPlugin, HeatSource, HeatStats, HotGround};

struct Files;

impl wesl::Resolver for Files {
    fn resolve_source<'a>(&'a self, path: &ModulePath) -> Result<Cow<'a, str>, wesl::error::ResolveError> {
        match path.components.last().map(String::as_str) {
            Some("haze") => Ok(Cow::Borrowed(include_str!("shaders/haze.wesl"))),
            Some("fullscreen_vertex_shader") => Ok(Cow::Borrowed(include_str!("../../../vendor/bevy_core_pipeline/src/fullscreen_vertex_shader.wesl"))),
            _ => Err(wesl::error::ResolveError::ModuleNotFound(path.clone(), "no such file".to_string())),
        }
    }
}

/// Linked as Bevy's shader cache does, validated by naga, and its uniform has the layout the Rust side writes.
#[test]
fn the_shader_compiles_and_reads_what_is_written() {
    let path = ModulePath { origin: PathOrigin::Package("sf_heat_bevy".into()), components: vec!["shaders".into(), "haze".into()] };
    let options = wesl::CompileOptions { imports: true, condcomp: true, visibility: false, strip: true, ..Default::default() };
    let wgsl = wesl::compile(&path, &options, &Files).map_err(|e| e.diagnostic().render_plain()).expect("links").to_string();
    let module = naga::front::wgsl::parse_str(&wgsl).map_err(|e| e.emit_to_string(&wgsl)).expect("parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .map_err(|e| e.emit_to_string(&wgsl))
        .expect("validates");
    let span = |name: &str| {
        module.types.iter().find_map(|(_, t)| match &t.inner {
            naga::TypeInner::Struct { span, .. } if t.name.as_deref().is_some_and(|n| n.contains(name)) => Some(u64::from(*span)),
            _ => None,
        })
    };
    assert_eq!(span("Haze"), Some(HeatPicture::min_size().get()));
    assert_eq!(span("Source"), Some(crate::pass::Source::min_size().get()));
    assert!(module.entry_points.iter().any(|e| e.name == "heat_haze"));
}

pub(crate) const FIRE: HeatDef = HeatDef::Plume { radius_m: 1.0, from_m: 0.5, height_m: 4.0, strength: 0.4 };
pub(crate) const LAVA: HeatDef = HeatDef::Layer { depth_m: 0.5, bend_mrad: 40.0, path_m: 10.0 };

pub(crate) fn library(all: &[(&str, HeatDef)]) -> HeatLibrary {
    let mut db = RecordDb::new();
    sf_heat::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    for (id, def) in all {
        db.define(source, RecordId::new(id), *def).unwrap();
    }
    HeatLibrary(sf_heat::Library::of(&db))
}

/// An app without a renderer, its eye at `eye`, looking along -Z, and a fire 10 m before it.
fn app(eye: Vec3) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, TunablesPlugin, HeatPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)))
        .insert_resource(library(&[("fire", FIRE), ("lava", LAVA)]));
    let mut camera = Camera::default();
    camera.computed.clip_from_view = bevy::math::proj::perspective_infinite_reverse(1.0, 1.5, 0.1);
    camera.computed.target_info = Some(RenderTargetInfo { physical_size: UVec2::new(1500, 1000), scale_factor: 1.0 });
    let world = app.world_mut();
    let camera = world.spawn((Camera3d::default(), camera, Msaa::Off, Transform::from_translation(eye))).id();
    let fire = world.spawn((HeatSource::new(RecordId::new("fire")), Transform::from_translation(eye + Vec3::new(0.0, -2.0, -10.0)))).id();
    (app, camera, fire)
}

fn tune(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
    app.update();
}

fn picture(app: &App, camera: Entity) -> Option<HeatPicture> {
    app.world().get::<HeatPicture>(camera).copied()
}

#[test]
fn off_nothing_runs_and_nothing_stays() {
    let (mut app, camera, _) = app(Vec3::ZERO);
    // A mark that only the gathering would wipe away.
    let mark = HeatStats { hot: 99, drawn: 99 };
    app.update();
    *app.world_mut().resource_mut::<HeatStats>() = mark;
    app.update();
    app.update();
    assert_eq!((picture(&app, camera), *app.world().resource::<HeatStats>()), (None, mark));
    tune(&mut app, "heat.enabled", "true");
    assert_eq!((picture(&app, camera).unwrap().count(), *app.world().resource::<HeatStats>()), (1, HeatStats { hot: 1, drawn: 1 }));
    tune(&mut app, "heat.enabled", "false");
    assert_eq!((picture(&app, camera), *app.world().resource::<HeatStats>()), (None, HeatStats::default()));
}

#[test]
fn only_hot_air_in_the_picture_is_there() {
    let (mut app, camera, fire) = app(Vec3::ZERO);
    tune(&mut app, "heat.enabled", "true");
    let count = |app: &mut App| {
        app.update();
        picture(app, camera).map_or(0, |p| p.count())
    };
    assert_eq!(count(&mut app), 1);
    // Behind the eye; unknown; hidden; in another world than the camera's.
    app.world_mut().entity_mut(fire).insert(Transform::from_xyz(0.0, -2.0, 10.0));
    assert_eq!(count(&mut app), 0);
    app.world_mut().entity_mut(fire).insert((Transform::from_xyz(0.0, -2.0, -10.0), HeatSource::new(RecordId::new("nothing of that name"))));
    assert_eq!(count(&mut app), 0);
    app.world_mut().entity_mut(fire).insert((HeatSource::new(RecordId::new("fire")), InheritedVisibility::HIDDEN));
    assert_eq!(count(&mut app), 0);
    app.world_mut().entity_mut(fire).insert((InheritedVisibility::VISIBLE, RenderLayers::layer(3)));
    assert_eq!(count(&mut app), 0);
    app.world_mut().entity_mut(camera).insert(RenderLayers::from_layers(&[0, 3]));
    assert_eq!(count(&mut app), 1);
    // The ground under the sun beside it.
    app.world_mut().insert_resource(HotGround { source: RecordId::new("lava"), amount: 0.5, height_m: -2.0 });
    assert_eq!(count(&mut app), 2);
    app.world_mut().resource_mut::<HotGround>().amount = 0.0;
    assert_eq!(count(&mut app), 1);
}

#[test]
fn a_camera_it_cannot_be_drawn_through_has_none() {
    let with = |change: fn(&mut EntityWorldMut)| {
        let (mut app, camera, _) = app(Vec3::ZERO);
        change(&mut app.world_mut().entity_mut(camera));
        tune(&mut app, "heat.enabled", "true");
        picture(&app, camera).is_some()
    };
    assert!(with(|_| {}));
    assert!(!with(|c| {
        c.insert(Msaa::Sample4);
    }));
    assert!(!with(|c| c.get_mut::<Camera>().unwrap().viewport = Some(Viewport::default())));
    assert!(!with(|c| c.get_mut::<Camera>().unwrap().computed.clip_from_view = bevy::math::proj::orthographic(-5.0, 5.0, -5.0, 5.0, 0.1, 100.0)));
    assert!(!with(|c| {
        c.insert(sf_view_bevy::Offscreen);
    }));
}

/// The shader reads nothing but this component, and it is the same to the bit 40 km from the origin.
#[test]
fn far_from_the_origin_is_the_same() {
    let from = |eye: Vec3| {
        let (mut app, camera, _) = app(eye);
        let lava = HeatSource { area: Vec2::new(4.0, 6.0), ..HeatSource::new(RecordId::new("lava")) };
        app.world_mut().spawn((lava, Transform::from_translation(eye + Vec3::new(3.0, -2.0, -20.0)).with_rotation(Quat::from_rotation_y(0.4))));
        tune(&mut app, "heat.enabled", "true");
        picture(&app, camera).unwrap()
    };
    let (here, far) = (from(Vec3::ZERO), from(Vec3::new(40_000.0, 64.0, -40_000.0)));
    assert_eq!(here.count(), 2);
    assert_eq!(here, far);
}

#[test]
fn every_tunable_reaches_the_picture() {
    let (mut app, camera, _) = app(Vec3::ZERO);
    tune(&mut app, "heat.enabled", "true");
    // The clock stands, so that only the tunable differs.
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    app.update();
    let plain = picture(&app, camera).unwrap();
    app.update();
    assert_eq!(picture(&app, camera), Some(plain));
    for (name, value) in [("heat.strength", "2.0"), ("heat.grain", "2.0"), ("heat.max_sources", "0"), ("heat.min_px", "64")] {
        tune(&mut app, name, value);
        assert_ne!(picture(&app, camera), Some(plain), "{name}");
        app.world_mut().write_message(sf_tunables_bevy::PeelTunable { name: name.into(), layer: None });
        app.update();
        app.update();
        assert_eq!(picture(&app, camera), Some(plain), "{name} taken back");
    }
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)));
    app.update();
    app.update();
    assert_ne!(picture(&app, camera), Some(plain), "it rises");
    tune(&mut app, "heat.speed", "0");
    let still = picture(&app, camera);
    app.update();
    assert_eq!(picture(&app, camera), still);
}

/// Twelve fires around the eye's axis, all equally far: more than the list of eight holds.
fn ring() -> (App, Entity, Vec<Entity>) {
    let (mut app, camera, first) = app(Vec3::ZERO);
    app.world_mut().despawn(first);
    let fires = (0..12u8)
        .map(|i| {
            let at = Quat::from_rotation_y((f32::from(i) - 5.5) * 0.05) * Vec3::new(0.0, -2.0, -10.0);
            app.world_mut().spawn((HeatSource::new(RecordId::new("fire")), Transform::from_translation(at))).id()
        })
        .collect();
    tune(&mut app, "heat.enabled", "true");
    (app, camera, fires)
}

/// Of more equal fires than the list holds, as many are there in full as it holds.
#[test]
fn a_ring_of_equal_fires_does_not_fade_out() {
    let (mut app, camera, _) = ring();
    for _ in 0..20 {
        app.update();
    }
    assert_eq!(picture(&app, camera).unwrap().strengths(), [0.4; 8]);
}

fn frames(app: &mut App, n: usize) {
    (0..n).for_each(|_| app.update());
}

/// Each camera has its own list; one that is gone, or all when the haze is off, leaves nothing behind.
#[test]
fn the_list_of_a_camera_goes_with_it() {
    let (mut app, camera, _) = ring();
    let lists = |app: &App| app.world().resource::<crate::gather::Lists>().0.len();
    let same = app.world().get::<Camera>(camera).unwrap().clone();
    let other = app.world_mut().spawn((Camera3d::default(), same, Msaa::Off, Transform::IDENTITY)).id();
    app.update();
    assert_eq!(lists(&app), 2);
    app.world_mut().despawn(other);
    app.update();
    assert_eq!(lists(&app), 1);
    tune(&mut app, "heat.enabled", "false");
    assert_eq!(lists(&app), 0);
}

/// `heat.fade_s` and `heat.keep` change who is there and when: a fire comes nearer than the one with the only place.
#[test]
fn the_list_follows_its_tunables() {
    let after = |tunables: &[(&str, &str)], far: f32| {
        let (mut app, camera, fire) = app(Vec3::ZERO);
        let near = app.world_mut().spawn((HeatSource::new(RecordId::new("fire")), Transform::from_xyz(1.0, -2.0, -40.0))).id();
        tune(&mut app, "heat.max_sources", "1");
        for (name, value) in tunables {
            tune(&mut app, name, value);
        }
        tune(&mut app, "heat.enabled", "true");
        app.world_mut().entity_mut(near).insert(Transform::from_xyz(1.0, -2.0, -far));
        // 0.3 s: the default fade takes 0.5 s to go and 0.5 s to come.
        frames(&mut app, 3);
        assert_eq!(picture(&app, camera).unwrap().count(), 1);
        app.world_mut().entity_mut(fire).insert(InheritedVisibility::HIDDEN);
        // Whether the nearer one has the place in full: with the other gone nothing changes for it.
        let had = picture(&app, camera);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        app.update();
        app.update();
        picture(&app, camera) == had
    };
    assert!(!after(&[], 5.0), "still going");
    assert!(after(&[("heat.fade_s", "0")], 5.0), "at once");
    assert!(!after(&[("heat.fade_s", "0")], 9.0), "not visible enough to take the place");
    assert!(after(&[("heat.fade_s", "0"), ("heat.keep", "0")], 9.0), "a little is enough");
}
