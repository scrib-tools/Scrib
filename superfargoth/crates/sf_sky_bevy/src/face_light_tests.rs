//! The light on a face over real frames: it comes in the dark, stands before the face, and goes with its wish, its switch or the day.

use std::time::Duration;

use bevy_math::Quat;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use sf_sky::exposure::Anchor;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;

const FACE: FaceLight = FaceLight { face: Vec3::new(0.0, 0.0, -1.7), partner: Vec3::new(1.0, 0.0, -0.2) };

fn readout(ev100: f32) -> ExposureReadout {
    ExposureReadout { anchor: Anchor { reference_ev100: ev100, expected_ev100: ev100 }, camera_ev100: ev100, ..ExposureReadout::default() }
}

/// An app with a camera turned a quarter round, in a place of this exposure.
fn app(ev100: f32) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin)).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(100)));
    build(&mut app);
    let turned = Transform::from_rotation(Quat::from_rotation_y(1.5));
    let camera = app.world_mut().spawn((turned, readout(ev100), RenderLayers::layer(3))).id();
    app.update();
    (app, camera)
}

fn switch(app: &mut App, on: &str) {
    app.world_mut().write_message(SetTunable::new("light.face.enabled".to_owned(), on, SetBy::Console));
}

fn lights(app: &mut App) -> Vec<(f32, Transform)> {
    let world = app.world_mut();
    world.query_filtered::<(&SpotLight, &Transform), With<FaceKey>>().iter(world).map(|(l, t)| (l.intensity, *t)).collect()
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

#[test]
fn it_comes_softly_in_the_dark_and_goes_with_the_talk() {
    let (mut app, camera) = app(7.0);
    app.world_mut().entity_mut(camera).insert(FACE);
    frames(&mut app, 3);
    assert!(lights(&mut app).is_empty(), "off until switched on");

    switch(&mut app, "on");
    frames(&mut app, 3);
    let [(early, _)] = lights(&mut app)[..] else { panic!("one light") };
    frames(&mut app, 20);
    let [(full, at)] = lights(&mut app)[..] else { panic!("still one") };
    assert!(early > 0.0 && early < full, "{early} of {full}");
    assert!((full / FaceLightSettings::default().lumens(7.0) - 1.0).abs() < 1e-3);

    // It looks at the face, whichever way the camera is turned.
    let turned = app.world().get::<Transform>(camera).unwrap().rotation;
    let (place, looks) = (turned * at.translation, turned * *at.forward());
    assert!(looks.dot((FACE.face - place).normalize()) > 0.999, "{looks}");
    assert!(place.z > FACE.face.z && place.y > 0.0, "before the face and above: {place}");

    app.world_mut().entity_mut(camera).remove::<FaceLight>();
    frames(&mut app, 2);
    assert!(lights(&mut app)[0].0 < full, "it fades");
    frames(&mut app, 20);
    assert!(lights(&mut app).is_empty());
}

#[test]
fn a_bright_place_has_none_and_the_switch_takes_it_away() {
    let (mut app, camera) = app(15.0);
    switch(&mut app, "on");
    app.world_mut().entity_mut(camera).insert(FACE);
    frames(&mut app, 5);
    assert!(lights(&mut app).is_empty(), "day");
    app.world_mut().entity_mut(camera).insert(readout(3.0));
    frames(&mut app, 20);
    assert_eq!(lights(&mut app).len(), 1);
    switch(&mut app, "off");
    frames(&mut app, 20);
    assert!(lights(&mut app).is_empty());
}

/// Its own light moves the meter, never itself; a camera that is gone takes it along.
#[test]
fn it_does_not_follow_the_meter_it_moves() {
    let (mut app, camera) = app(7.0);
    switch(&mut app, "on");
    app.world_mut().entity_mut(camera).insert(FACE);
    frames(&mut app, 20);
    let before = lights(&mut app)[0].0;
    app.world_mut().get_mut::<ExposureReadout>(camera).unwrap().camera_ev100 = 9.0;
    frames(&mut app, 5);
    assert!((lights(&mut app)[0].0 / before - 1.0).abs() < 1e-6);
    app.world_mut().entity_mut(camera).despawn();
    app.update();
    assert!(lights(&mut app).is_empty());
}
