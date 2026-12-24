//! The game's part of links between objects (`sf_interaction_bevy::link`, `IN34`): the names of the world's own
//! references, and the uses that wait for an object which is not loaded, in the game's save.
//!
//! - **Names** ([`name_refs`]): `ref:<content file>#<index>` in a link is that file's reference, wherever its cell is
//!   (`mw_world::ids::placement_id`). A level adds its own names (`level:<level>/<object>`); neither replaces the other's.
//!   A file or number the loaded cells do not have ([`check_refs`]) is no name: one report, and nothing waits for it.
//! - **Waiting uses** go to the target's overlay entry (owner [`PENDING_LINKS_OWNER`]), stamped `State` for the world's
//!   reset, as they come in; each insert of a target hands them back, and the entry goes once the last one ran.
//! - **Reports** are warnings in the log.

use std::collections::BTreeSet;
use std::sync::PoisonError;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_interaction::{PENDING_LINKS_OWNER, PendingLinks};
use sf_interaction_bevy::{
    IndexChange, InteractionData, InteractionSystems, LinkNames, LinkPended, LinkPendingRest, LinkProblem,
    LinkReport, LinkSettled, LinkSystems,
};
use sf_records::RecordDb;
use sf_world::{PlacementId, ResetClass};
use sf_world_bevy::{OverlayReset, WorldOverlay};
use tes3::esp::Cell;

pub(crate) fn add(app: &mut App) {
    app.init_resource::<MissingRefs>().add_systems(FixedUpdate, restore.before(InteractionSystems::Apply).run_if(on_message::<IndexChange>))
        .add_systems(Update, (name_refs.before(LinkSystems), (save, report).after(LinkSystems)));
}

/// The content file and index in a link's name `ref:<content file>#<index>`.
fn ref_parts(name: &str) -> Option<(&str, u32)> {
    let (file, index) = name.strip_prefix("ref:")?.rsplit_once('#')?;
    (!file.is_empty()).then_some((file, index.parse().ok()?))
}

/// The placement a link's name `ref:<content file>#<index>` means.
#[must_use]
pub fn ref_name(name: &str) -> Option<PlacementId> {
    ref_parts(name).map(|(file, index)| mw_world::ids::placement_id(file, index))
}

/// The references links name that no loaded cell has.
#[derive(Resource, Debug, Default)]
pub(crate) struct MissingRefs(BTreeSet<String>);

/// Looks the links' references up in the loaded cells, after the data was built from `db`. Without any cell (a synthetic
/// level) nothing can be said and none counts as missing.
pub(crate) fn check_refs(world: &mut World, db: &RecordDb) {
    let Some(data) = world.get_resource::<InteractionData>() else { return };
    let mut missing: BTreeSet<String> =
        data.links().iter().flat_map(|l| std::iter::once(&l.from).chain(&l.to)).filter(|n| ref_parts(n).is_some()).cloned().collect();
    if !missing.is_empty() {
        let mut any = false;
        let mut found = BTreeSet::new();
        for (_, cell) in db.iter::<Cell>() {
            any = true;
            for name in &missing {
                let Some((file, index)) = ref_parts(name) else { continue };
                let here = |s: usize| u32::try_from(s).is_ok_and(|s| cell.references.contains_key(&(s, index)));
                if db.sources().iter().enumerate().any(|(s, info)| info.name.eq_ignore_ascii_case(file) && here(s)) {
                    found.insert(name.clone());
                }
            }
        }
        missing.retain(|n| any && !found.contains(n));
    }
    world.insert_resource(MissingRefs(missing));
}

