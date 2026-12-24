//! The near half without a renderer: who gets a slot and when it is given back, what pushes, and that nothing runs with none near.
#![allow(clippy::float_cmp)] // values handed on, not computed

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use sf_coords::WorldPos;
use sf_wind_bevy::WindOrigin;

use crate::tests::{app, cloth, drawn, fill, kinds, tune};
use crate::*;

/// Cloth on, its kind one that can be touched, a camera at the origin.
fn near_app() -> (App, Entity) {
    let mut app = app();
    fill(&mut app, &kinds(1.0, 0.12).replace("wind_height_m: 5", "touch: true, wind_height_m: 5"));
    let eye = app.world_mut().spawn((Camera3d::default(), Transform::default())).id();
    tune(&mut app, "cloth.enabled", "true");
    (app, eye)
}

/// A flag whose middle is `z` metres before the camera.
fn flag(app: &mut App, z: f32) -> Entity {
    app.world_mut().spawn((cloth("pennon"), Transform::from_xyz(-0.75, 0.5, -z))).id()
}

fn look_from(app: &mut App, eye: Entity, z: f32) {
    app.world_mut().get_mut::<Transform>(eye).unwrap().translation.z = z;
}

fn weight(app: &App, cloth: Entity) -> Option<f32> {
    app.world().resource::<NearCloths>().of(cloth).map(|(_, w)| w)
}

fn slot(app: &App, cloth: Entity) -> u32 {
    drawn(app, cloth).unwrap().2 >> 16 & 0xff
}

fn uploads(app: &mut App) -> usize {
    let near = app.world().resource::<hang::Drawn>().slots.as_ref().unwrap().id();
    app.world_mut().resource_mut::<Messages<AssetEvent<_>>>().drain().filter(|e| e.is_modified(near)).count()
}

#[test]
fn the_nearest_get_slots_and_give_them_back_at_weight_0() {
    let (mut app, eye) = near_app();
    tune(&mut app, "cloth.max_near", "2");
    let [a, b, c, far] = [4.0, 6.0, 8.0, 30.0].map(|z| flag(&mut app, z));
    app.update();
    assert_eq!([a, b, c, far].map(|e| weight(&app, e)), [Some(0.0), Some(0.0), None, None], "the nearest first, from the far shape");
    let seeds = [a, b].map(|e| drawn(&app, e).unwrap().2 & 0xffff);
    app.update();
    let w = weight(&app, a).unwrap();
    assert!((w - 0.016 / 0.5).abs() < 1e-4, "not faster than blend_s: {w}");
    for _ in 0..40 {
        app.update();
    }
    assert!(weight(&app, a) == Some(1.0) && weight(&app, b) == Some(1.0) && slot(&app, a) != slot(&app, b) && slot(&app, c) == 0);
    assert_eq!([a, b].map(|e| drawn(&app, e).unwrap().2 & 0xffff), seeds);
    // A little nearer to the third than to the first: no exchange. Clearly nearer: the first fades, and only then the third begins.
    look_from(&mut app, eye, -6.2);
    app.update();
    assert!(weight(&app, a) == Some(1.0) && weight(&app, c).is_none());
    look_from(&mut app, eye, -8.0);
    let mut last = 1.0;
    while let Some(w) = weight(&app, a) {
        assert!(w <= last && last - w < 0.04 && weight(&app, c).is_none(), "{w} after {last}");
        last = w;
        app.update();
    }
    assert!(last == 0.0 && slot(&app, a) == 0 && weight(&app, c) == Some(0.0));

    // Beyond the distance by less than the margin: at weight 0, but still there.
    look_from(&mut app, eye, 4.5);
    for _ in 0..60 {
        app.update();
    }
    assert_eq!((weight(&app, a), weight(&app, b), weight(&app, c)), (Some(0.5), Some(0.0), None));
    look_from(&mut app, eye, 5.5);
    app.update();
    app.update();
    assert_eq!(weight(&app, b), None);
    // Despawned, changed, or switched off.
    app.world_mut().get_mut::<Cloth>(a).unwrap().look.color = Color::BLACK;
    app.update();
    assert!(slot(&app, a) == 1 && weight(&app, a) == Some(0.0), "begins anew");
    app.world_mut().despawn(a);
    app.update();
    assert_eq!(app.world().resource::<NearCloths>().count(), 0);
    look_from(&mut app, eye, 0.0);
    app.update();
    tune(&mut app, "cloth.enabled", "false");
    assert_eq!(app.world().resource::<NearCloths>().count(), 0);
}

