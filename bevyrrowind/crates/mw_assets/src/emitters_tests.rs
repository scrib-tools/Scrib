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
        self_lit: false,
        tint: [1.0; 3],
    }
}

fn classes(window_nits: f32) -> EmitterClasses {
    EmitterClasses(Classes::new([
        ("made_up_glow".to_owned(), class(50.0, 0.5, &[SOURCE_EMISSIVE, SOURCE_GLOW_MAP], &[])),
        ("made_up_window".to_owned(), class(window_nits, 2.0, &[], &["textures/made_up_window*"])),
        ("made_up_flame".to_owned(), class(80.0, 0.5, &[SOURCE_FLAME], &[])),
        ("made_up_barrier".to_owned(), EmitterClass { self_lit: true, ..class(40.0, 0.75, &[], &["textures/made_up_barrier*"]) }),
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
/// BG-292: a surface a self-lit class claims loses its scene light with `classes` (black base, no reflectance, its
/// texture glowing in the emissive colour's hue at the class's terms) and gets its lit look back exactly on `classic`.
/// E2: particle systems too; an emitting one (additive) takes the flame class's terms in its `emit` uniform, smoke
/// (blended, no emissive) never does, and `classic` zeroes them (the shader's lit, capped path exactly).
#[test]
#[allow(clippy::float_cmp)] // exact: white tint stays bit-for-bit white
fn switch_sliders_and_records_rewrite_loaded_emitters() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), sf_tunables_bevy::TunablesPlugin))
        .init_asset::<StandardMaterial>()
        .init_asset::<crate::ParticleMaterial>()
        .init_asset::<Image>();
    add(&mut app);
    app.insert_resource(classes(10.0));
    app.update();
    assert_eq!(EMITTERS.default_value(), "classes", "the game starts on the classes");
    set(&mut app, "render.emitters", "classic");
    let lamp = made(&mut app, "textures/made_up_paper.dds", None, LinearRgba::rgb(0.5, 0.4, 0.3));
    let window = made(&mut app, "textures/made_up_wall.dds", Some("textures/made_up_window_01.dds"), LinearRgba::BLACK);
    let plain = made(&mut app, "textures/made_up_stone.dds", None, LinearRgba::BLACK);
    let barrier = made(&mut app, "textures/made_up_barrier_01.dds", None, LinearRgba::rgb(0.073, 0.073, 0.0365));
    app.update(); // its `Added` event is read the frame after
    let look = |app: &App, h: &Handle<StandardMaterial>| {
        let m = app.world().resource::<Assets<StandardMaterial>>().get(h).unwrap();
        (m.base_color, m.reflectance, m.emissive, m.emissive_exposure_weight)
    };
    let barrier_lit = look(&app, &barrier);
    assert_eq!((barrier_lit.0, barrier_lit.1), (Color::WHITE, crate::map_ab::PLAIN_REFLECTANCE), "classic: lit as authored");
    assert_eq!(app.world().resource::<EmitterRegistry>().tagged.len(), 3, "the three emitting surfaces are tagged");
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
    assert!(close(terms_of(&app, &lamp, 0.5), classic) && close(terms_of(&app, &window, 1.0), classic), "made on classic");
    assert_eq!((emit(&app, &flame), emit(&app, &smoke)), (Vec4::ZERO, Vec4::ZERO), "classic: every system lit and capped");

    set(&mut app, "render.emitters", "classes");
    assert!(near(emit(&app, &flame), flame_terms(80.0, 0.5)), "the flame class: {}", emit(&app, &flame));
    assert_eq!(emit(&app, &smoke), Vec4::ZERO, "smoke keeps the cap");
    set(&mut app, "render.emitter.made_up_flame.nits", "300");
    assert!(near(emit(&app, &flame), flame_terms(300.0, 0.5)), "the flame slider: {}", emit(&app, &flame));
    assert!(close(terms_of(&app, &lamp, 0.5), (50.5, 50.0 / 50.5)), "{:?}", terms_of(&app, &lamp, 0.5));
    assert!(close(terms_of(&app, &window, 1.0), (12.0, 10.0 / 12.0)), "the pattern claims the glow map");

    // The self-lit class: no scene light, the hue (1, 1, 0.5) at floor + nits, whatever the authored strength.
    let (base, reflectance, emissive, weight) = look(&app, &barrier);
    assert_eq!((base, reflectance), (Color::BLACK, 0.0), "no diffuse, no specular");
    assert!((emissive.to_vec3() - Vec3::new(40.75, 40.75, 20.375)).abs().max_element() < 1e-3 && (weight - 40.0 / 40.75).abs() < 1e-5, "{emissive:?} {weight}");
    set(&mut app, "render.emitter.made_up_barrier.floor", "2");
    assert!((look(&app, &barrier).2.red - 42.0).abs() < 1e-3, "its slider moves it");
    let late_barrier = made(&mut app, "textures/made_up_barrier_02.dds", None, LinearRgba::rgb(0.2, 0.2, 0.2));
    assert_eq!(look(&app, &late_barrier).0, Color::BLACK, "one made now is self-lit at once");
    // E1c: the far field reads every class's live terms (slider included).
    let far = live_class_terms();
    assert_eq!(far.get("made_up_barrier"), Some(&Terms { scale: 42.0, weight: 40.0 / 42.0, self_lit: true, tint: [1.0; 3] }), "{far:?}");
    assert_eq!(far.len(), 4);

    // A class tint (live `tint_{r,g,b}`) reaches the near surface and the far terms alike; white is bit-for-bit.
    let white = look(&app, &barrier);
    set(&mut app, "render.emitter.made_up_barrier.tint_r", "0.25");
    set(&mut app, "render.emitter.made_up_barrier.tint_g", "0.45");
    set(&mut app, "render.emitter.made_up_barrier.tint_b", "1.0");
    let want = sf_emitters::tint_weights([0.25, 0.45, 1.0]);
    let far_tint = live_class_terms()["made_up_barrier"].tint;
    assert_eq!(far_tint, want, "the far terms follow the sliders");
    let tinted_look = look(&app, &barrier).2;
    for (got, (w, was)) in [tinted_look.red, tinted_look.green, tinted_look.blue].into_iter().zip(want.into_iter().zip([white.2.red, white.2.green, white.2.blue])) {
        assert!((got - was * w).abs() < 1e-3, "near: {got} vs {}", was * w);
    }
    assert_eq!(live_class_terms()["made_up_glow"].tint, [1.0; 3], "another class is untouched");
    for ch in ["r", "g", "b"] {
        set(&mut app, &format!("render.emitter.made_up_barrier.tint_{ch}"), "1");
    }
    assert_eq!(look(&app, &barrier), white, "white again: the material is bit-for-bit the untinted one");
    assert_eq!(live_class_terms()["made_up_barrier"].tint, [1.0; 3]);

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
    assert_eq!(look(&app, &barrier), barrier_lit, "classic again: the barrier is lit as authored, exactly");
    assert_eq!(look(&app, &late_barrier).0, Color::WHITE, "and one made self-lit gets its base back");
    assert_eq!(emit(&app, &flame), Vec4::ZERO, "classic again: the lit, capped path");
    assert!(live_class_terms().is_empty(), "classic again: the far field's classic emissive");
}

