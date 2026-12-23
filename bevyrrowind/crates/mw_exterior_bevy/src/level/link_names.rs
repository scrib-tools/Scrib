//! The names a link record gives a level's own objects (`sf.interact.link`, `IN34`): `level:<level>/<object name>`,
//! for an object that names a def (`interact`) and for a named `placed` record.

use bevy::prelude::*;
use sf_interaction_bevy::LinkNames;
use sf_level::Level;
use sf_world::PlacementId;

/// Every linkable name of `level`.
pub(crate) fn names(level: &Level) -> impl Iterator<Item = (String, PlacementId)> {
    let objects = sf_level_bevy::points::points(level).into_iter().filter_map(|p| Some((level.objects.get(p.index)?.name.as_ref()?, p.placement)));
    let placed = level.placed.iter().enumerate().filter_map(|(i, p)| Some((p.name.as_ref()?, super::actors::placed_id(&level.name, i))));
    objects.chain(placed).map(|(name, id)| (format!("level:{}/{name}", level.name), id))
}

/// Adds the names of `level` to those the game knows.
pub(crate) fn add(app: &mut App, level: &Level) {
    app.world_mut().get_resource_or_init::<LinkNames>().0.extend(names(level));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_objects_and_named_placed_records_have_a_name() {
        let level = Level::parse(
            r#"(name: "mill", cameras: [(name: "all", eye: (5.0, 5.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [
                (name: "floor", shape: Ground(size: (9.0, 9.0))),
                (name: "crank", shape: Box(size: (1.0, 1.0, 1.0)), interact: Some("made/crank")),
                (shape: Box(size: (1.0, 1.0, 1.0)), interact: Some("made/crank")),
            ], placed: [(id: "made_barrel", at: (1.0, 0.0, 0.0)), (name: Some("hatch"), id: "made_door", at: (2.0, 0.0, 0.0))])"#,
        )
        .expect("the level parses");
        let mut app = App::new();
        app.world_mut().get_resource_or_init::<LinkNames>().0.insert("ref:made.esm#1".into(), PlacementId(1));
        add(&mut app, &level);
        let found = &app.world().resource::<LinkNames>().0;
        assert_eq!(found.len(), 3);
        assert_eq!(found.get("level:mill/crank"), Some(&sf_level_bevy::points::points(&level)[0].placement));
        assert_eq!(found.get("level:mill/hatch"), Some(&super::super::actors::placed_id("mill", 1)));
    }
}