#[test]
fn nothing_runs_with_none_near() {
    let (mut app, eye) = near_app();
    let one = flag(&mut app, 5.0);
    look_from(&mut app, eye, 30.0);
    app.update();
    app.update();
    uploads(&mut app);
    for _ in 0..3 {
        app.update();
    }
    assert!(weight(&app, one).is_none() && uploads(&mut app) == 0);
    look_from(&mut app, eye, 0.0);
    app.update();
    app.update();
    assert!(weight(&app, one).is_some() && uploads(&mut app) > 0);
    // Switched off it fades, then nothing is left.
    tune(&mut app, "cloth.touch", "false");
    for _ in 0..60 {
        app.update();
    }
    uploads(&mut app);
    app.update();
    assert!(weight(&app, one).is_none() && slot(&app, one) == 0 && uploads(&mut app) == 0);
    tune(&mut app, "cloth.touch_distance_m", "2");
    tune(&mut app, "cloth.touch", "true");
    assert!(weight(&app, one).is_none(), "the distance is the tunable's");
    tune(&mut app, "cloth.touch_distance_m", "12");
    assert!(weight(&app, one).is_some());
    // The simulation's own reach it as well.
    tune(&mut app, "cloth.sim.spacing_m", "0.3");
    let points = app.world().resource::<NearCloths>().of(one).unwrap().0.points();
    assert!(points[0] <= 6, "{points:?}");
}

/// How a thing's way ends.
#[derive(Clone, Copy, PartialEq)]
enum End {
    /// It flies on.
    Stays,
    /// It is taken away in the frame of its way.
    Gone,
    /// So, and whoever took it away told the way.
    Told,
}

/// Where a flag is a few frames after a thing went `way` metres in one frame, from before it to behind it, while the origin moved.
fn pushed(thing: Option<ClothPusher>, way: f32, shift: Vec3, end: End) -> Vec<Vec3> {
    let (mut app, eye) = near_app();
    let one = flag(&mut app, 4.0);
    let still = |app: &App| app.world().resource::<NearCloths>().of(one).unwrap().0.positions().to_vec();
    let from = Vec3::new(0.0, 0.0, -4.0 + 0.5 * way);
    let pusher = thing;
    let thing = thing.map(|p| app.world_mut().spawn((p, Transform::from_translation(from))).id());
    // A wind along the sheet, so that it is where the thing goes.
    app.world_mut().resource_mut::<sf_wind_bevy::WindField>().state.wind.velocity = Vec2::new(12.0, 0.0);
    for _ in 0..60 {
        app.update();
    }
    // The origin moves: everything has other coordinates, and is where it was.
    let move_all = [Some(eye), Some(one), thing];
    for entity in move_all.into_iter().flatten() {
        app.world_mut().get_mut::<Transform>(entity).unwrap().translation -= shift;
    }
    app.world_mut().resource_mut::<WindOrigin>().0 = WorldPos::default().offset(shift);
    if let Some((thing, pusher)) = thing.zip(pusher) {
        app.world_mut().get_mut::<Transform>(thing).unwrap().translation.z -= way;
        if end != End::Stays {
            app.world_mut().despawn(thing);
        }
        if end == End::Told {
            let was = pusher.ends.map(|p| WorldPos::default().offset(from + p));
            let push = ClothPush { was, now: was.map(|p| p.offset(Vec3::NEG_Z * way)), radius: pusher.radius, firmness: pusher.firmness, layers: None };
            app.world_mut().resource_mut::<ClothPushes>().0.push(push);
        }
    }
    for _ in 0..4 {
        app.update();
    }
    still(&app)
}

/// The farthest any point is from where it is in the other.
fn apart(a: &[Vec3], b: &[Vec3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max)
}

fn arrow() -> ClothPusher {
    ClothPusher::capsule(Vec3::ZERO, Vec3::Z * 0.7, 0.01)
}

#[test]
fn a_way_pushes_an_origin_shift_and_a_jump_do_not() {
    let ball = Some(ClothPusher::ball(0.3));
    let pushed = |thing, way, shift| pushed(thing, way, shift, End::Stays);
    let (none, shift) = (pushed(None, 0.0, Vec3::ZERO), Vec3::new(1000.0, 0.0, -500.0));
    let flies = pushed(Some(arrow()), 2.0, Vec3::ZERO);
    let arrow_moves = apart(&none, &flies);
    let over_a_shift = apart(&flies, &pushed(Some(arrow()), 2.0, shift));
    let jumps = apart(&none, &pushed(Some(arrow()), 40.0, Vec3::ZERO));
    let (rests, rests_shifted) = (pushed(ball, 0.0, Vec3::ZERO), pushed(ball, 0.0, shift));
    let (held, held_over_a_shift) = (apart(&none, &rests), apart(&rests, &rests_shifted));
    println!("m from where it were: an arrow {arrow_moves:.4}, over a shift {over_a_shift:.4} more, put across {jumps:.4}; a resting ball {held:.4}, over a shift {held_over_a_shift:.4} more");
    assert!(arrow_moves > 0.02 && over_a_shift < 0.2 * arrow_moves && jumps < 1e-4);
    assert!(held > 0.05 && held_over_a_shift < 0.2 * held);
}

