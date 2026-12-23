//! The vendored `bevy_camera` keeps the visibility ranges in a dense table (`superfargoth/vendor/README.md`, "dense
//! range table"): every answer must be the one the distance gives, over frames in which entities come, go and reuse
//! an index.

use bevy::prelude::*;
use bevy_camera::visibility::{VisibilityRange, VisibleEntityRanges, check_visibility_ranges};

fn at(n: u32) -> GlobalTransform {
    let x = f32::from(u16::try_from(n.wrapping_mul(7919) % 997).expect("under 997"));
    GlobalTransform::from_xyz(x, 0.0, 0.0)
}

fn camera(x: f32, is_active: bool) -> impl Bundle {
    (Camera { is_active, ..default() }, GlobalTransform::from_xyz(x, 0.0, 0.0))
}

#[test]
fn every_entity_is_in_range_exactly_where_its_distance_says() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).init_resource::<VisibleEntityRanges>().add_systems(Update, check_visibility_ranges);
    // Inactive cameras take none of the 32 view slots.
    for _ in 0..40 {
        app.world_mut().spawn(camera(0.0, false));
    }
    let views = [0.0, 300.0, 900.0].map(|x| (app.world_mut().spawn(camera(x, true)).id(), x));
    let mut things: Vec<Entity> = Vec::new();
    let mut gone: Vec<Entity> = Vec::new();
    let mut next = 0;
    let (mut seen, mut unseen) = (0, 0);
    for frame in 0..12 {
        for thing in things.iter().copied().skip(frame % 3).step_by(3).collect::<Vec<_>>() {
            app.world_mut().despawn(thing);
            gone.push(thing);
        }
        things.retain(|t| !gone.contains(t));
        for _ in 0..200 {
            let range = VisibilityRange::abrupt(50.0, if next % 2 == 0 { 200.0 } else { 700.0 });
            things.push(app.world_mut().spawn((at(next), range)).id());
            next += 1;
        }
        app.update();
        let world = app.world();
        let table = world.resource::<VisibleEntityRanges>();
        for thing in &things {
            let (pos, range) = (world.get::<GlobalTransform>(*thing), world.get::<VisibilityRange>(*thing));
            let (pos, range) = (pos.expect("alive").translation().x, range.expect("alive"));
            for (view, x) in views {
                let want = range.is_visible_at_all((pos - x).abs());
                assert_eq!(table.entity_is_in_range_of_view(*thing, view), want, "frame {frame}, {thing} seen from {x}");
                if want { seen += 1 } else { unseen += 1 }
            }
        }
        for thing in &gone {
            assert!(views.iter().all(|(v, _)| !table.entity_is_in_range_of_view(*thing, *v)), "{thing} is despawned");
        }
    }
    assert!(seen > 500 && unseen > 500, "the test must see both answers: {seen}, {unseen}");
    let reused = things.iter().any(|t| gone.iter().any(|g| g.index() == t.index()));
    assert!(reused, "no index was reused: the test proves less than it says");
}
