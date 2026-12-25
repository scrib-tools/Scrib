use bevy::prelude::*;
use sf_tunables_bevy::TunablesPlugin;

use crate::*;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TunablesPlugin)).init_asset::<StandardMaterial>().init_asset::<Image>().add_plugins(SkinPlugin);
    app
}

fn part(app: &mut App, look: &str) -> Entity {
    let own = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    app.world_mut().spawn((BodyPart(look.to_owned()), MeshMaterial3d(own))).id()
}

fn set(app: &mut App, enabled: bool, full: bool) {
    *app.world_mut().resource_mut::<BodySettings>() = BodySettings { enabled, full };
    app.update();
}

fn drawn(app: &App, e: Entity) -> Option<&BodyMaterial> {
    app.world().get::<MeshMaterial3d<BodyMaterial>>(e).and_then(|m| app.world().resource::<Assets<BodyMaterial>>().get(&m.0))
}

#[test]
fn the_switch_dresses_and_undresses() {
    let mut app = app();
    let (skin, eye, unknown) = (part(&mut app, "skin"), part(&mut app, "eye-blue"), part(&mut app, "bark"));
    app.update();
    assert!(drawn(&app, skin).is_none(), "off by default");
    set(&mut app, true, true);
    let m = drawn(&app, skin).expect("dressed");
    assert!(m.extension.kind == BodyKind::Skin && m.extension.full && m.extension.table.is_some());
    assert_eq!(drawn(&app, eye).map(|m| m.extension.kind), Some(BodyKind::Eye));
    assert!(app.world().get::<MeshMaterial3d<StandardMaterial>>(skin).is_none(), "drawn once");
    assert!(app.world().get::<MeshMaterial3d<StandardMaterial>>(unknown).is_some(), "an unknown look changes nothing");
    set(&mut app, true, false);
    assert_eq!(drawn(&app, skin).map(|m| m.extension.full), Some(false), "the cheaper arm is live");
    set(&mut app, false, false);
    assert!(drawn(&app, skin).is_none() && app.world().get::<MeshMaterial3d<StandardMaterial>>(skin).is_some());
}

#[test]
fn a_look_with_a_number_that_is_none_is_refused_by_name() {
    let good = "{\"x\": Hair((tone: None, along: U, roughness: 0.3, shifts: (0.0, 0.1), sharpness: 50.0, through: 0.5, uneven: 0.0))}";
    assert!(Looks::parse(good).is_ok());
    let bad = Looks::parse(&good.replace("50.0", "0.0")).expect_err("no sharpness").to_string();
    assert!(bad.contains("\"x\"") && bad.contains("sharpness"), "{bad}");
}

#[test]
fn scattering_moves_light_past_the_edge_red_first_and_loses_none() {
    // Flat skin is plain skin.
    for cos in [-0.5_f32, 0.0, 0.4, 1.0] {
        for c in profile::scattered(cos, 0.0, 1.0) {
            assert!((c - cos.max(0.0)).abs() < 0.005, "{cos}: {c}");
        }
    }
    let [r, g, b] = profile::scattered(-0.1, 0.1, 1.0);
    assert!(r > g && g > b && r > 0.01, "{r} {g} {b}");
    // Round the whole ring as much light as without: 2 / tau of it.
    let steps = 720_u16;
    let mean = (0..steps).map(|i| profile::scattered((f32::from(i) * std::f32::consts::TAU / f32::from(steps)).cos(), 0.1, 1.0)[0]).sum::<f32>() / f32::from(steps);
    assert!((mean - std::f32::consts::FRAC_1_PI).abs() < 0.005, "{mean}");
}
