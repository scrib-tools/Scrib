//! The game's part of links between objects (`sf_interaction_bevy::link`, `IN34`): the names of the world's own
//! references, and the uses that wait for an object which is not loaded, in the game's save.
//!
//! - **Names** ([`name_refs`]): `ref:<content file>#<index>` in a link is that file's reference, wherever its cell is
//!   (`mw_world::ids::placement_id`). A level adds its own names (`level:<level>/<object>`); neither replaces the other's.
//! - **Waiting uses** go to the target's overlay entry (owner [`PENDING_LINKS_OWNER`]), stamped `State` for the world's
//!   reset, as they come in; each insert of a target hands them back, and the entry goes once the last one ran.
//! - **Reports** are warnings in the log.

use std::sync::PoisonError;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_interaction::{PENDING_LINKS_OWNER, PendingLinks};
use sf_interaction_bevy::{
    IndexChange, InteractionData, InteractionSystems, LinkNames, LinkPended, LinkPendingRest, LinkReport, LinkSettled, LinkSystems,
};
use sf_world::{PlacementId, ResetClass};
use sf_world_bevy::{OverlayReset, WorldOverlay};

pub(crate) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, restore.before(InteractionSystems::Apply))
        .add_systems(Update, (name_refs.before(LinkSystems), (save, report).after(LinkSystems)));
}

/// The placement a link's name `ref:<content file>#<index>` means.
#[must_use]
pub fn ref_name(name: &str) -> Option<PlacementId> {
    let (file, index) = name.strip_prefix("ref:")?.rsplit_once('#')?;
    (!file.is_empty()).then(|| Some(mw_world::ids::placement_id(file, index.parse().ok()?)))?
}

/// The references the links name, after each change of the data.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn name_refs(data: Res<InteractionData>, mut names: ResMut<LinkNames>, mut seen: Local<Option<u64>>) {
    if seen.replace(data.generation()) == Some(data.generation()) {
        return;
    }
    let found: Vec<(String, PlacementId)> = data
        .links()
        .iter()
        .flat_map(|l| std::iter::once(&l.from).chain(&l.to))
        .filter(|n| !names.0.contains_key(*n))
        .filter_map(|n| Some((n.clone(), ref_name(n)?)))
        .collect();
    // Only a real change rebuilds the shell's table.
    if !found.is_empty() {
        names.0.extend(found);
    }
}

