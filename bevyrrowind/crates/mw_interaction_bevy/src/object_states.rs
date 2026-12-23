//! The states an object got by use or by a world rule (rung, emptied, wet, burning) in the game's save (`IN49b`), as
//! `light` keeps its lit byte: each blob of the shell (`ObjectStatesChanged`) goes to the overlay under [`OWNER`],
//! stamped `State` for the world's reset, and comes back when the object enters the index.
//!
//! - **Once per stay**: a data reload and the switches insert a resident again; only its first insert restores, or the
//!   saved blob would overwrite what happened since.
//! - **A door that no cell brought** (a level's gate: not in [`SwingDoors`], whose hook restores its own) gets its rest
//!   back here, on the same first insert. One that unloads and enters again in one tick (a save loaded in place keeps
//!   its body) is told to stand closed when the save has no rest of it.
//! - **Not at the unload**: that blob is skipped, since a discarded world (a load) unloads too and must not write into
//!   the save just read. Every change was written when it happened.
//! - **In a save** ([`persist_object_states`]): the states of what is resident as they are at that moment. A use is in
//!   `Update`, its blob in the next tick: a save between them has the items and the state both, and a timed state its
//!   time left.

use std::collections::BTreeSet;
use std::sync::PoisonError;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::message::Message;
use bevy_ecs::prelude::*;
use sf_interaction::InvalidReason;
use sf_interaction_bevy::{
    DoorChanged, DoorRest, IndexChange, InteractionFire, InteractionObjectStates, InteractionSystems, InteractionTick, LinkPended, LinkSettled, ObjectStateSystems,
    ObjectStatesChanged, ObjectStatesRest, object_blob,
};
use sf_world::{PlacementId, PlacementOverlay, ResetClass};
use sf_world_bevy::{OverlayReset, WorldOverlay};

use crate::SwingDoors;

/// The overlay's owner name of the blob.
pub const OWNER: &str = "object_states";

/// The placements whose saved states were restored in this stay.
#[derive(Resource, Debug, Default)]
pub(crate) struct Restored(BTreeSet<PlacementId>);

/// Nobody's states are saved until they enter (again): the world is left, or a loaded save just replaced the overlay and
/// what still stands is the old world's. Its changes no system wrote to the overlay yet are dropped.
pub fn forget_restored(world: &mut World) {
    if let Some(mut restored) = world.get_resource_mut::<Restored>() {
        restored.0.clear();
    }
    unread::<ObjectStatesChanged>(world);
    unread::<DoorChanged>(world);
    unread::<LinkPended>(world);
    unread::<LinkSettled>(world);
}

fn unread<M: Message>(world: &mut World) {
    if let Some(mut m) = world.get_resource_mut::<Messages<M>>() {
        m.clear();
    }
}

pub(crate) fn add(app: &mut App) {
    app.init_resource::<Restored>()
        .add_systems(FixedUpdate, (restore.before(ObjectStateSystems).before(InteractionSystems::Apply).run_if(on_message::<IndexChange>), save.after(ObjectStateSystems)));
}

