//! For this crate's tests: a made-up lake as the host's water, and made-up effects on a made-up sheet.

use bevy_ecs::prelude::*;
use glam::DVec2;
use sf_effects_bevy::sf_effects::{Archetype, EffectDef, EffectKey, EffectTable, StatTarget};
use sf_records::RecordId;
use sf_water::{WaterBody, WaterKind, WaterQuery, WaterShape, WaterWorld, WaveTerms, WorldspaceWater};
use sf_world::WorldspaceId;

use crate::{SwimEffects, SwimWater};

/// The host's water.
#[derive(Resource)]
pub(crate) struct Water(pub WaterWorld);

impl SwimWater for Water {
    fn query(&self) -> &dyn WaterQuery {
        &self.0
    }
}

pub(crate) fn island() -> WorldspaceId {
    WorldspaceId::new("island")
}

/// A cellar whose floor is under water everywhere, up to `level`.
pub(crate) fn cellar(level: f64) -> (WorldspaceId, Water) {
    let id = WorldspaceId::new("cellar");
    let body = WaterBody {
        id: RecordId::new("test_cellar"),
        worldspace: id.clone(),
        kind: WaterKind::Pool,
        shape: WaterShape::Bounds,
        level,
        priority: 0,
        optics: None,
        waves: WaveTerms::FLAT,
        flow: None,
    };
    let mut world = WaterWorld::new();
    world.insert(id.clone(), WorldspaceWater::new(vec![body]));
    (id, Water(world))
}

/// A flat lake at y 0, 100 m square around the origin, on the [`island`].
pub(crate) fn lake() -> Water {
    let c = |x: f64, z: f64| DVec2::new(x, z);
    let body = WaterBody {
        id: RecordId::new("test_lake"),
        worldspace: island(),
        kind: WaterKind::Lake,
        shape: WaterShape::Polygon { outline: vec![c(-50.0, -50.0), c(50.0, -50.0), c(50.0, 50.0), c(-50.0, 50.0)], holes: vec![] },
        level: 0.0,
        priority: 0,
        optics: None,
        waves: WaveTerms::FLAT,
        flow: None,
    };
    let mut world = WaterWorld::new();
    world.insert(island(), WorldspaceWater::new(vec![body]));
    Water(world)
}

pub(crate) fn fins() -> EffectKey {
    EffectKey::new("fins")
}

pub(crate) fn pond_skater() -> EffectKey {
    EffectKey::new("pond_skater")
}

/// Another effect, which does nothing for a swimmer.
pub(crate) fn warm_socks() -> EffectKey {
    EffectKey::new("warm_socks")
}

pub(crate) fn gills() -> EffectKey {
    EffectKey::new("gills")
}

/// The effects the swim and breath rules are told of.
pub(crate) fn keys() -> SwimEffects {
    SwimEffects { swims_faster: Some(fins()), walks_on_water: Some(pond_skater()), breathes_water: Some(gills()) }
}

/// The effects, each a magnitude on a stat of its own name.
pub(crate) fn effect_table() -> EffectTable {
    let def = |key: EffectKey| EffectDef::new(key.as_str(), Archetype::MagnitudeStat { stat: StatTarget::Fixed(key.as_str().into()) });
    EffectTable::new(vec![def(fins()), def(pond_skater()), def(warm_socks()), def(gills())]).expect("effects build")
}