/// What waits for each object that entered the index.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn restore(mut index: MessageReader<IndexChange>, overlay: Option<Res<WorldOverlay>>, mut out: MessageWriter<LinkPendingRest>) {
    let Some(overlay) = overlay else {
        index.clear();
        return;
    };
    for change in index.read() {
        let IndexChange::Insert { placement, .. } = change else { continue };
        let overlay = overlay.0.read().unwrap_or_else(PoisonError::into_inner);
        let pending = overlay.state(*placement, PENDING_LINKS_OWNER).map(PendingLinks::from_bytes).unwrap_or_default();
        out.write(LinkPendingRest { target: *placement, pending });
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn save(
    mut pended: MessageReader<LinkPended>,
    mut settled: MessageReader<LinkSettled>,
    overlay: Option<Res<WorldOverlay>>,
    reset: Option<Res<OverlayReset>>,
) {
    let Some(overlay) = overlay else { return };
    for p in pended.read() {
        let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        // Taken or broken: nothing waits for it, and a `State` stamp would bring it back beside the one taken.
        if overlay.is_removed(p.target) {
            continue;
        }
        let mut pending = overlay.state(p.target, PENDING_LINKS_OWNER).map(PendingLinks::from_bytes).unwrap_or_default();
        pending.push(p.entry);
        overlay.set_state(p.target, PENDING_LINKS_OWNER, pending.to_bytes());
        if let Some(reset) = &reset {
            reset.stamp(&mut overlay, p.target, ResetClass::State);
        }
    }
    for s in settled.read() {
        overlay.0.write().unwrap_or_else(PoisonError::into_inner).clear_state(s.target, PENDING_LINKS_OWNER);
    }
}

fn report(mut reports: MessageReader<LinkReport>) {
    for r in reports.read() {
        warn!("interact: link {}: {:?}", r.link, r.problem);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sf_interaction::data::register_kinds;
    use sf_interaction::{Frame, PendingLink, TagId};
    use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
    use smallvec::SmallVec;

    use super::*;

    const GATE: PlacementId = PlacementId(7);

    fn app() -> App {
        let mut app = App::new();
        app.add_message::<IndexChange>().add_message::<LinkPended>().add_message::<LinkPendingRest>();
        app.add_message::<LinkSettled>().add_message::<LinkReport>();
        app.init_resource::<WorldOverlay>().init_resource::<LinkNames>().init_resource::<InteractionData>();
        add(&mut app);
        app
    }

    /// A use that waits is in the save, comes back with each insert of its target, and goes once it ran.
    #[test]
    fn waiting_uses_are_saved_until_they_ran() {
        let mut app = app();
        let owner = app.world_mut().spawn_empty().id();
        let insert = |app: &mut App| {
            let def = Arc::new(mw_interaction::door_def(&RecordId::new("gate"), bevy_math::Vec3::ONE));
            app.world_mut().write_message(IndexChange::Insert { placement: GATE, def, object: Frame::default(), owner, disabled: SmallVec::new() });
            app.world_mut().run_schedule(FixedUpdate);
            app.world_mut().resource_mut::<Messages<LinkPendingRest>>().drain().map(|r| (r.target, r.pending)).collect::<Vec<_>>()
        };
        assert_eq!(insert(&mut app), [(GATE, PendingLinks::default())], "none saved: what an earlier world left is cleared");
        let entry = |link: &str, verb: &str| PendingLink { link: TagId::of(link), verb: TagId::of(verb), actor: 3 };
        let mut both = PendingLinks::default();
        for e in [entry("a", "open"), entry("b", "ring")] {
            both.push(e);
            app.world_mut().write_message(LinkPended { target: GATE, entry: e });
            app.world_mut().run_schedule(Update);
        }
        assert_eq!(insert(&mut app), [(GATE, both.clone())]);
        assert_eq!(insert(&mut app), [(GATE, both)], "still waiting");
        app.world_mut().write_message(LinkSettled { target: GATE });
        app.world_mut().run_schedule(Update);
        assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().state(GATE, PENDING_LINKS_OWNER).is_none());
    }

    /// A use of an object the player took is not kept, and gives its removal no stamp to come back by.
    #[test]
    fn a_taken_target_gets_no_waiting_use_and_no_stamp() {
        let mut app = app();
        app.init_resource::<OverlayReset>();
        app.world().resource::<WorldOverlay>().0.write().unwrap().remove(GATE);
        let entry = PendingLink { link: TagId::of("a"), verb: TagId::of("open"), actor: 3 };
        for target in [GATE, PlacementId(8)] {
            app.world_mut().write_message(LinkPended { target, entry });
        }
        app.world_mut().run_schedule(Update);
        let overlay = app.world().resource::<WorldOverlay>().0.read().unwrap();
        assert!(overlay.state(GATE, PENDING_LINKS_OWNER).is_none() && overlay.delta(GATE).is_none());
        assert!(overlay.delta(PlacementId(8)).is_some(), "one that is there is stamped");
    }

    /// The references a link names are known, next to the names a level gave.
    #[test]
    fn a_link_names_references_of_a_content_file() {
        let mut app = app();
        app.world_mut().resource_mut::<LinkNames>().0.insert("level:mill/crank".into(), GATE);
        let mut db = RecordDb::new();
        register_kinds(&mut db).expect("kinds");
        let source = db.add_source("mod", &[]);
        let text = r#"[
            define(kind: "sf.interact.verb", id: "heave", value: (label: "Heave")),
            define(kind: "sf.interact.link", id: "a", value: (from: "level:mill/crank", to: ["ref:Made Up.esm#42", "ref:nothing"], runs: { "heave": "heave" })),
        ]"#;
        assert!(apply_record_file(&mut db, source, text, RecordFormat::Ron).expect("parses").errors.is_empty());
        app.world_mut().resource_mut::<InteractionData>().rebuild(&db, &mw_interaction::data::vocabulary());
        app.world_mut().run_schedule(Update);
        let names = &app.world().resource::<LinkNames>().0;
        assert_eq!(names.get("ref:Made Up.esm#42"), Some(&mw_world::ids::placement_id("made up.esm", 42)));
        assert_eq!((names.get("level:mill/crank"), names.len()), (Some(&GATE), 2));
        assert_eq!(ref_name("ref:#1"), None);
    }
}
