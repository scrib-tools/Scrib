//! `in_water`: which shader takes it, what the water does to a colour, and where nothing is drawn, counted (llvmpipe will do).

use bevy::camera::Exposure;
use sf_render_order_bevy::EyeMedium;

use super::*;

const WHITE: [f32; 4] = [1.0; 4];

/// A white card in water that daylight reaches from all round.
fn speck(spawn: Spawn, life: f32) -> EmitterDef {
    EmitterDef { in_water: true, light: Light::Lit, ..card(spawn, WHITE, life) }
}

/// Clear water without end, the eye `depth_m` deep.
fn clear(depth_m: f32) -> EyeMedium {
    EyeMedium { depth_m, kd_scale: 1.0, ..default() }
}

fn stage(effects: Vec<(String, EmitterDef)>, medium: Option<EyeMedium>) -> Stage {
    let mut stage = Stage::new(effects);
    stage.app.insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 400.0, ..default() });
    if let Some(medium) = medium {
        stage.app.insert_resource(medium);
    }
    stage
}

/// A file without the word keeps its shader and its properties; the word brings the water's into the update stage alone.
#[test]
fn only_what_is_in_water_carries_the_water() {
    let text = |def: &EmitterDef| {
        let made = bevy_hanabi::EffectShaderSources::generate(&Variant::of(def).asset(), None, 0).unwrap();
        [made.init_shader_source, made.update_shader_source, made.render_shader_source]
    };
    let dry = text(&card(Spawn::Burst(1), GREEN, 5.0)).concat();
    assert!(!dry.contains("water") && !dry.contains("WATER") && !dry.contains("HAZE"));
    let [_, update, render] = text(&speck(Spawn::Burst(1), 5.0));
    assert!(update.contains("s.water_eye") && update.contains("s.water_light.rgb * (1.0 - clear)") && !update.contains("WATER") && !update.contains("HAZE") && !render.contains("s.water"));
    // The water's own light is in the scene already.
    let [_, adds, _] = text(&EmitterDef { blend: Blend::Add, ..speck(Spawn::Burst(1), 5.0) });
    assert!(adds.contains("s.water_eye") && !adds.contains("(1.0 - clear)"));
}

/// Without water round the eye it does not start, and what runs ends; a mixed effect plays on.
#[test]
#[ignore = "needs a GPU adapter"]
fn it_runs_while_the_eye_is_under() {
    let mut stage = stage(vec![("speck".into(), speck(Spawn::Rate(20.0), 1.0))], None);
    let play = |stage: &mut Stage| {
        stage.play("speck", FxPlace::World(there(0.0, 0.0)), Some(1));
        stage.run(3);
        stage.stats().running
    };
    assert_eq!(play(&mut stage), 0);
    stage.app.insert_resource(clear(5.0));
    assert_eq!(play(&mut stage), 1);
    stage.wait(10);
    stage.app.world_mut().remove_resource::<EyeMedium>();
    stage.run(80);
    assert_eq!(stage.stats().running, 0);
}

/// On the picture it is what [`EyeMedium::seen`] says, over the surface it is not there.
#[test]
#[ignore = "needs a GPU adapter"]
#[allow(clippy::cast_possible_truncation)]
fn the_water_hides_it_as_the_reference_says() {
    let linear = |srgb: [u8; 3]| Color::srgb_u8(srgb[0], srgb[1], srgb[2]).to_linear().to_vec3();
    let shoot = |medium: EyeMedium, up: f64| {
        let mut stage = stage(vec![("speck".into(), speck(Spawn::Burst(1), 100.0))], Some(medium));
        stage.play("speck", FxPlace::World(there(0.0, up)), None);
        stage.wait(1);
        stage.run(5);
        linear(stage.shoot().at(0.0, up as f32, 1))
    };
    let exposure = Exposure::default().exposure();
    let colour = shoot(clear(50.0), 0.0) / exposure;
    assert!(colour.min_element() * exposure > 0.05, "{colour}");
    let medium = EyeMedium { sigma_t: Vec3::new(0.12, 0.06, 0.02), light: Vec3::new(0.02, 0.1, 0.2) / exposure, kd_scale: 0.5, depth_m: 4.0 };
    for up in [0.0, 2.0, -3.0] {
        let way = Vec3::new(0.0, up as f32, 10.0).length();
        let (seen, says) = (shoot(medium, up), medium.seen(colour, way, 4.0 - up as f32) * exposure);
        eprintln!("{up} m up: seen {seen}, the reference {says}");
        assert!((seen - says).abs().max_element() < 0.012, "{seen} {says}");
    }
    assert_eq!(shoot(clear(1.0), 2.0), Vec3::ZERO, "over the surface");
}

/// It rises to the surface, which is a ground that faces down, lies under it for as long as its file says, then is gone.
#[test]
#[ignore = "needs a GPU adapter"]
#[allow(clippy::cast_precision_loss)] // pixels
fn a_bubble_stops_under_the_surface() {
    // 1 m/s up: 9.81 x 0.5 / 4.905.
    let bubble = EmitterDef { gravity: -0.5, drag: 4.905, lies_s: (2.0, 2.0), size_m: vec![(0.0, 0.2)], ..speck(Spawn::Burst(20), 10.0) };
    let mut stage = stage(vec![("bubble".into(), bubble)], Some(clear(2.0)));
    let ground = Some((there(0.0, 2.0), Vec3::NEG_Y));
    stage.app.world_mut().write_message(FxRequest::from(PlayFx { ground, ..PlayFx::new(RecordId::new("bubble"), FxPlace::World(there(0.0, 0.0))) }));
    stage.wait(20);
    let mut row = |frames: usize| {
        stage.run(frames);
        let shot = stage.shoot();
        (0..160).filter(|y| shot.0[y * 240..(y + 1) * 240].iter().any(|p| p[..3].iter().any(|v| *v > 8))).map(|y| (80.0 - y as f32) / 20.0).reduce(f32::max)
    };
    let (rises, lies, gone) = (row(30), row(120), row(200));
    eprintln!("top of the bubbles: on its way {rises:?}, under the surface {lies:?}, then {gone:?}");
    assert!(rises.is_some_and(|y| y > 0.1 && y < 1.5));
    assert!(lies.is_some_and(|y| (1.85..=2.15).contains(&y)));
    assert_eq!(gone, None);
}
