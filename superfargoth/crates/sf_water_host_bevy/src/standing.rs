//! What stands in a level's water (water-river-flow.md RF-4, foam against things): every fixed solid object of the level file,
//! handed to the level's water as the solids it foams against (`sf_water::solids`). A post is one more line under `objects`.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{DVec2, DVec3};
use sf_level::Level;
use sf_tunables_bevy::Tunables;
use sf_water::solids::{SOLID_GAP_M, Solid, SolidTile, SolidTiles};
use sf_world::WorldspaceId;

use crate::Water;
use crate::level::LandBed;

#[derive(Resource)]
struct Standing(Arc<Level>, WorldspaceId);

/// Adds the hand-over of the level's solids, and of its land as the bed, to its water; nothing for a dry level.
pub fn add(app: &mut App, level: &Arc<Level>, worldspace: &WorldspaceId) {
    if level.water.is_some() || level.sea.is_some() || level.land.as_ref().is_some_and(|l| l.water.is_some()) {
        app.insert_resource(Standing(level.clone(), worldspace.clone())).add_systems(Update, hand_over);
    }
}

/// Once the level's water is there, and again should it come anew.
fn hand_over(standing: Res<Standing>, water: Option<ResMut<Water>>, tunables: Option<Res<Tunables>>) {
    let Some(mut water) = water else { return };
    if water.world.get(&standing.1).is_none_or(|w| w.solids().is_some()) {
        return;
    }
    let gap = tunables.and_then(|t| t.id_of(&SOLID_GAP_M).ok().map(|id| t.read(id))).unwrap_or(SOLID_GAP_M.default_value());
    if let Some(ws) = water.world.get_mut(&standing.1) {
        ws.set_solids(Some(Arc::new(solids(&standing.0, gap))));
        if standing.0.land.is_some() {
            ws.set_bed(Some(Arc::new(LandBed(standing.0.clone()))));
        }
    }
}

/// The fixed solid objects of `level` as columns over its ground (without a `land`: over the lowest of them). A square's columns are
/// worked out when the water first asks for them: a sea bed of 4 km has a billion of them, and the water looks at the few squares round the eye.
#[must_use]
pub fn solids(level: &Level, gap: f64) -> SolidTiles {
    let solids: Vec<Solid> = level.objects.iter().filter(|o| o.collide && o.dynamic.is_none()).map(solid).collect();
    let lowest = solids.iter().flat_map(|s| &s.vertices).map(|v| v.y).fold(f64::INFINITY, f64::min);
    let mut on: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, s) in solids.iter().enumerate() {
        let flat = || s.vertices.iter().map(|v| DVec2::new(v.x, v.z));
        let (low, high) = (flat().fold(DVec2::INFINITY, DVec2::min), flat().fold(DVec2::NEG_INFINITY, DVec2::max));
        let (low, high) = (SolidTile::containing(low), SolidTile::containing(high));
        for at in (low.1..=high.1).flat_map(|z| (low.0..=high.0).map(move |x| (x, z))) {
            on.entry(at).or_default().push(i);
        }
    }
    let level = level.clone();
    SolidTiles::new(Arc::new(move |at| {
        let here: Vec<Solid> = on.get(&at)?.iter().map(|&i| solids[i].clone()).collect();
        let ground = |p: DVec2| level.land.as_ref().map_or(Some(lowest), |l| l.ground(p));
        Some(SolidTile::new(at, &here, &ground, gap))
    }))
}

fn solid(o: &sf_level::Object) -> Solid {
    let mesh = o.mesh();
    let turn = o.rotation().as_dquat();
    Solid { vertices: mesh.positions.iter().map(|p| o.at.as_dvec3() + turn * DVec3::from(p.map(f64::from))).collect(), triangles: mesh.triangles() }
}

#[cfg(test)]
mod tests {
    use sf_water::window::Window;

    use super::*;

    /// Worked out whole, this bed is a billion columns: the level `open-sea` stood still for minutes (BG-585).
    #[test]
    fn a_wide_sea_bed_costs_only_the_squares_the_water_looks_at() {
        let level = Level::parse(
            "(name: \"wide\", cameras: [(name: \"c\", eye: (0, 3, 0), target: (-9, 0, 0))], sea: (level: 0, wind: 12, toward: (1, 0), cell: 1.0), objects: [
                (name: \"bed\", shape: Ground(size: (4000, 4000)), at: (0, -80, 0)),
                (name: \"post\", shape: Box(size: (0.5, 82, 0.5)), at: (10.25, -80, 10.25)),
            ])",
        )
        .expect("the level reads");
        let solids = solids(&level, SOLID_GAP_M.default_value());
        let edges = |p: DVec2| solids.edges(&Window::around(p, 0.5, 64), &|_| Some((0.0, true)));
        assert!(edges(DVec2::splat(10.25)).iter().any(|e| *e > 0.0), "the post goes through the waterline");
        assert!(edges(DVec2::splat(500.0)).iter().all(|e| *e == 0.0), "the bed is far under it");
    }
}