/// The references the links name, after each change of the data.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn name_refs(
    data: Res<InteractionData>,
    missing: Res<MissingRefs>,
    mut names: ResMut<LinkNames>,
    mut reports: MessageWriter<LinkReport>,
    mut seen: Local<Option<u64>>,
) {
    if seen.replace(data.generation()) == Some(data.generation()) {
        return;
    }
    // An unknown target is reported by the shell; a link without its source is silent there.
    for l in data.links().iter().filter(|l| missing.0.contains(&l.from)) {
        reports.write(LinkReport { link: l.id.clone(), problem: LinkProblem::UnknownSource(l.from.clone()) });
    }
    if names.0.keys().any(|n| missing.0.contains(n)) {
        names.0.retain(|n, _| !missing.0.contains(n));
    }
    let found: Vec<(String, PlacementId)> = data
        .links()
        .iter()
        .flat_map(|l| std::iter::once(&l.from).chain(&l.to))
        .filter(|n| !names.0.contains_key(*n) && !missing.0.contains(*n))
        .filter_map(|n| Some((n.clone(), ref_name(n)?)))
        .collect();
    // Only a real change rebuilds the shell's table.
    if !found.is_empty() {
        names.0.extend(found);
    }
}

/// What waits for each object that entered the index.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn restore(mut index: MessageReader<IndexChange>, overlay: Option<Res<WorldOverlay>>, mut out: MessageWriter<LinkPendingRest>) {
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

    const MILL: &str = r#"[
        define(kind: "sf.interact.verb", id: "heave", value: (label: "Heave")),
        define(kind: "sf.interact.def", id: "crank", value: (verbs: { "heave": () })),
        define(kind: "sf.interact.def", id: "sluice", value: (verbs: { "heave": () })),
        define(kind: "sf.interact.outcome", id: "sluice_up", value: (verb: "heave", def: "sluice", adds: { "raised": UntilRemoved })),
        define(kind: "sf.interact.link", id: "flow", value: (from: "ref:Mill.esp#1", to: ["ref:Mill.esp#2"], runs: { "heave": "heave" })),
        define(kind: "sf.interact.link", id: "gone_file", value: (from: "ref:Mill.esp#1", to: ["ref:Other.esp#2"], runs: { "heave": "heave" })),
        define(kind: "sf.interact.link", id: "gone_ref", value: (from: "ref:Mill.esp#1", to: ["ref:Mill.esp#99"], runs: { "heave": "heave" })),
        define(kind: "sf.interact.link", id: "gone_source", value: (from: "ref:Mill.esp#98", to: ["ref:Mill.esp#2"], runs: { "heave": "heave" })),
    ]"#;

    #[derive(Resource, Default)]
    struct Seen {
        used: Vec<PlacementId>,
        reports: Vec<LinkReport>,
    }

    /// A game over a made-up content file with two references, and the world state `saved` left.
    fn game(saved: Option<&[u8]>) -> App {
        use sf_interaction_bevy::UseApproved;
        let mut app = App::new();
        app.add_plugins((sf_tunables_bevy::TunablesPlugin, sf_script_bevy::ScriptsPlugin, sf_interaction_bevy::InteractionPlugin));
        app.init_resource::<WorldOverlay>().init_resource::<OverlayReset>().init_resource::<Seen>();
        crate::object_states::add(&mut app);
        add(&mut app);
        app.add_systems(bevy_app::Last, |mut seen: ResMut<Seen>, mut used: MessageReader<UseApproved>, mut reports: MessageReader<LinkReport>| {
            seen.used.extend(used.read().map(|u| PlacementId(u.activation.target.0)));
            seen.reports.extend(reports.read().cloned());
        });
        if let Some(bytes) = saved {
            *app.world().resource::<WorldOverlay>().0.write().unwrap() = sf_world::PlacementOverlay::from_bytes(bytes).expect("reads");
        }
        let mut db = RecordDb::new();
        register_kinds(&mut db).expect("kinds");
        db.register::<Cell>("CELL").expect("cells");
        let source = db.add_source("Mill.esp", &[]);
        let references = [1, 2].map(|i| ((source.0, i), tes3::esp::Reference { refr_index: i, ..Default::default() }));
        db.define(source, RecordId::new("mill"), Cell { name: "mill".into(), references: references.into_iter().collect(), ..Default::default() }).expect("a cell");
        assert!(apply_record_file(&mut db, source, MILL, RecordFormat::Ron).expect("parses").errors.is_empty());
        crate::data::rebuild(app.world_mut(), &db);
        frames(&mut app, 2);
        app
    }

    fn frames(app: &mut App, n: usize) {
        for _ in 0..n {
            app.world_mut().run_schedule(FixedUpdate);
            app.update();
        }
    }

    fn enter(app: &mut App, index: u32, record: &str) -> PlacementId {
        let placement = mw_world::ids::placement_id("mill.esp", index);
        let facts = sf_interaction::data::ObjectFacts { record: RecordId::new(record), model: None, class: TagId::default() };
        let sf_interaction_bevy::Resolved::Data(def) = app.world_mut().resource_mut::<InteractionData>().resolve(&facts, None) else {
            panic!("{record} has a def")
        };
        let owner = app.world_mut().spawn_empty().id();
        let def = Arc::new(def.def.clone());
        app.world_mut().write_message(IndexChange::Insert { placement, def, object: Frame::default(), owner, disabled: SmallVec::new() });
        frames(app, 6);
        placement
    }

    fn save_file(app: &App) -> Vec<u8> {
        let mut copy = app.world().resource::<WorldOverlay>().0.read().unwrap().clone();
        crate::object_states::persist_object_states(app.world(), &mut copy);
        copy.to_bytes()
    }

    /// The whole path: the crank is used while the sluice is far away, the game is saved, closed and loaded, the player
    /// walks to the sluice: it was raised, once, and no later load raises it again.
    #[test]
    fn a_use_saved_for_an_absent_target_runs_once_after_the_load() {
        let mut app = game(None);
        let crank = enter(&mut app, 1, "crank");
        app.world_mut().write_message(sf_interaction_bevy::ActivateCommand {
            user: sf_interaction::UserKey::Player(sf_ids::PlayerKey(1)),
            actor: sf_script_bevy::PLAYER,
            target: crank,
            verb: Some(TagId::of("heave")),
            slot: None,
            priority: 200,
            tags: SmallVec::new(),
        });
        frames(&mut app, 6);
        assert_eq!(app.world().resource::<Seen>().used, [crank]);
        let saved = save_file(&app);
        drop(app);

        let mut app = game(Some(&saved));
        enter(&mut app, 1, "crank");
        assert_eq!(app.world().resource::<Seen>().used, [], "nothing yet");
        let sluice = enter(&mut app, 2, "sluice");
        assert_eq!(app.world().resource::<Seen>().used, [sluice]);
        let raised = |app: &App| app.world().resource::<sf_interaction_bevy::InteractionObjectStates>().0.has(sluice, TagId::of("raised"));
        assert!(raised(&app));
        assert!(app.world().resource::<WorldOverlay>().0.read().unwrap().state(sluice, PENDING_LINKS_OWNER).is_none());
        let saved = save_file(&app);

        let mut app = game(Some(&saved));
        enter(&mut app, 2, "sluice");
        assert_eq!(app.world().resource::<Seen>().used, [], "it ran");
        assert!(raised(&app), "and what it did stayed");
    }

    /// A file that is not loaded and a number no cell has are told once each, and are no names: nothing can wait for them.
    #[test]
    fn a_reference_that_does_not_exist_is_reported_and_is_no_name() {
        let app = game(None);
        let mut told: Vec<_> = app.world().resource::<Seen>().reports.iter().map(|r| (r.link.as_str().to_owned(), r.problem.clone())).collect();
        told.sort();
        assert_eq!(
            told,
            [
                ("gone_file".to_owned(), LinkProblem::UnknownTarget("ref:Other.esp#2".into())),
                ("gone_ref".to_owned(), LinkProblem::UnknownTarget("ref:Mill.esp#99".into())),
                ("gone_source".to_owned(), LinkProblem::UnknownSource("ref:Mill.esp#98".into())),
            ]
        );
        assert_eq!(app.world().resource::<LinkNames>().0.len(), 2);
    }
}
