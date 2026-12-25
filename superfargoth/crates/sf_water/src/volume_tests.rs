use std::f32::consts::PI;
use std::sync::Arc;

use glam::{DVec3, Quat, Vec3};
use sf_coords::WorldPos;

use crate::*;

fn body(id: &str, priority: i32) -> WaterBody {
    WaterBody {
        id: RecordId::new(id),
        worldspace: WorldspaceId::new("vale"),
        kind: WaterKind::Pool,
        shape: WaterShape::Bounds,
        level: 0.0,
        priority,
        optics: None,
        waves: WaveTerms::FLAT,
        flow: None,
    }
}

fn sea() -> WorldspaceWater {
    let mut b = body("sea", 0);
    b.shape = WaterShape::Infinite;
    WorldspaceWater::new(vec![b])
}

fn cuboid(half: Vec3, placement: Placement) -> Volume {
    Volume::new(Arc::new(VolumeShape::cuboid(half)), placement)
}

fn at(x: f64, y: f64, z: f64) -> WorldPos {
    WorldPos::from_f64(DVec3::new(x, y, z))
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-3, "{a} is not {b}");
}

/// A flat sheet of two triangles, 10 m by 4 m, that falls 2 m along X.
fn slope() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let p = vec![Vec3::new(-5.0, 1.0, -2.0), Vec3::new(5.0, -1.0, -2.0), Vec3::new(5.0, -1.0, 2.0), Vec3::new(-5.0, 1.0, 2.0)];
    (p, vec![[0, 1, 2], [0, 2, 3]])
}

#[test]
fn a_tilted_box_holds_what_is_in_it() {
    let turn = Quat::from_rotation_z(PI / 6.0);
    let from = DVec3::new(4000.0, 30.0, -2500.0);
    let v = cuboid(Vec3::new(4.0, 1.0, 2.0), Placement { rotation: turn, ..Placement::at(from) });
    // Against the box's own axes, over a grid that is not on its corners.
    for i in 0..2000 {
        let k = f64::from(i);
        let p = DVec3::new((k * 0.137) % 10.0 - 5.0, (k * 0.311) % 7.0 - 3.5, (k * 0.071) % 6.0 - 3.0);
        let own = (turn.inverse() * p.as_vec3()).abs() - Vec3::new(4.0, 1.0, 2.0);
        if own.max_element().abs() < 0.05 {
            continue;
        }
        assert_eq!(v.holds(from + p), own.max_element() < 0.0, "at {p}");
    }
}

#[test]
fn a_line_through_an_edge_or_a_corner_counts_once() {
    let v = cuboid(Vec3::ONE, Placement::at(DVec3::ZERO));
    // Through the diagonals of top and bottom, and through every place on a fine grid with the corners in it.
    for i in -8..=8 {
        for j in -8..=8 {
            let (x, z) = (f64::from(i) / 8.0, f64::from(j) / 8.0);
            if i < 8 && j < 8 && i > -8 && j > -8 {
                assert!(v.holds(DVec3::new(x, 0.0, z)), "{x} {z}");
            }
            assert!(!v.holds(DVec3::new(x, 1.5, z)) && !v.holds(DVec3::new(x, -1.5, z)), "{x} {z}");
        }
    }
}

#[test]
fn a_sloped_sheet_is_closed_by_its_depth() {
    let (p, t) = slope();
    let v = Volume::new(Arc::new(VolumeShape::sheet(&p, &t, 2.0).expect("a sheet")), Placement::at(DVec3::Y * 10.0));
    let c = v.column(DVec3::new(2.5, 9.0, 0.3), 0.0).expect("in the channel");
    near(c.surface, 9.5);
    near(c.floor, 7.5);
    assert!(c.normal.x > 0.1 && c.normal.y > 0.9, "it leans down the slope: {}", c.normal);
    assert!(v.column(DVec3::new(2.5, 7.0, 0.3), 5.0).is_none(), "under its floor");
    assert!(v.column(DVec3::new(2.5, 9.0, 2.3), 5.0).is_none(), "beside it");
}

#[test]
fn an_open_mesh_is_refused_with_a_reason() {
    let (p, t) = slope();
    assert_eq!(VolumeShape::closed(&p, &t), Err(VolumeError::Open { edges: 4 }));
    let cube = VolumeShape::cuboid(Vec3::ONE);
    assert_eq!(VolumeShape::sheet(cube.points(), cube.triangles(), 1.0), Err(VolumeError::NoSheet));
    assert_eq!(VolumeShape::sheet(&p, &t, 0.0), Err(VolumeError::NoSheet));
    assert_eq!(VolumeShape::closed(&p, &[[0, 1, 9]]), Err(VolumeError::MissingPoint(9)));
    assert_eq!(VolumeShape::closed(&p, &[[0, 1, 1]]), Err(VolumeError::Empty));
    assert_eq!(VolumeShape::closed(&[Vec3::NAN], &[]), Err(VolumeError::NotFinite));
}

#[test]
fn corners_that_a_file_keeps_apart_are_one() {
    // Every triangle with corners of its own, a hair apart.
    let cube = VolumeShape::cuboid(Vec3::ONE);
    let points: Vec<Vec3> = cube.triangles().iter().flatten().enumerate().map(|(i, c)| cube.points()[*c as usize] + Vec3::splat(if i % 2 == 0 { 2e-4 } else { -2e-4 })).collect();
    let triangles: Vec<[u32; 3]> = (0..12).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect();
    let shape = VolumeShape::closed(&points, &triangles).expect("closed");
    assert_eq!(shape.points().len(), 8);
}

