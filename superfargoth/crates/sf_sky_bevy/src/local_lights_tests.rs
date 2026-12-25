//! `light.local.enabled` over Bevy's own visibility: all lights out, and back as their hosts want them.

use bevy::asset::AssetApp;
use bevy_transform::components::Transform;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;

/// How many lights the switch looked at.
#[derive(Resource, Default)]
struct Looked(usize);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        bevy::app::TaskPoolPlugin::default(),
        bevy::asset::AssetPlugin::default(),
        bevy::transform::TransformPlugin,
        bevy::camera::visibility::VisibilityPlugin,
        TunablesPlugin,
    ))
    .init_asset::<bevy::mesh::Mesh>()
    .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
    .init_resource::<Looked>();
    add(&mut app);
    let looked = |lights: Query<(), (Local, Fresh)>, mut n: ResMut<Looked>| n.0 = lights.iter().count();
    app.add_systems(PostUpdate, looked.after(VisibilitySystems::VisibilityPropagate).before(put_out));
    app
}

fn switch(app: &mut App, value: &str) {
    app.world_mut().write_message(SetTunable::new("light.local.enabled".to_owned(), value, SetBy::Console));
    app.update();
}

fn shown(app: &App, light: Entity) -> bool {
    app.world().get::<InheritedVisibility>(light).unwrap().get()
}

#[test]
fn every_light_goes_out_and_comes_back_as_its_host_wants_it() {
    let mut app = app();
    let model = app.world_mut().spawn((Transform::default(), Visibility::Inherited)).id();
    let lamp = app.world_mut().spawn((PointLight::default(), ChildOf(model))).id();
    let spot = app.world_mut().spawn(SpotLight::default()).id();
    let snuffed = app.world_mut().spawn(PointLight::default()).id();
    let dark = app.world_mut().spawn((PointLight::default(), Visibility::Hidden)).id();
    app.update();
    assert_eq!([lamp, spot, snuffed, dark].map(|l| shown(&app, l)), [true, true, true, false]);

    // Twice: the second time finds them all again.
    for _ in 0..2 {
        switch(&mut app, "off");
        assert_eq!([lamp, spot, snuffed, dark].map(|l| shown(&app, l)), [false; 4]);
        assert!(shown(&app, model), "the lamp's body stays");
        // Its own writes are not news to it.
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(app.world().resource::<Looked>().0, 0, "nothing to look at while nothing changes");
        // One that streams in, and one its host shows.
        let late = app.world_mut().spawn(PointLight::default()).id();
        app.world_mut().get_mut::<Visibility>(dark).unwrap().set_changed();
        app.update();
        assert!(!shown(&app, late) && !shown(&app, dark));

        // The player puts one out meanwhile.
        *app.world_mut().get_mut::<Visibility>(snuffed).unwrap() = Visibility::Hidden;
        app.update();
        switch(&mut app, "on");
        assert_eq!([lamp, spot, late, snuffed, dark].map(|l| shown(&app, l)), [true, true, true, false, false]);
        *app.world_mut().get_mut::<Visibility>(snuffed).unwrap() = Visibility::Inherited;
        app.update();
        assert!(shown(&app, snuffed));
    }
}

/// Something that shines later in its life (a torch taken in hand) is not lit while the switch is off.
#[test]
fn what_becomes_a_light_while_off_stays_dark() {
    let mut app = app();
    let torch = app.world_mut().spawn((Transform::default(), Visibility::Inherited)).id();
    switch(&mut app, "off");
    assert!(shown(&app, torch));
    app.world_mut().entity_mut(torch).insert(PointLight::default());
    app.update();
    assert!(!shown(&app, torch));
    switch(&mut app, "on");
    assert!(shown(&app, torch));
}
