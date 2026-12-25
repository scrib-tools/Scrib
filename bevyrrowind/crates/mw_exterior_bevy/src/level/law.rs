//! A level's owners, locks, traps and law (`sf_level` `Kept`, `LevelLaw`) for Morrowind's crime host.

use bevy::prelude::*;
use mw_crime_bevy::given::{GivenLaw, GivenThing, give};
use sf_crime::PlaceView;
use sf_rpg::ActorKey;
use sf_level::Level;
use sf_world::{PlacementId, WorldspaceId};

use super::actors::{ActorSetup, placed_id};

/// The level's things that are somebody's or shut.
pub fn things(level: &Level, actors: &[ActorSetup]) -> Vec<(PlacementId, GivenThing)> {
    let whose = |spawn: &str| actors.iter().find(|a| a.def.spawn.eq_ignore_ascii_case(spawn)).map(|a| ActorKey(a.placement.0));
    let kept = level.placed.iter().enumerate().filter_map(|(i, p)| Some((i, p.kept.as_ref()?)));
    kept.map(|(i, k)| {
        let thing = GivenThing { owner: k.owner.as_deref().and_then(whose), lock: k.lock, key: k.key.clone(), trap: k.trap.clone() };
        (placed_id(&level.name, i), thing)
    })
    .collect()
}

/// Whose law holds in the level.
pub fn law(level: &Level, ws: &WorldspaceId) -> Option<GivenLaw> {
    let law = level.law.as_ref()?;
    let jail = level.spawn(&law.jail)?.at;
    Some(GivenLaw {
        worldspace: ws.clone(),
        authority: law.authority.clone(),
        jail: PlaceView { worldspace: Some(ws.clone()), pos: sf_coords::WorldPos::from_f64(jail.as_dvec3()) },
        evidence: law.evidence.as_deref().and_then(|n| level.placed_named(n)).map(|(i, _)| placed_id(&level.name, i)),
    })
}

/// Tells the crime host, which is added after the level, once the app starts.
pub fn add(app: &mut App, level: &Level, actors: &[ActorSetup], ws: &WorldspaceId) {
    let (things, law) = (things(level, actors), law(level, ws));
    if things.is_empty() && law.is_none() {
        return;
    }
    app.add_systems(PreStartup, move |world: &mut World| give(world, &things, law.as_ref()));
}
