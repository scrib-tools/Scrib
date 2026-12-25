//! A person on a stage while skin, eyes and hair wear their looks (`sf_skin_bevy`): its copies wear them too, in every frame.

use bevy::prelude::*;
use sf_character_bevy::{OnStage, SfCharacterPlugin, StageCopy, ViewCopy};
use sf_skin_bevy::{BodyMaterial, BodyPart, BodySettings};
use sf_view_bevy::stage_layers;

use crate::tests::{app as people, body, person, wait};
use crate::{Human, HumanBody};

type Drawn = (Option<Handle<StandardMaterial>>, Option<Handle<BodyMaterial>>);

fn drawn(w: &World, e: Entity) -> Drawn {
    (w.get::<MeshMaterial3d<StandardMaterial>>(e).map(|m| m.0.clone()), w.get::<MeshMaterial3d<BodyMaterial>>(e).map(|m| m.0.clone()))
}

fn looks(app: &mut App, enabled: bool) {
    app.world_mut().resource_mut::<BodySettings>().enabled = enabled;
}

/// Every mesh has one copy, drawn as it is and once. How many wear a look.
fn whole(app: &mut App, who: Entity) -> usize {
    let copies: Vec<_> = app.world_mut().query_filtered::<(Entity, &ViewCopy), With<StageCopy>>().iter(app.world()).map(|(e, c)| (e, c.source)).collect();
    assert_eq!(copies.len(), body(app, who).meshes().count());
    let w = app.world();
    let mut worn = 0;
    for (copy, part) in copies {
        let (own, look) = drawn(w, copy);
        assert!(own.is_some() != look.is_some(), "drawn once: {own:?} {look:?}");
        worn += usize::from(look.is_some());
        assert_eq!((own, look), drawn(w, part), "as its part");
        assert_eq!(w.get::<BodyPart>(copy), w.get::<BodyPart>(part));
    }
    worn
}

#[test]
fn a_person_on_stage_wears_its_looks_there_too() {
    let mut app = people(true);
    app.init_asset::<Image>().add_plugins((sf_skin_bevy::SkinPlugin, SfCharacterPlugin));
    app.update();
    let who = person(&mut app, Human { worn: vec!["hair".to_owned(), "shirt".to_owned()], ..Human::default() });
    looks(&mut app, true);
    wait(&mut app);
    // The looks were on before the stage came.
    app.world_mut().entity_mut(who).insert(OnStage(stage_layers()));
    app.update();
    let worn = whole(&mut app, who);
    assert!(worn >= 2, "skin and hair: {worn}");

    // On and off while it stands there.
    for (enabled, expected) in [(false, 0), (true, worn), (false, 0), (true, worn)] {
        looks(&mut app, enabled);
        for _ in 0..3 {
            app.update();
            assert_eq!(whole(&mut app, who), expected, "looks on: {enabled}");
        }
    }

    // A host gives a dressed mesh another material.
    let skin = body(&app, who).meshes().find(|&e| app.world().get::<BodyPart>(e).is_some_and(|p| p.0 == "skin")).expect("skin");
    let before = drawn(app.world(), skin);
    let other = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    app.world_mut().entity_mut(skin).insert(MeshMaterial3d(other));
    for _ in 0..3 {
        app.update();
        assert_eq!(whole(&mut app, who), worn);
    }
    assert_ne!(drawn(app.world(), skin), before);

    // Another figure in its place.
    let tall = sf_human::HumanShape([("legs".to_owned(), 1.0)].into_iter().collect());
    app.world_mut().get_mut::<Human>(who).unwrap().shape = tall.clone();
    for _ in 0..1000 {
        app.update();
        assert_eq!(whole(&mut app, who), worn);
        if app.world().get::<HumanBody>(who).unwrap().shape() == Some(&tall) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("no new figure");
}
