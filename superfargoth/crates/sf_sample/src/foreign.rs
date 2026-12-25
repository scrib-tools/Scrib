//! A level that was written for another game: it asks for things the sample does not have. Each is named once in the log and
//! left out, so the rest of the level can be played.

use std::collections::BTreeSet;

use sf_interaction_bevy::sf_interaction::data::DefData;
use sf_level::{Land, LandDraw, Level};
use sf_records::{RecordDb, RecordId};

use crate::items::Item;
use crate::{Container, Creature, Person};

/// The parts of `level` that nothing in the sample reads, by the format's own words.
fn unread(level: &Level) -> Vec<&'static str> {
    // Each field by its name: a new one does not compile until it is said here whether the sample has it.
    let Level {
        name: _,
        description: _,
        cameras: _,
        spawns,
        objects,
        actors,
        placed,
        law,
        repeat: _,
        player_held,
        player_items,
        player_worn,
        player_equipped,
        player_known,
        player_view,
        lights,
        effects,
        standing,
        heat,
        humans,
        body_parts,
        cloths,
        wind,
        shelters,
        movers,
        interior,
        hour: _,
        weather,
        climates,
        cover,
        prints,
        water: _,
        volumes: _,
        dry: _,
        ships: _,
        sea: _,
        shore: _,
        surface_weather,
        land,
        land_draw: _,
    } = level;
    let land = |has: fn(&Land) -> bool| land.as_ref().is_some_and(has);
    [
        ("actors", !actors.is_empty()),
        ("spawns: carries", spawns.iter().any(|s| !s.carries.is_empty())),
        ("objects: held", objects.iter().any(|o| o.held.is_some())),
        ("placed: kept", placed.iter().any(|p| p.kept.is_some())),
        ("law", law.is_some()),
        ("player_held", !player_held.is_empty()),
        ("player_view", player_view.is_some()),
        ("player_items", !player_items.is_empty()),
        ("player_worn", !player_worn.is_empty()),
        ("player_equipped", !player_equipped.is_empty()),
        ("player_known", !player_known.is_empty()),
        ("lights", lights.is_some()),
        ("effects", effects.is_some()),
        ("standing", !standing.is_empty()),
        ("heat", !heat.is_empty()),
        ("humans", !humans.is_empty()),
        ("body_parts", !body_parts.is_empty()),
        ("cloths", !cloths.is_empty()),
        ("wind", wind.is_some()),
        ("shelters", !shelters.is_empty()),
        ("movers", !movers.is_empty()),
        ("interior", interior.is_some()),
        ("weather", weather.is_some()),
        ("climates", climates.is_some()),
        ("cover", cover.is_some()),
        ("prints", !prints.is_empty()),
        ("surface_weather", *surface_weather),
        ("land: water", land(|l| l.water.is_some())),
        ("land: scatter", land(|l| l.scatter.is_some())),
        ("land: ground_layer, rock_layer, layer", land(|l| l.layer_names().next().is_some())),
    ]
    .into_iter()
    .filter_map(|(what, there)| there.then_some(what))
    .collect()
}

/// Takes out of `level` what the sample cannot do, and says what that was, a line each. `named`: it is one of the mods' own
/// levels, where a record that is not there is a mistake (`items::check` says so), not another game's.
pub(crate) fn leave_out(level: &mut Level, records: &RecordDb, named: bool) -> Vec<String> {
    let mut lines: Vec<_> = unread(level).into_iter().map(|what| format!("level {}: `{what}`: the sample has no such thing, left out", level.name)).collect();
    if level.land_draw == LandDraw::Terrain {
        level.land_draw = LandDraw::Mesh;
        lines.push(format!("level {}: `land_draw: Terrain`: the sample has no terrain, the land is one plain mesh", level.name));
    }
    if named {
        return lines;
    }
    let mut unknown = BTreeSet::new();
    level.placed.retain(|p| {
        let id = RecordId::new(&p.id);
        let known = records.get::<Item>(&id).is_some() || records.get::<Person>(&id).is_some() || records.get::<Creature>(&id).is_some() || records.get::<Container>(&id).is_some();
        if !known {
            unknown.insert(format!("level {}: no item, container, person or creature `{}`, left out", level.name, p.id));
        }
        known
    });
    for object in &mut level.objects {
        if let Some(kind) = object.interact.take_if(|kind| records.get::<DefData>(&RecordId::new(kind.as_str())).is_none()) {
            unknown.insert(format!("level {}: `interact` names no kind of usable object: `{kind}`, left out", level.name));
        }
    }
    lines.extend(unknown);
    lines
}