/// A mod's line for a class's tunable stands after the start, where both runs of the registration write the class's
/// own values; a saved class record moves what no line sets.
#[test]
fn a_line_for_a_class_outlives_the_start() {
    use sf_tunables_bevy::sf_tunables::presets::{RecordValue, TunableRecord, apply_mod_values};
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, sf_tunables_bevy::TunablesPlugin)).init_resource::<ClassTunables>().insert_resource(classes(10.0));
    app.add_systems(PreStartup, register_class_tunables)
        .add_systems(Startup, |mut t: ResMut<Tunables>| {
            let line = TunableRecord { value: RecordValue::Float(25.0), source: String::new(), at: String::new() };
            apply_mod_values(&mut t, [("render.emitter.made_up_window.nits", &line, "mine")]);
        })
        .add_systems(PreUpdate, register_class_tunables);
    let nits = |app: &App| {
        let t = app.world().resource::<Tunables>();
        ["window", "glow"].map(|c| narrow(t.float(t.id(&format!("render.emitter.made_up_{c}.nits")).unwrap())))
    };
    app.update();
    app.update();
    assert!(close(nits(&app).into(), (25.0, 50.0)), "{:?}", nits(&app));
    app.insert_resource(classes(12.0));
    app.update();
    assert!(close(nits(&app).into(), (25.0, 50.0)), "the class saved again: {:?}", nits(&app));
    app.world_mut().resource_mut::<Tunables>().clear_layer(SetBy::Mod);
    assert!(close(nits(&app).into(), (12.0, 50.0)), "the line removed: {:?}", nits(&app));
}
