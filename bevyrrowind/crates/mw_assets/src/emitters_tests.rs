use super::*;
use crate::Surface;
use sf_emitters::EmitterClass;
use sf_tunables_bevy::SetTunable;

fn class(nits: f32, floor: f32, sources: &[&str], matches: &[&str]) -> EmitterClass {
    EmitterClass {
        nits,
        min_on_screen: floor,
        max_nits: sf_emitters::DEFAULT_MAX_NITS,
        sources: sources.iter().map(|s| (*s).to_owned()).collect(),
        matches: matches.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn classes(window_nits: f32) -> EmitterClasses {
    EmitterClasses(Classes::new([
        ("made_up_glow".to_owned(), class(50.0, 0.5, &[SOURCE_EMISSIVE, SOURCE_GLOW_MAP], &[])),
        ("made_up_window".to_owned(), class(window_nits, 2.0, &[], &["textures/made_up_window*"])),
        ("made_up_flame".to_owned(), class(80.0, 0.5, &[SOURCE_FLAME], &[])),
    ]))
}

/// A surface made the way the loaders make it: `emissive` through `base`, or a glow map.
fn made(app: &mut App, base: &'static str, glow: Option<&'static str>, emissive: LinearRgba) -> Handle<StandardMaterial> {
    let surface = Surface {
        base_color: Color::WHITE,
        base_texture: Some(base),
        base_clamp: [false, false],
        glow_texture: glow,
        normal_texture: None,
        depth_texture: None,
        orm: None,
        emissive,
        alpha_mode: AlphaMode::Opaque,
        double_sided: false,
        unlit: false,
        foliage: false,
    };
    let material = surface.to_material(|_, _, _| Some(app.world_mut().resource_mut::<Assets<Image>>().add(Image::default())));
    let handle = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(material);
    app.update();
    handle
}

fn terms_of(app: &App, h: &Handle<StandardMaterial>, colour: f32) -> (f32, f32) {
    let m = app.world().resource::<Assets<StandardMaterial>>().get(h).unwrap();
    (m.emissive.red / colour, m.emissive_exposure_weight)
}

fn set(app: &mut App, name: &str, value: &str) {
    app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    app.update();
    app.update();
}

fn close(got: (f32, f32), want: (f32, f32)) -> bool {
    (got.0 - want.0).abs() < 1e-3 && (got.1 - want.1).abs() < 1e-5
}

/// E1: `classic` is today's material exactly; `classes` gives each surface its class's terms (by source kind, or a
/// texture pattern); the switch, each class's live `nits` and `floor`, and a records change rewrite loaded materials.
/// One test: [`ACTIVE`] is process-wide, so the steps run in order and end on `classic`.
/// E2: particle systems too; an emitting one (additive) takes the flame class's terms in its `emit` uniform, smoke
/// (blended, no emissive) never does, and `classic` zeroes them (the shader's lit, capped path exactly).
#[test]
fn switch_sliders_and_records_rewrite_loaded_emitters() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), sf_tunables_bevy::TunablesPlugin))
        .init_asset::<StandardMaterial>()
        .init_asset::<crate::ParticleMaterial>()
        .init_asset::<Image>();
    add(&mut app);
    app.insert_resource(classes(10.0));
    app.update();
    let lamp = made(&mut app, "textures/made_up_paper.dds", None, LinearRgba::rgb(0.5, 0.4, 0.3));
    let window = made(&mut app, "textures/made_up_wall.dds", Some("textures/made_up_window_01.dds"), LinearRgba::BLACK);
    let plain = made(&mut app, "textures/made_up_stone.dds", None, LinearRgba::BLACK);
    assert_eq!(app.world().resource::<EmitterRegistry>().tagged.len(), 2, "the two emitting surfaces are tagged");
    assert!(!app.world().resource::<EmitterRegistry>().tagged.contains_key(&plain.id()));

    let particles = |app: &mut App, alpha_mode| {
        let source = StandardMaterial { alpha_mode, ..Default::default() };
        let extension = crate::ParticleExt::for_source(&source, Some("textures/made_up_fire.dds".into()));
        app.world_mut().resource_mut::<Assets<crate::ParticleMaterial>>().add(crate::ParticleMaterial { base: source, extension })
    };
    let (flame, smoke) = (particles(&mut app, AlphaMode::Add), particles(&mut app, AlphaMode::Blend));
    let emit = |app: &App, h: &Handle<crate::ParticleMaterial>| app.world().resource::<Assets<crate::ParticleMaterial>>().get(h).unwrap().extension.emit();
    let flame_terms = |nits: f32, floor: f32| Vec4::new(nits + floor, nits / (nits + floor), 1.0, 0.0);
    let near = |a: Vec4, b: Vec4| (a - b).abs().max_element() < 1e-4;
    let classic = (crate::emissive_nits(), 1.0);
    assert!(close(terms_of(&app, &lamp, 0.5), classic) && close(terms_of(&app, &window, 1.0), classic), "classic by default");
    assert_eq!((emit(&app, &flame), emit(&app, &smoke)), (Vec4::ZERO, Vec4::ZERO), "classic: every system lit and capped");

    set(&mut app, "render.emitters", "classes");
    assert!(near(emit(&app, &flame), flame_terms(80.0, 0.5)), "the flame class: {}", emit(&app, &flame));
    assert_eq!(emit(&app, &smoke), Vec4::ZERO, "smoke keeps the cap");
    set(&mut app, "render.emitter.made_up_flame.nits", "300");
    assert!(near(emit(&app, &flame), flame_terms(300.0, 0.5)), "the flame slider: {}", emit(&app, &flame));
    assert!(close(terms_of(&app, &lamp, 0.5), (50.5, 50.0 / 50.5)), "{:?}", terms_of(&app, &lamp, 0.5));
    assert!(close(terms_of(&app, &window, 1.0), (12.0, 10.0 / 12.0)), "the pattern claims the glow map");

    set(&mut app, "render.emitter.made_up_glow.nits", "100");
    assert!(close(terms_of(&app, &lamp, 0.5), (100.5, 100.0 / 100.5)), "nits override");
    set(&mut app, "render.emitter.made_up_glow.floor", "0");
    assert!(close(terms_of(&app, &lamp, 0.5), (100.0, 1.0)), "floor override");

    app.insert_resource(classes(30.0));
    app.update();
    app.update();
    assert!(close(terms_of(&app, &window, 1.0), (32.0, 30.0 / 32.0)), "a records change moves the class");

    // A material made now takes the live terms at once.
    let late = made(&mut app, "textures/made_up_paper2.dds", None, LinearRgba::rgb(1.0, 1.0, 1.0));
    assert!(close(terms_of(&app, &late, 1.0), (100.0, 1.0)));

    set(&mut app, "render.emitters", "classic");
    for h in [&lamp, &late] {
        assert!(close(terms_of(&app, h, if *h == lamp { 0.5 } else { 1.0 }), classic), "classic again, exactly");
    }
    assert!(close(terms_of(&app, &window, 1.0), classic));
    assert_eq!(emit(&app, &flame), Vec4::ZERO, "classic again: the lit, capped path");
}