#[test]
fn a_raised_pool_is_over_the_sea_and_the_sea_under_it() {
    let mut w = sea();
    w.add_volume(body("deck pool", 0), cuboid(Vec3::new(3.0, 1.0, 3.0), Placement::at(DVec3::Y * 21.0)), Vec3::ZERO);
    let s = w.sample(at(1.0, 21.0, 1.0)).expect("in the pool");
    assert_eq!(s.body, RecordId::new("deck pool"));
    near(s.height, 22.0);
    near(f64::from(s.depth), 2.0);
    assert_eq!(w.sample(at(1.0, 23.5, 1.0)).expect("just above").body, RecordId::new("deck pool"));
    // Out of reach, under the pool and beside it: the sea far below.
    for p in [at(1.0, 24.5, 1.0), at(1.0, 19.0, 1.0), at(9.0, 21.0, 1.0)] {
        assert_eq!(w.sample(p).expect("the sea").body, RecordId::new("sea"));
    }
    w.set_volume_reach(5.0);
    assert_eq!(w.sample(at(1.0, 24.5, 1.0)).expect("reach is live").body, RecordId::new("deck pool"));
    assert_eq!(w.body(&RecordId::new("deck pool")).expect("its record").kind, WaterKind::Pool);
}

#[test]
fn the_highest_surface_wins_or_the_higher_priority() {
    let mut w = sea();
    let volume = |top: f64| cuboid(Vec3::splat(2.0), Placement::at(DVec3::Y * (top - 2.0)));
    w.add_volume(body("a", 0), volume(12.0), Vec3::ZERO);
    w.add_volume(body("b", 0), volume(13.0), Vec3::ZERO);
    assert_eq!(w.sample(at(0.0, 11.0, 0.0)).expect("both").body, RecordId::new("b"));
    // A brine pocket under the sea: the sea's surface is higher, only a priority lets the pocket answer.
    w.add_volume(body("pocket", 0), volume(-10.0), Vec3::ZERO);
    assert_eq!(w.sample(at(0.0, -11.0, 0.0)).expect("sea").body, RecordId::new("sea"));
    w.add_volume(body("pocket", 1), volume(-10.0), Vec3::ZERO);
    assert_eq!(w.sample(at(0.0, -11.0, 0.0)).expect("pocket").body, RecordId::new("pocket"));
}

#[test]
fn a_dry_space_beats_the_sea_and_a_volume() {
    let mut w = sea();
    w.add_volume(body("pool", 5), cuboid(Vec3::splat(4.0), Placement::at(DVec3::Y * -3.0)), Vec3::ZERO);
    let hold = RecordId::new("hold");
    let mut dry = DryVolumes::default();
    dry.put(hold.clone(), cuboid(Vec3::new(2.0, 1.0, 1.0), Placement::at(DVec3::Y * -2.0)));
    w.set_dry_spaces(Some(Arc::new(dry.clone())));
    assert!(w.sample(at(0.0, -2.0, 0.0)).is_none());
    // Standing on its floor is in it too.
    assert!(w.sample(at(0.3, -3.01, 0.2)).is_none());
    assert_eq!(w.sample(at(0.0, -3.5, 0.0)).expect("under it").body, RecordId::new("pool"));
    assert!(dry.place(&hold, Placement::at(DVec3::new(50.0, -2.0, 0.0))));
    w.set_dry_spaces(Some(Arc::new(dry)));
    assert!(w.sample(at(0.0, -2.0, 0.0)).is_some() && w.sample(at(50.0, -2.0, 0.0)).is_none());
}

#[test]
fn a_volume_goes_with_the_thing_it_belongs_to() {
    let mut w = sea();
    let id = RecordId::new("tub");
    w.add_volume(body("tub", 0), cuboid(Vec3::ONE, Placement::at(DVec3::Y * 5.0)), Vec3::X);
    let turned = Placement { rotation: Quat::from_rotation_y(PI / 2.0), ..Placement::at(DVec3::new(100.0, 8.0, 0.0)) };
    assert!(w.place_volume(&id, turned));
    assert_eq!(w.sample(at(0.0, 5.0, 0.0)).expect("the sea").body, RecordId::new("sea"));
    let s = w.sample(at(100.0, 8.0, 0.0)).expect("moved");
    near(s.height, 9.0);
    assert!(s.velocity.distance(Vec3::NEG_Z) < 1e-5, "its current turns with it: {}", s.velocity);
    assert!(w.remove_volume(&id) && !w.remove_volume(&id));
    assert_eq!(w.sample(at(100.0, 8.0, 0.0)).expect("the sea").body, RecordId::new("sea"));
}

#[test]
fn somebody_in_a_channel_on_a_hill_is_in_water() {
    let (p, t) = slope();
    let mut world = WaterWorld::new();
    let ws = WorldspaceId::new("vale");
    let mut w = sea();
    w.add_volume(body("channel", 0), Volume::new(Arc::new(VolumeShape::sheet(&p, &t, 3.0).expect("a sheet")), Placement::at(DVec3::Y * 30.0)), Vec3::X * 2.0);
    world.insert(ws.clone(), w);
    let person = |feet: f64| Capsule { a: at(0.0, feet + 0.3, 0.0), b: at(0.0, feet + 1.5, 0.0), radius: 0.3 };
    let i = world.immersion(&ws, person(27.0));
    assert!((i.fraction - 1.0).abs() < 1e-3 && (i.depth - 3.0).abs() < 1e-3, "{i:?}");
    assert!(world.immersion(&ws, person(30.5)).depth < 0.0, "above it");
}
