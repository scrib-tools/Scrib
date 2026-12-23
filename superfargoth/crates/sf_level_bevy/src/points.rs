//! A level object's interaction hook (`sf_level::Object::interact`): an object that names a data def
//! (`sf.interact.def`) puts that def's slots in the interaction index at the object's footprint frame (its `at`,
//! turned by its `yaw`), as a cell load indexes furniture. This is how a level places an authored spot that no
//! record binds. The def is looked up as the data layers resolve a record whose id is the def's own
//! (`InteractionData::resolve`), and indexed again after every data rebuild (a dev build's live reload).
//!
//! With the world gone the index is emptied by the host ([`sf_interaction_bevy::forget_world`]); [`leave`] keeps the points
//! out of it until the next world ([`enter`]), which gets them anew. A save
//! loaded in place unloads and indexes them again in one step ([`reload`]), so what it kept of them applies.
//!
//! A point has no body of its own: a host that finds the player's focus by a ray on bodies must tie the object's
//! collider to [`Point::placement`] itself (its body is the one it made for object [`Point::index`]), or the player cannot aim at it.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use log::{info, warn};
use sf_interaction_bevy::sf_interaction::data::ObjectFacts;
use sf_interaction_bevy::sf_interaction::{Frame, TagId};
use sf_interaction_bevy::{IndexChange, InteractionData, Resolved};
use sf_level::Level;
use sf_records::RecordId;
use sf_world::PlacementId;

/// One hook object: its placement id in the index, its frame and the def it names.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    /// Which of the level's objects.
    pub index: usize,
    pub placement: PlacementId,
    pub object: Frame,
    pub def: RecordId,
}

impl Point {
    /// What the data layers resolve its def by.
    #[must_use]
    pub fn facts(&self) -> ObjectFacts {
        ObjectFacts { record: self.def.clone(), model: None, class: TagId::of("level") }
    }
}

/// The level's hook objects and the data generation they were last indexed at.
#[derive(Resource, Debug, Default)]
pub struct LevelPoints {
    pub points: Vec<Point>,
    indexed: Option<u64>,
    /// No world stands: nothing is indexed until [`enter`].
    away: bool,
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
            Some(Point { index: i, placement, object: Frame { translation: o.at, rotation: o.rotation() }, def: RecordId::new(def) })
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
    let lp = world.resource::<LevelPoints>();
    if lp.away || lp.indexed == Some(generation) {
        return;
    }
    let owner = match world.resource::<LevelPoints>().owner {
        Some(e) => e,
        None => world.spawn(Name::new("level interaction points")).id(),
    };
    let points = world.resource::<LevelPoints>().points.clone();
    for p in &points {
        let resolved = world.resource_mut::<InteractionData>().resolve(&p.facts(), None);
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

/// The world is left and its index emptied: no point is indexed until [`enter`]. Nothing without hook objects.
pub fn leave(world: &mut World) {
    if let Some(mut lp) = world.get_resource_mut::<LevelPoints>() {
        lp.away = true;
        lp.indexed = None;
    }
}

/// A world stands again: the next [`index`] brings the points back.
pub fn enter(world: &mut World) {
    if let Some(mut lp) = world.get_resource_mut::<LevelPoints>() {
        lp.away = false;
    }
}

/// A save replaced the world's state while it stands: the points unload and are indexed again, in one tick's messages.
pub fn reload(world: &mut World) {
    let Some(mut lp) = world.get_resource_mut::<LevelPoints>() else { return };
    if lp.indexed.take().is_some() {
        let gone: Vec<_> = lp.points.iter().map(|p| IndexChange::unload(p.placement)).collect();
        world.write_message_batch(gone);
        index(world);
    }
}

#[cfg(test)]
mod tests {
    use sf_interaction_bevy::InteractionDataChanged;
    use sf_interaction_bevy::rebuild_interaction_data;
    use sf_interaction_bevy::sf_interaction::data::{DefData, VerbData, VerbEntry, Vocabulary, register_kinds};
    use sf_records::RecordDb;

    use super::*;

    const LEVEL: &str = r#"(name: "yard", description: "", spawns: [], cameras: [(name: "all", eye: (5.0, 5.0, 5.0), target: (0.0, 0.0, 0.0))], objects: [
        (name: "plain", shape: Box(size: (1.0, 1.0, 1.0)), at: (0.0, 0.0, 0.0)),
        (name: "bell", shape: Box(size: (1.0, 1.0, 1.0)), at: (3.0, 0.0, 1.0), interact: Some("test/bell")),
    ])"#;

    fn inserts(app: &mut App) -> Vec<IndexChange> {
        app.world_mut().resource_mut::<Messages<IndexChange>>().drain().collect()
    }

    #[test]
    fn a_hook_object_is_indexed_once_per_data_generation() {
        let level = Level::parse(LEVEL).expect("the level parses");
        let hooks = points(&level);
        assert_eq!(hooks.len(), 1, "only the object that names a def");
        assert_eq!((hooks[0].object.translation, hooks[0].def.as_str()), (level.objects[1].at, "test/bell"));

        let mut app = App::new();
        app.add_message::<InteractionDataChanged>();
        add(&mut app, &level);
        app.update();
        assert!(inserts(&mut app).is_empty(), "nothing before the data");

        let mut db = RecordDb::new();
        register_kinds(&mut db).expect("kinds");
        let src = db.add_source("test", &[]);
        db.define(src, RecordId::new("ring"), VerbData { label: "Ring".into(), ..VerbData::default() }).expect("verb");
        let def = DefData { verbs: [("ring".to_owned(), Some(VerbEntry::default()))].into(), ..DefData::default() };
        db.define(src, RecordId::new("test/bell"), def).expect("def");
        rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
        app.update();
        let found = inserts(&mut app);
        let [IndexChange::Insert { placement, def, object, .. }] = found.as_slice() else { panic!("{found:?}") };
        assert_eq!((*placement, object.translation), (hooks[0].placement, level.objects[1].at));
        assert_eq!(def.verbs[0].verb, TagId::of("ring"));
        app.update();
        assert!(inserts(&mut app).is_empty(), "once per generation");

        let bell = hooks[0].placement;
        leave(app.world_mut());
        app.update();
        assert!(inserts(&mut app).is_empty(), "the host emptied the index; none while no world stands");
        enter(app.world_mut());
        app.update();
        let found = inserts(&mut app);
        assert!(matches!(found.as_slice(), [IndexChange::Insert { placement, .. }] if *placement == bell), "{found:?}");
        reload(app.world_mut());
        app.update();
        let found = inserts(&mut app);
        assert!(matches!(found.as_slice(), [IndexChange::Remove { .. }, IndexChange::Insert { .. }]), "{found:?}");
    }
}