#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn restore(
    mut index: MessageReader<IndexChange>,
    overlay: Option<Res<WorldOverlay>>,
    swing: Option<Res<SwingDoors>>,
    mut restored: ResMut<Restored>,
    mut out: MessageWriter<ObjectStatesRest>,
    mut doors: MessageWriter<DoorRest>,
) {
    let mut left = BTreeSet::new();
    for change in index.read() {
        match change {
            IndexChange::Insert { placement, def, .. } if restored.0.insert(*placement) => {
                let Some(overlay) = &overlay else { continue };
                if def.door().is_some()
                    && swing.as_ref().is_none_or(|s| s.get(*placement).is_none())
                {
                    match crate::door::rest_in(overlay, *placement) {
                        Some(rest) => drop(doors.write(DoorRest { placement: *placement, open: rest.open, sign: rest.sign })),
                        None if left.contains(placement) => drop(doors.write(DoorRest { placement: *placement, open: false, sign: 1 })),
                        None => {}
                    }
                }
                let overlay = overlay.0.read().unwrap_or_else(PoisonError::into_inner);
                if let Some(bytes) = overlay.state(*placement, OWNER) {
                    out.write(ObjectStatesRest { placement: *placement, bytes: bytes.to_vec() });
                }
            }
            IndexChange::Remove { placement, reason: InvalidReason::OwnerUnloaded } => {
                restored.0.remove(placement);
                left.insert(*placement);
            }
            _ => {}
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn save(
    mut changed: MessageReader<ObjectStatesChanged>,
    restored: Res<Restored>,
    overlay: Option<Res<WorldOverlay>>,
    reset: Option<Res<OverlayReset>>,
) {
    let Some(overlay) = overlay else { return };
    for c in changed.read().filter(|c| !c.unload && restored.0.contains(&c.placement)) {
        let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        write(&mut overlay, reset.as_deref(), c.placement, c.bytes.clone());
    }
}

/// `bytes` as `placement`'s states in `overlay`, stamped. One that was taken or broken keeps none: a `State` stamp would
/// bring it back beside the one taken.
fn write(overlay: &mut PlacementOverlay, reset: Option<&OverlayReset>, placement: PlacementId, bytes: Vec<u8>) {
    if overlay.is_removed(placement) {
        return;
    }
    if bytes.is_empty() {
        overlay.clear_state(placement, OWNER);
        return;
    }
    overlay.set_state(placement, OWNER, bytes);
    if let Some(reset) = reset {
        reset.stamp(overlay, placement, ResetClass::State);
    }
}

/// Writes the present states of every restored resident into a save's copy of the overlay (module docs, "In a save"). One
/// that already has a blob there keeps its stamp: the time left of a state is not a change.
pub fn persist_object_states(world: &World, overlay: &mut PlacementOverlay) {
    let (Some(restored), Some(states), Some(fire), Some(tick)) = (
        world.get_resource::<Restored>(),
        world.get_resource::<InteractionObjectStates>(),
        world.get_resource::<InteractionFire>(),
        world.get_resource::<InteractionTick>(),
    ) else {
        return;
    };
    let reset = world.get_resource::<OverlayReset>();
    for &placement in &restored.0 {
        let had = overlay.state(placement, OWNER).is_some();
        write(overlay, reset.filter(|_| !had), placement, object_blob(placement, &states.0, &fire.0, tick.0));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sf_interaction::Frame;
    use smallvec::SmallVec;

    use super::*;

    const BELL: PlacementId = PlacementId(7);

    /// A resident's change is saved and comes back once per stay; a second insert and the unload's blob do nothing.
    #[test]
    fn states_are_saved_and_restored_once_per_stay() {
        let mut app = App::new();
        app.add_message::<IndexChange>().add_message::<ObjectStatesChanged>().add_message::<ObjectStatesRest>().add_message::<DoorRest>();
        app.init_resource::<WorldOverlay>();
        add(&mut app);
        let owner = app.world_mut().spawn_empty().id();
        let insert = |app: &mut App| {
            let def = Arc::new(mw_interaction::door_def(&sf_records::RecordId::new("bell"), bevy_math::Vec3::ONE));
            app.world_mut().write_message(IndexChange::Insert { placement: BELL, def, object: Frame::default(), owner, disabled: SmallVec::new() });
            app.world_mut().run_schedule(FixedUpdate);
            app.world_mut().resource_mut::<Messages<ObjectStatesRest>>().drain().map(|r| r.bytes).collect::<Vec<_>>()
        };
        let change = |app: &mut App, bytes: Vec<u8>| {
            app.world_mut().write_message(ObjectStatesChanged { placement: BELL, bytes, unload: false });
            app.world_mut().run_schedule(FixedUpdate);
            app.world().resource::<WorldOverlay>().0.read().unwrap().state(BELL, OWNER).map(<[u8]>::to_vec)
        };
        assert!(insert(&mut app).is_empty(), "nothing saved yet");
        assert_eq!(change(&mut app, vec![1, 2]), Some(vec![1, 2]));
        assert!(insert(&mut app).is_empty(), "a data reload keeps what is live");
        app.world_mut().write_message(IndexChange::unload(BELL));
        assert_eq!(change(&mut app, vec![9]), Some(vec![1, 2]), "the unload's blob is not written");
        assert_eq!(insert(&mut app), [vec![1, 2]]);
        // A save loaded in place: what still stands is not saved, then it goes out and in again in one tick, with the old
        // world's blob between them.
        app.world_mut().write_message(ObjectStatesChanged { placement: BELL, bytes: vec![8], unload: false });
        forget_restored(app.world_mut());
        assert_eq!(change(&mut app, vec![9]), Some(vec![1, 2]), "the old world's change is not in the new overlay");
        app.world_mut().write_message(IndexChange::unload(BELL));
        app.world_mut().write_message(ObjectStatesChanged { placement: BELL, bytes: vec![9], unload: true });
        assert_eq!(insert(&mut app), [vec![1, 2]]);
        assert_eq!(change(&mut app, vec![1, 2]), Some(vec![1, 2]), "the old world's blob is not in the new overlay");
        assert_eq!(change(&mut app, Vec::new()), None, "fresh again: no entry");
        app.world_mut().resource_mut::<Messages<DoorRest>>().clear();

        // The def is a door's: one no cell brought gets its saved rest, once per stay too.
        let rests = |app: &mut App| app.world_mut().resource_mut::<Messages<DoorRest>>().drain().collect::<Vec<_>>();
        assert!(rests(&mut app).is_empty(), "never opened");
        let open = sf_interaction::DoorState::resting(true, -1).rest_bytes().to_vec();
        app.world().resource::<WorldOverlay>().0.write().unwrap().set_state(BELL, sf_interaction::DOOR_STATE_OWNER, open);
        insert(&mut app);
        assert!(rests(&mut app).is_empty(), "a data reload keeps what is live");
        app.world_mut().write_message(IndexChange::unload(BELL));
        app.world_mut().run_schedule(FixedUpdate);
        insert(&mut app);
        assert_eq!(rests(&mut app), [DoorRest { placement: BELL, open: true, sign: -1 }]);
    }

    /// Back to the main menu, then a load or a new game: a cell's object, which nothing unloads there, has the save's
    /// state, or none; what it was before is in neither overlay.
    #[test]
    fn a_world_left_for_the_menu_keeps_nothing_of_its_objects() {
        use sf_interaction_bevy::{InteractionObjectStates, InteractionStateTags};
        let wet = sf_interaction::TagId::of("test/wet");
        let mut app = App::new();
        app.add_plugins((sf_tunables_bevy::TunablesPlugin, sf_interaction_bevy::InteractionPlugin)).init_resource::<WorldOverlay>();
        add(&mut app);
        let owner = app.world_mut().spawn_empty().id();
        let enter = |app: &mut App| {
            let def = Arc::new(mw_interaction::door_def(&sf_records::RecordId::new("bell"), bevy_math::Vec3::ONE));
            app.world_mut().write_message(IndexChange::Insert { placement: BELL, def, object: Frame::default(), owner, disabled: SmallVec::new() });
            app.world_mut().run_schedule(FixedUpdate);
        };
        let shown = |app: &App| app.world().resource::<InteractionStateTags>().tags(BELL).contains(&wet);
        let kept = |app: &App| app.world().resource::<WorldOverlay>().0.read().unwrap().state(BELL, OWNER).map(<[u8]>::to_vec);
        let leave = |app: &mut App| {
            crate::forget_world(app.world_mut());
            app.insert_resource(WorldOverlay::default());
        };

        enter(&mut app);
        app.world_mut().resource_mut::<InteractionObjectStates>().0.add(BELL, wet, sf_interaction::Ttl::UntilRemoved, sf_interaction::Tick(0), &sf_interaction::InteractParams::default());
        app.world_mut().run_schedule(FixedUpdate);
        let saved = kept(&app).expect("the state is saved");

        // A new game: fresh, and it stays out of the overlay. An unload nobody read yet does not come after.
        app.world_mut().write_message(IndexChange::unload(BELL));
        leave(&mut app);
        assert!(!shown(&app));
        enter(&mut app);
        app.world_mut().run_schedule(FixedUpdate);
        assert!(!shown(&app) && kept(&app).is_none(), "a new game's object is fresh");

        // A load: the save's state.
        leave(&mut app);
        app.world().resource::<WorldOverlay>().0.write().unwrap().set_state(BELL, OWNER, saved.clone());
        enter(&mut app);
        assert!(shown(&app), "as the save has it");
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(kept(&app), Some(saved));
    }

    /// A save between a use and the next tick has the object as the use left it, a timed state with its time left; an
    /// object the player took gets no states and no stamp.
    #[test]
    fn a_save_has_a_use_the_next_tick_would_write() {
        use sf_interaction::{InteractParams, ObjectStates, TagId, Ttl};
        let (emptied, wet, params) = (TagId::of("test/emptied"), TagId::of("test/wet"), InteractParams::default());
        let mut app = App::new();
        app.add_plugins((sf_tunables_bevy::TunablesPlugin, sf_interaction_bevy::InteractionPlugin));
        app.init_resource::<WorldOverlay>().init_resource::<OverlayReset>();
        add(&mut app);
        let owner = app.world_mut().spawn_empty().id();
        let def = Arc::new(mw_interaction::door_def(&sf_records::RecordId::new("bell"), bevy_math::Vec3::ONE));
        app.world_mut().write_message(IndexChange::Insert { placement: BELL, def, object: Frame::default(), owner, disabled: SmallVec::new() });
        app.world_mut().run_schedule(FixedUpdate);
        let copy = |app: &App| {
            let mut copy = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
            persist_object_states(app.world(), &mut copy);
            copy
        };
        let read = |overlay: &PlacementOverlay| {
            let (mut states, mut fire) = (ObjectStates::new(), sf_interaction::Fire::new());
            let bytes = overlay.state(BELL, OWNER).unwrap_or_default();
            sf_interaction_bevy::restore_blob(BELL, bytes, &mut states, &mut fire, sf_interaction::Tick(0));
            states
        };
        assert!(copy(&app).state(BELL, OWNER).is_none(), "fresh: no entry");

        let now = app.world().resource::<InteractionTick>().0;
        app.world_mut().resource_mut::<InteractionObjectStates>().0.add(BELL, emptied, Ttl::UntilRemoved, now, &params);
        let saved = copy(&app);
        assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().state(BELL, OWNER).is_none(), "the live one waits for the tick");
        assert!(read(&saved).has(BELL, emptied) && saved.delta(BELL).is_some());

        app.world_mut().resource_mut::<InteractionObjectStates>().0.add(BELL, wet, Ttl::Secs(10.0), now, &params);
        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut().resource_mut::<InteractionTick>().0.0 += 40;
        let left = |o: &PlacementOverlay| read(o).states(BELL).iter().find_map(|s| s.expires).expect("wet").0;
        let live = left(&app.world().resource::<WorldOverlay>().0.read().unwrap());
        assert_eq!(left(&copy(&app)), live - 40, "the time left is now's");

        app.world().resource::<WorldOverlay>().0.write().unwrap().remove(BELL);
        app.world_mut().write_message(ObjectStatesChanged { placement: BELL, bytes: vec![1], unload: false });
        app.world_mut().run_schedule(FixedUpdate);
        assert!(copy(&app).delta(BELL).is_none(), "taken: nothing brings it back");
    }
}
