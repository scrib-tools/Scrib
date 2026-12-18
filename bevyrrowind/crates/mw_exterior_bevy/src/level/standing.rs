//! What stands in a level's water (water-river-flow.md RF-4, foam against things): every fixed solid object of the level file,
//! handed to the level's water as the solids it foams against (`sf_water::solids`). A post is one more line under `objects`.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::math::{DVec2, DVec3};
use bevy::prelude::*;
use mw_environment_bevy::water::Water;
use sf_coords::WorldPos;
use sf_level::Level;
use sf_tunables_bevy::Tunables;
use sf_water::BedHeights;
use sf_water::solids::{SOLID_GAP_M, Solid, SolidTile, SolidTiles};
use sf_world::WorldspaceId;

#[derive(Resource)]
struct Standing(Arc<Level>, WorldspaceId);

/// Adds the hand-over for a level with water; nothing for a dry one.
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

/// The level's land as the bed of its water.
pub(crate) struct LandBed(pub(crate) Arc<Level>);

impl BedHeights for LandBed {
    #[allow(clippy::cast_possible_truncation)]
    fn bed_height(&self, at: WorldPos) -> Option<f32> {
        let p = at.to_f64();
        Some(self.0.land.as_ref()?.ground(DVec2::new(p.x, p.z))? as f32)
    }
}

/// The fixed solid objects of `level` as columns over its ground (without a `land`: over the lowest of them).
#[must_use]
pub fn solids(level: &Level, gap: f64) -> SolidTiles {
    let solids: Vec<Solid> = level.objects.iter().filter(|o| o.collide && o.dynamic.is_none()).map(solid).collect();
    let lowest = solids.iter().flat_map(|s| &s.vertices).map(|v| v.y).fold(f64::INFINITY, f64::min);
    let ground = |p: DVec2| level.land.as_ref().map_or(Some(lowest), |l| l.ground(p));
    let mut on: HashMap<(i32, i32), Vec<Solid>> = HashMap::new();
    for s in solids {
        let flat = || s.vertices.iter().map(|v| DVec2::new(v.x, v.z));
        let (low, high) = (flat().fold(DVec2::INFINITY, DVec2::min), flat().fold(DVec2::NEG_INFINITY, DVec2::max));
        let (low, high) = (SolidTile::containing(low), SolidTile::containing(high));
        for at in (low.1..=high.1).flat_map(|z| (low.0..=high.0).map(move |x| (x, z))) {
            on.entry(at).or_default().push(s.clone());
        }
    }
    let tiles: HashMap<(i32, i32), SolidTile> = on.into_iter().map(|(at, s)| (at, SolidTile::new(at, &s, &ground, gap))).collect();
    SolidTiles::new(Arc::new(move |at| tiles.get(&at).cloned()))
}

fn solid(o: &sf_level::Object) -> Solid {
    let mesh = o.mesh();
    let turn = o.rotation().as_dquat();
    Solid { vertices: mesh.positions.iter().map(|p| o.at.as_dvec3() + turn * DVec3::from(p.map(f64::from))).collect(), triangles: mesh.triangles() }
}