/// An arrow that is taken away in the frame it went through the cloth: its last piece of way is lost, unless it is told. Then it pushes
/// as if it had flown on, over an origin shift in that frame too, and however fast it is.
#[test]
fn the_last_way_of_what_is_gone_counts_when_told() {
    let shift = Vec3::new(1000.0, 0.0, -500.0);
    let none = pushed(None, 0.0, Vec3::ZERO, End::Stays);
    let flies = pushed(Some(arrow()), 2.0, Vec3::ZERO, End::Stays);
    let gone = apart(&none, &pushed(Some(arrow()), 2.0, Vec3::ZERO, End::Gone));
    let told = pushed(Some(arrow()), 2.0, Vec3::ZERO, End::Told);
    let (moves, unlike) = (apart(&none, &told), apart(&flies, &told));
    let (none_there, there) = (pushed(None, 0.0, shift, End::Stays), pushed(Some(arrow()), 2.0, shift, End::Told));
    let moves_over_a_shift = apart(&none_there, &there);
    let fast = apart(&none, &pushed(Some(arrow()), 40.0, Vec3::ZERO, End::Told));
    println!("m from where it were: gone {gone:.4}, told {moves:.4} ({unlike:.4} from one that flies on), over a shift {moves_over_a_shift:.4}, 40 m in a frame {fast:.4}");
    assert!(gone < 1e-5 && moves > 0.02 && unlike < 1e-4);
    assert!((moves_over_a_shift - moves).abs() < 0.2 * moves && fast > 0.02);
}

fn tell(app: &mut App, layers: Option<&RenderLayers>) {
    let at = |z: f32| [WorldPos::default().offset(Vec3::new(0.0, 0.0, z)); 2];
    let push = ClothPush { was: at(-3.0), now: at(-5.0), radius: 0.2, firmness: 1.0, layers: layers.cloned() };
    app.world_mut().resource_mut::<ClothPushes>().0.push(push);
}

/// Told ways last a frame: with a cloth near, with none, and with cloth switched off.
#[test]
fn the_list_is_empty_after_every_frame() {
    let (mut app, eye) = near_app();
    let one = flag(&mut app, 4.0);
    let empties = |app: &mut App| {
        for _ in 0..100 {
            tell(app, None);
        }
        app.update();
        app.world().resource::<ClothPushes>().0.is_empty()
    };
    app.update();
    assert!(weight(&app, one).is_some() && empties(&mut app));
    look_from(&mut app, eye, 60.0);
    for _ in 0..60 {
        app.update();
    }
    assert!(weight(&app, one).is_none() && empties(&mut app));
    tune(&mut app, "cloth.touch", "false");
    assert!(empties(&mut app));
    tune(&mut app, "cloth.enabled", "false");
    assert!(empties(&mut app));
}

/// A told way with layers pushes only cloth on one of them; without, every cloth.
#[test]
fn a_told_way_keeps_to_its_layers() {
    let after = |tells: Option<Option<RenderLayers>>| {
        let (mut app, _) = near_app();
        let one = flag(&mut app, 4.0);
        app.world_mut().resource_mut::<sf_wind_bevy::WindField>().state.wind.velocity = Vec2::new(12.0, 0.0);
        for _ in 0..60 {
            app.update();
        }
        if let Some(layers) = tells {
            tell(&mut app, layers.as_ref());
        }
        app.update();
        app.world().resource::<NearCloths>().of(one).unwrap().0.positions().to_vec()
    };
    let none = after(None);
    let [all, own, other] = [None, Some(RenderLayers::layer(0)), Some(RenderLayers::layer(3))].map(|layers| apart(&none, &after(Some(layers))));
    assert!(all > 0.05 && own > 0.05 && other < 1e-6, "{all} {own} {other}");
}

/// However it is pushed, it stays in its bounds.
#[test]
fn the_bounds_hold_the_swung_cloth() {
    let (mut app, _) = near_app();
    let one = flag(&mut app, 4.0);
    let body = app.world_mut().spawn((ClothPusher::ball(0.4), Transform::from_xyz(0.7, 0.0, -4.0))).id();
    for i in 0..80u8 {
        app.world_mut().get_mut::<Transform>(body).unwrap().translation.x = 0.03 * f32::from(i);
        app.update();
        let Some((sim, _)) = app.world().resource::<NearCloths>().of(one) else { continue };
        let aabb = drawn(&app, one).unwrap().3;
        for p in sim.positions() {
            let off = (*p - Vec3::from(aabb.center)).abs();
            assert!(off.cmple(aabb.half_extents.into()).all(), "{p} outside {aabb:?}");
        }
    }
}
