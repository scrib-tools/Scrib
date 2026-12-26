//! How deep the game's water is over a point, for whoever looks for a place to stand (`mw_rpg_bevy::visitors::WaterOver`).

use bevy::prelude::World;
use mw_environment_bevy::water::Water;
use sf_coords::WorldPos;
use sf_water::WaterQuery;
use sf_world::WorldspaceId;

/// Metres of water over `at`; `None` where there is none, or `at` is over it.
pub fn water_over(world: &World, worldspace: &WorldspaceId, at: WorldPos) -> Option<f32> {
    let surface = world.get_resource::<Water>()?.world.sample(worldspace, at)?.height;
    #[expect(clippy::cast_possible_truncation, reason = "a depth in metres")]
    let deep = (surface - at.to_f64().y) as f32;
    (deep > 0.0).then_some(deep)
}

#[cfg(test)]
mod tests {
    use bevy::math::DVec3;

    use sf_water::{WaterSource, WaterWorld};
    use sf_world::Worldspace;

    use super::*;

    struct Plain;
    impl WaterSource for Plain {}

    #[test]
    fn a_floor_under_the_sea_is_as_deep_as_the_sea_over_it_and_one_above_it_is_dry() {
        let ws = WorldspaceId::new("moor");
        let mut world = World::new();
        let at = |y: f64| WorldPos::from_f64(DVec3::new(3.0, y, 4.0));
        assert_eq!(water_over(&world, &ws, at(-3.0)), None, "no water in this game");
        let pool = Worldspace { sea_level: Some(0.0), ..Worldspace::new("moor") };
        let mut water = WaterWorld::new();
        let _ = mw_environment_bevy::water::add_interiors(&mut water, &Plain, &[(ws.clone(), pool)].into_iter().collect(), &WorldspaceId::new("outside"));
        world.insert_resource(Water { world: water, time: 0.0 });
        let deep = water_over(&world, &ws, at(-3.0)).expect("under water");
        assert!((deep - 3.0).abs() < 1e-3, "{deep}");
        assert_eq!(water_over(&world, &ws, at(1.0)), None);
        assert_eq!(water_over(&world, &WorldspaceId::new("elsewhere"), at(-3.0)), None);
    }
}
