//! The lens droplets in the app (`water-underwater.md` W-LENS2): a water camera's [`WaterLens`]
//! follows its `underwater` cues on the water clock, and only a wet lens with the switch on reaches
//! the render world. The wetness rule itself is exact in `sf_water`'s `lens_tests.rs`.
#![allow(clippy::float_cmp)]

use bevy_app::App;
use bevy_camera::Camera3d;
use bevy_ecs::prelude::*;
use bevy_render::sync_world::RenderEntity;
use bevy_render::MainWorld;

use crate::{LensUniform, MediumCue, WaterCamera, WaterFrame, WaterLens, WaterLensSettings, WaterMediumCue};

const DT: f64 = 1.0 / 64.0;

/// An app with the lens update (no render world) and one water camera.
fn app() -> (App, Entity) {
    let mut app = App::new();
    app.init_resource::<WaterFrame>().add_message::<WaterMediumCue>();
    crate::lens::build(&mut app);
    let camera = app.world_mut().spawn(WaterCamera).id();
    app.update();
    (app, camera)
}

/// Advances the water clock one step, with `cue` for the camera, and returns its wetness.
fn step(app: &mut App, camera: Entity, cue: Option<bool>) -> f32 {
    app.world_mut().resource_mut::<WaterFrame>().time += DT;
    if let Some(entered) = cue {
        app.world_mut().write_message(WaterMediumCue { camera, cue: MediumCue::Underwater { entered } });
    }
    app.update();
    app.world().get::<WaterLens>(camera).expect("required by WaterCamera").wet()
}

/// A camera crossing from under to above goes wet (2 s under: fully), dries on the water clock,
/// and its uniform carries the wetness; a short dip leaves `min_wet`; the switch off keeps it dry.
#[test]
fn surfacing_wets_the_lens_on_the_water_clock() {
    let (mut app, camera) = app();
    assert_eq!(step(&mut app, camera, None), 0.0, "dry at start");
    assert_eq!(step(&mut app, camera, Some(true)), 0.0, "under: dry");
    for _ in 1..128 {
        step(&mut app, camera, None);
    }
    assert_eq!(step(&mut app, camera, Some(false)), 1.0, "2 s under, then out: fully wet");
    for _ in 0..64 {
        step(&mut app, camera, None);
    }
    let wet = app.world().get::<WaterLens>(camera).unwrap().wet();
    assert!((wet - 0.75).abs() < 1e-4, "1 s of the 4 s drying: {wet}");
    let settings = *app.world().resource::<WaterLensSettings>();
    let uniform = LensUniform::of(app.world().get::<WaterLens>(camera).unwrap(), &settings).expect("wet: extracted");
    assert_eq!(uniform.look.x, wet);
    assert_eq!(uniform.look.y, 14.0, "water.lens.density");
    assert_eq!(uniform.motion.y, 0.0, "the mask is the render world's (a split view's post)");

    step(&mut app, camera, Some(true));
    step(&mut app, camera, None);
    let min_wet = settings.lens.min_wet;
    assert_eq!(step(&mut app, camera, Some(false)), min_wet, "a short dip: min_wet");

    app.world_mut().resource_mut::<WaterLensSettings>().lens.enabled = false;
    assert_eq!(step(&mut app, camera, None), 0.0, "switch off: dry");
    let off = LensUniform::of(app.world().get::<WaterLens>(camera).unwrap(), app.world().resource::<WaterLensSettings>());
    assert_eq!(off, None);
}

/// Another camera's cue leaves this lens alone.
#[test]
fn cues_are_per_camera() {
    let (mut app, camera) = app();
    let other = app.world_mut().spawn(WaterCamera).id();
    step(&mut app, other, Some(true));
    for _ in 0..64 {
        step(&mut app, other, None);
    }
    step(&mut app, other, Some(false));
    assert_eq!(app.world().get::<WaterLens>(camera).unwrap().wet(), 0.0);
    assert_eq!(app.world().get::<WaterLens>(other).unwrap().wet(), 1.0);
}

