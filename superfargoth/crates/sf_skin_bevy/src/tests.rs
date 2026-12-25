use bevy::prelude::*;
use sf_tunables_bevy::TunablesPlugin;

use crate::*;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), TunablesPlugin)).init_asset::<StandardMaterial>().init_asset::<Image>().add_plugins(SkinPlugin);
    // The tunables write their defaults once.
    app.update();
    app
}

fn part(app: &mut App, look: &str) -> Entity {
    let own = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    app.world_mut().spawn((BodyPart(look.to_owned()), MeshMaterial3d(own))).id()
}

fn set(app: &mut App, enabled: bool, full: bool) {
    *app.world_mut().resource_mut::<BodySettings>() = BodySettings { enabled, full, ..BodySettings::default() };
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
fn the_style_is_a_row_of_a_file_and_changes_live() {
    let mut app = app();
    let (skin, eye) = (part(&mut app, "skin"), part(&mut app, "eye-blue"));
    let mut quux = Styles::framework().expect("the styles load");
    quux.0.insert("quux".to_owned(), Style { through: 0.0, iris: 100.0, ..Style::default() });
    app.insert_resource(BodyStyles(quux));
    set(&mut app, true, true);
    let uniform = |app: &App, e| drawn(app, e).expect("dressed").extension.uniform;
    let natural = (uniform(&app, skin), uniform(&app, eye));
    let mut pick = |style: &str| {
        app.world_mut().write_message(sf_tunables_bevy::SetTunable::new(STYLE.name(), style, sf_tunables_bevy::SetBy::User));
        app.update();
        app.update();
        (uniform(&app, skin), uniform(&app, eye))
    };
    let painted = pick("painted");
    assert!(painted.0.b.y > natural.0.b.y && painted.1.c.x > natural.1.c.x, "more light through skin, a brighter iris");
    let own = pick("quux");
    assert!(own.0.b.y == 0.0 && (own.1.c.z - 1.0).abs() < 1e-6, "one more style is one more row; a colour ends at white");
    assert!((own.1.c.x / own.1.c.z - natural.1.c.x / natural.1.c.z).abs() < 1e-5, "the iris keeps its colour");
    assert_eq!(pick("nobody's"), natural);
    assert!(Styles::parse("{\"x\": (scatter: 0.0)}").is_err());
}

#[test]
fn a_part_follows_its_own_material() {
    let mut app = app();
    let skin = part(&mut app, "skin");
    let own = app.world().get::<MeshMaterial3d<StandardMaterial>>(skin).unwrap().0.clone();
    set(&mut app, true, true);
    app.update();
    app.world_mut().resource_mut::<Assets<StandardMaterial>>().get_mut(&own).unwrap().base_color = Color::linear_rgb(0.1, 0.2, 0.3);
    app.update();
    app.update();
    assert_eq!(drawn(&app, skin).expect("dressed").base.base_color, Color::linear_rgb(0.1, 0.2, 0.3));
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
