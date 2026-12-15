//! The lightning scene: its panel's buttons call strikes that land in its view on the tallest thing around.

use std::sync::Arc;

use bevy::ecs::message::Messages;
use bevy::math::{DVec2, DVec3};
use bevy::prelude::*;
use sf_atmos_bevy::CloudCamera;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_scenekit_bevy::{ActiveKit, KitActions, press};
use sf_weather_bevy::CallLightning;
use sf_weather_bevy::sf_weather::{StrikeLand, StrikeSeek, strike::pick};
use sf_world::bake::BakedIndex;

use super::lightning::{KIT, STRIKES, add};
use crate::strike_land::Land;

const EYE: DVec3 = DVec3::new(290.0, 180.0, 760.0);
const AT: DVec3 = DVec3::new(1_490.0, 150.0, 620.0);

/// What the buttons ask for, pressed in turn from the scene's camera.
fn calls() -> Vec<CallLightning> {
    let kit = Kit::parse(&mw_base::GAME.text(&format!("levels/{KIT}.kit.ron"))).expect("the kit parses");
    assert!(kit.quick_keys().is_empty());
    let mut app = App::new();
    app.init_resource::<KitActions>().init_resource::<sf_scenekit_bevy::KitToast>().add_message::<CallLightning>().insert_resource(ActiveKit { scene: KIT.to_owned(), kit });
    let camera = Transform::from_translation(EYE.as_vec3()).looking_at(AT.as_vec3(), Vec3::Y);
    app.world_mut().spawn((GlobalTransform::from(camera), CloudCamera));
    add(&mut app);
    for row in ["near", "near", "far", "far"] {
        press(app.world_mut(), row, None).expect("the button works");
    }
    app.world_mut().resource_mut::<Messages<CallLightning>>().drain().collect()
}

#[test]
fn every_press_is_another_strike_in_the_view() {
    let calls = calls();
    assert_eq!(calls.len(), 4);
    assert!((1..4).all(|i| calls[..i].iter().all(|c| c.seed != calls[i].seed)), "{calls:?}");
    let eye = DVec2::new(EYE.x, EYE.z);
    for (c, ahead) in calls.iter().zip([STRIKES[0].1, STRIKES[0].1, STRIKES[1].1, STRIKES[1].1]) {
        assert!((c.at.distance(eye) - ahead).abs() < 1.0);
        let reach = StrikeSeek::default();
        assert!((reach.radius_m + reach.reach_m) / ahead < 0.62, "within about 37 degrees of the middle");
    }
}

/// On the real land: the target is under the cloud, and nothing the seek compared stands higher.
#[test]
fn the_scenes_strikes_hit_the_tallest_thing_around() {
    let scenes = mw_base::GAME.text("scenes.ron");
    assert!(scenes.contains("camera: \"290,180,760,1490,150,620\""));
    let Some(bake) = mw_testkit::bake() else { return };
    let reader = BakedIndex::new(bake.store.clone(), Arc::new(bake.manifest.clone()));
    let land = Land::read(&reader, &bake.store, &bake.manifest, &mw_bake::world::exterior(), 0.0).expect("the land");
    println!("{} tall objects", land.tall_objects());
    let seek = StrikeSeek::default();
    let mut objects = 0;
    for c in calls() {
        let hit = pick(&seek, &land as &dyn StrikeLand, c.seed, c.at, 250.0).expect("a target under the cloud");
        println!("{hit:?}");
        assert!(hit.ground < 250.0 && hit.pos.distance(c.at) <= seek.radius_m + seek.reach_m);
        assert_eq!(land.highest(hit.pos, 0.5).map(|h| h.top), Some(hit.top));
        objects += usize::from(hit.top > hit.ground);
    }
    assert!(objects >= 2, "{objects} of 4 hit an object");
}
