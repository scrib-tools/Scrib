//! A body falling past an edge that is still under a part of it slides off, a little each tick.

use super::*;

/// Left with the feet `past` the edge of a 4 m high block, standing still: the farthest it went
/// sideways in one tick beyond what it fell in it, the lowest any tick left the capsule in the block,
/// and where it ended.
fn slides_off(past: f32, edge_slide: bool) -> (f32, f32, Vec3) {
    let mut world = World::new();
    world.add_box(Vec3::new(-4.0, 0.0, -4.0), Vec3::new(0.0, 4.0, 4.0));
    let params = MoverParams { edge_slide, ..MoverParams::default() };
    let mut loco = Locomotion::new(p(past, 4.0, 0.0), 0.0);
    let (mut last, mut last_fall, mut jump, mut depth) = (xyz(loco.position), 0.0_f32, 0.0_f32, 0.0_f32);
    walk(&world, &mut loco, LocomotionIntent::IDLE, &params, 240, |l| {
        let at = xyz(l.position);
        let fall = (l.vertical_speed.abs() * DT).max(last_fall);
        jump = jump.max((at.x - last.x).abs() - fall);
        let above = at.y + params.step_up + params.radius - 4.0;
        depth = depth.max(params.radius - at.x.max(0.0).hypot(above.max(0.0)));
        (last, last_fall) = (at, l.vertical_speed.abs() * DT);
    });
    (jump, depth, xyz(loco.position))
}

#[test]
fn a_body_left_just_past_an_edge_slides_off_without_a_jump() {
    for past in [0.005, 0.01, 0.02, 0.03, 0.05, 0.08, 0.15, 0.25] {
        let (jump, depth, end) = slides_off(past, true);
        assert!(jump < 5e-3, "{past} m past the edge: {jump} m sideways beyond the fall's own step");
        assert!(depth < 0.01, "{past} m past the edge: {depth} m inside the block");
        assert!(end.y.abs() < 0.01 && end.x > MoverParams::default().radius - 0.01, "{past} m past the edge: ends at {end}");
    }
}

#[test]
fn switched_off_the_body_falls_into_the_block() {
    let depth = [0.02, 0.05, 0.15].map(|past| slides_off(past, false).1);
    assert!(depth.iter().all(|&d| d > 0.05), "{depth:?}");
}
