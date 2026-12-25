//! A made-up game's bodies in a made-up lake: one without any effect told of, one whose sheet is on another entity.

use sf_coords::WorldPos;
use sf_water::swim::WADE_MIN_FACTOR;
use sf_controller_bevy::{MoverMode, SWIM_SPEED_SCALE};

use super::crowd_tests::{app, drink, loco, looked, made, place, spawn};
use super::transition;
use crate::testing::{fins, pond_skater};
use crate::swim::InWater;
use crate::{SheetElsewhere, Sinks, SwimEffects};
use bevy_ecs::entity::Entity;
use glam::Vec3;

fn mode(app: &mut bevy_app::App, e: Entity) -> MoverMode {
    let mut mode = MoverMode::Ground;
    loco(app, e, |l| mode = l.mode);
    mode
}

/// SW-1: only entering or leaving the water logs; a wave moving a swimmer's surface does not.
#[test]
fn swim_log_fires_on_real_changes_only() {
    let swim = |surface| MoverMode::Swim { surface };
    assert_eq!(transition(swim(1.0), swim(1.1)), None);
    assert_eq!(transition(MoverMode::Ground, swim(1.0)), Some(true));
    assert_eq!(transition(swim(1.0), MoverMode::Ground), Some(false));
    assert_eq!(transition(MoverMode::Ground, MoverMode::Ground), None);
}

/// A game that tells of no effects: its movers and action bodies swim in the lake and stand again out of it, nowhere is dry, and
/// nobody's sheet is looked up whatever runs on it.
#[test]
fn without_effects_a_body_swims_and_gets_out() {
    let mut app = app(false);
    app.insert_resource(SwimEffects::default());
    for n in [1, 3] {
        let [body, _] = spawn(&mut app, n, -1.5);
        drink(&mut app, n, fins(), 50.0, 100.0);
        drink(&mut app, n, pond_skater(), 0.0, 100.0);
        assert_eq!(looked(&mut app, 10), 0, "nothing to look for");
        assert!(matches!(mode(&mut app, body), MoverMode::Swim { surface } if (surface - 1.5).abs() < 1e-3), "person {n} swims");
        assert_eq!(made(&app, body), Some((SWIM_SPEED_SCALE.default_value().to_bits(), None)), "no faster, no floor");
        loco(&mut app, body, |l| l.position = WorldPos::ORIGIN.offset(Vec3::Y));
        app.update();
        assert_eq!(mode(&mut app, body), MoverMode::Ground, "person {n} is out");
        loco(&mut app, body, |l| l.position = WorldPos::ORIGIN.offset(Vec3::Y * -1.5));
        app.update();
        place(&mut app, None);
        app.update();
        assert_eq!(mode(&mut app, body), MoverMode::Ground, "nowhere is no water");
        place(&mut app, Some(crate::testing::island()));
    }
}

/// The sheet on another entity counts for the body that names it, and for it only; without the link it does not.
#[test]
fn a_sheet_elsewhere_is_found_by_its_link() {
    let mut app = app(false);
    let [linked, sheet] = spawn(&mut app, 0, -1.0);
    let [other, _] = spawn(&mut app, 1, -1.0);
    assert_eq!(app.world().get::<SheetElsewhere>(linked), Some(&SheetElsewhere(sheet)));
    drink(&mut app, 0, fins(), 50.0, 100.0);
    drink(&mut app, 0, pond_skater(), 0.0, 100.0);
    for _ in 0..3 {
        app.update();
    }
    let base = SWIM_SPEED_SCALE.default_value();
    let (stroke, floor) = made(&app, linked).expect("a body");
    assert!((f32::from_bits(stroke) - 1.5 * base).abs() < 1e-6 && floor.is_some(), "faster, and on the water");
    assert_eq!(made(&app, other), Some((base.to_bits(), None)), "nobody else's");
    app.world_mut().entity_mut(linked).remove::<SheetElsewhere>();
    app.update();
    assert_eq!(made(&app, linked), Some((base.to_bits(), None)), "no link, no sheet");
}

/// Who sinks stands on the bed however deep, in the water all the same and slowed as the deepest wader; it swims once it no longer
/// sinks, and a swimmer who begins to sink stops. Movers and action bodies alike.
#[test]
fn who_sinks_never_swims() {
    let mut app = app(false);
    for n in [1, 3] {
        let [body, _] = spawn(&mut app, n, -5.0);
        app.world_mut().entity_mut(body).insert(Sinks);
        // The first update of an app has no fixed step.
        app.update();
        app.update();
        let drag = |app: &mut bevy_app::App| {
            let mut drag = 0.0;
            loco(app, body, |l| drag = l.water_drag);
            drag
        };
        assert_eq!(mode(&mut app, body), MoverMode::Ground, "person {n} stands");
        assert!((drag(&mut app) - (1.0 - WADE_MIN_FACTOR.default_value())).abs() < 1e-6, "person {n} is slowed");
        assert!(app.world().resource::<InWater>().0.contains(&body), "person {n} is in the water");
        app.world_mut().entity_mut(body).remove::<Sinks>();
        app.update();
        assert!(matches!(mode(&mut app, body), MoverMode::Swim { .. }), "person {n} swims");
        assert_eq!(drag(&mut app).to_bits(), 0);
        app.world_mut().entity_mut(body).insert(Sinks);
        app.update();
        assert_eq!(mode(&mut app, body), MoverMode::Ground, "person {n} sinks again");
    }
}