/// Extraction: a dry lens puts no [`LensUniform`] in the render world, a wet one does (on a water
/// camera only), and drying or the switch off removes it again.
#[test]
fn only_a_wet_lens_is_extracted() {
    let mut main = World::new();
    main.init_resource::<WaterLensSettings>();
    main.init_resource::<crate::WaterMediumSettings>();
    let mut render = World::new();
    render.init_resource::<MainWorld>();
    let extract = render.register_system(crate::lens::extract);
    let render_camera = render.spawn_empty().id();
    let plain_render = render.spawn_empty().id();
    let camera = main.spawn((Camera3d::default(), WaterCamera, RenderEntity::from(render_camera))).id();
    let mut wet_plain = WaterLens::default();
    wet_plain.wetness.wet = 1.0;
    main.spawn((Camera3d::default(), wet_plain, RenderEntity::from(plain_render)));
    let run = |main: &mut World, render: &mut World| {
        std::mem::swap(main, &mut *render.resource_mut::<MainWorld>());
        render.run_system(extract).expect("extract runs");
        render.flush();
        std::mem::swap(main, &mut *render.resource_mut::<MainWorld>());
    };

    run(&mut main, &mut render);
    assert!(render.get::<LensUniform>(render_camera).is_none(), "dry: nothing in the render world");
    assert!(render.get::<LensUniform>(plain_render).is_none(), "not a water camera");

    main.get_mut::<WaterLens>(camera).unwrap().wetness.wet = 0.5;
    run(&mut main, &mut render);
    assert_eq!(render.get::<LensUniform>(render_camera).map(|u| u.look.x), Some(0.5), "wet: extracted");

    main.resource_mut::<WaterLensSettings>().lens.enabled = false;
    run(&mut main, &mut render);
    assert!(render.get::<LensUniform>(render_camera).is_none(), "switch off: removed");

    main.resource_mut::<WaterLensSettings>().lens.enabled = true;
    main.get_mut::<WaterLens>(camera).unwrap().wetness.wet = 0.0;
    run(&mut main, &mut render);
    assert!(render.get::<LensUniform>(render_camera).is_none(), "dried: removed");
}

/// U4e: the soft waterline puts the uniform in the render world on a dry camera the surface splits, and only
/// there: not above the water, not fully under it, not with its switch, the waterline or the post off.
/// With a wet lens both are in it.
#[test]
fn the_soft_waterline_runs_on_a_split_dry_lens_only() {
    use crate::{WaterMedium, WaterMediumSettings};
    use sf_water::waterline::Drive;
    let on = WaterMediumSettings::default();
    let of = |drive: Drive, settings: &WaterMediumSettings, drops: Option<LensUniform>| LensUniform::with_line(drops, &(&WaterMedium { drive, ..WaterMedium::default() }).into(), settings);
    let dry = of(Drive::Waterline, &on, None).expect("split: drawn");
    assert_eq!((dry.look.x, dry.line), (0.0, bevy_math::Vec4::new(1.0, 0.019, 0.35, 0.22)));
    assert!(of(Drive::Off, &on, None).is_none(), "above the water");
    assert!(of(Drive::Deep, &on, None).is_none(), "fully under");
    for off in [WaterMediumSettings { soft: false, ..on }, WaterMediumSettings { waterline: false, ..on }, WaterMediumSettings { post: false, ..on }] {
        assert!(of(Drive::Waterline, &off, None).is_none(), "switched off");
    }
    let mut lens = WaterLens::default();
    lens.wetness.wet = 0.5;
    let drops = LensUniform::of(&lens, &WaterLensSettings::default());
    let both = of(Drive::Waterline, &on, drops).expect("drawn");
    assert_eq!((both.look.x, both.line.x), (0.5, 1.0));
    assert_eq!(of(Drive::Off, &on, drops), drops, "drops alone above the water");
}
