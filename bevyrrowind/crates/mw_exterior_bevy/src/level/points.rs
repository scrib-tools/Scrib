//! A level object's interaction hook (`sf_level::Object::interact`, P11): an object that names a data def
//! (`sf.interact.def`, e.g. the base mod's `mw/lean_wall` wall lean spot) puts that def's slots in the interaction
//! index at the object's footprint frame (its `at`, turned by its `yaw`), as a cell load indexes furniture. This is
//! how a level places an authored spot that no record binds (`docs/specs/test-levels.md` "Pose lab"): the walker
//! host's `UseNear` finds it like any slot. The def is looked up as the data layers resolve a record whose id is the
//! def's own (`InteractionData::resolve`), and indexed again after every data rebuild (a dev build's live reload).
//!
//! Not focusable by the player: the player's focus is a ray on a placement's body, and a hook object has none.

use std::sync::Arc;

use bevy::prelude::*;
use sf_interaction_bevy::sf_interaction::data::ObjectFacts;
use sf_interaction_bevy::sf_interaction::{Frame, TagId};
use sf_interaction_bevy::{IndexChange, InteractionData, Resolved};
use sf_level::Level;
use sf_records::RecordId;
use sf_world::PlacementId;

/// One hook object: its placement id in the index, its frame and the def it names.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub placement: PlacementId,
    pub object: Frame,
    pub def: RecordId,
}

/// The level's hook objects and the data generation they were last indexed at.
#[derive(Resource, Debug, Default)]
pub struct LevelPoints {
    pub points: Vec<Point>,
    indexed: Option<u64>,
    owner: Option<Entity>,
}

/// The hook objects of `level`, in order.
#[must_use]
pub fn points(level: &Level) -> Vec<Point> {
    level
        .objects
        .iter()
        .enumerate()
        .filter_map(|(i, o)| {
            let def = o.interact.as_deref()?;
            let placement = PlacementId::from_key("level", format!("{}/interact/{i}", level.name).as_bytes());
            Some(Point { placement, object: Frame { translation: o.at, rotation: o.rotation() }, def: RecordId::new(def) })
        })
        .collect()
}

/// Adds the hook for `level` (nothing when no object names a def).
pub fn add(app: &mut App, level: &Level) {
    let points = points(level);
    if points.is_empty() {
        return;
    }
    app.add_message::<IndexChange>().insert_resource(LevelPoints { points, ..LevelPoints::default() }).add_systems(Update, index);
}

/// Indexes every hook object once the data layers are built, and again after each rebuild that changed them.
pub fn index(world: &mut World) {
    let Some(generation) = world.get_resource::<InteractionData>().map(InteractionData::generation) else { return };
    if world.resource::<LevelPoints>().indexed == Some(generation) {
        return;
    }
    let owner = match world.resource::<LevelPoints>().owner {
        Some(e) => e,
        None => world.spawn(Name::new("level interaction points")).id(),
    };
    let points = world.resource::<LevelPoints>().points.clone();
    for p in &points {
        let facts = ObjectFacts { record: p.def.clone(), model: None, class: TagId::of("level") };
        let resolved = world.resource_mut::<InteractionData>().resolve(&facts, None);
        let Resolved::Data(def) = resolved else {
            warn!("level interaction point {}: no data def {} (not loaded, or it removes every use)", p.placement.0, p.def);
            continue;
        };
        world.write_message(IndexChange::Insert {
            placement: p.placement,
            def: Arc::new(def.def.clone()),
            object: p.object,
            owner,
            disabled: std::iter::empty().collect(),
        });
        info!("level interaction point {}: {} indexed ({} slots)", p.placement.0, p.def, def.def.slots.len());
    }
    let mut lp = world.resource_mut::<LevelPoints>();
    lp.indexed = Some(generation);
    lp.owner = Some(owner);
}
