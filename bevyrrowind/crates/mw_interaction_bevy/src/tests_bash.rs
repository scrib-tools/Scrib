//! `IN37c2` the `bash` verb on doors and containers (interaction-adapter.md "Bashing (IN37c)"):
//! a travel door, a chest and a swing door offer `bash` only with `locked` set by hand (crime's tag,
//! not built), last on the focus list; an organic container and the switch off offer none; the travel
//! door's prompt stays "Open" and only `open` runs its default; each placement indexed once and
//! removed on deactivation; a metal chest's def is `metal`, a wooden one's `None`.

use std::collections::HashSet;
use std::sync::Arc;

use bevy_app::App;
use glam::{DVec3, Quat, Vec2};
use mw_interaction::activation::{DefaultAction, runs_default, verb};
use mw_interaction::{LOCKED, RecordClass, bash_def};
use mw_player_bevy::Focus;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::TagId;
use sf_interaction_bevy::{IndexChange, InteractionStateTags, PlayerFocus};
use sf_records::RecordId;
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{Placed, ScriptPlacements};
use sf_tunables_bevy::{SetBy, Tunables};
use sf_world::{DoorLink, IndexedPlacement, LinkEnd, PlacementClass, PlacementId};
use sf_world_bevy::DoorLinks;

use crate::door::DoorHook;
use crate::input::PLAYER_USER;
use crate::tests::{Nothing, Seen, app, placement, residency, tick};
use crate::tests_door::ws;
use crate::{BashSwitch, OrganicContainers, TravelDoors};

const TRAVEL: PlacementId = PlacementId(80);
const CHEST: PlacementId = PlacementId(81);
const SWING: PlacementId = PlacementId(82);
const PLANT: PlacementId = PlacementId(83);
const DWEMER: PlacementId = PlacementId(84);
const CENSUS: PlacementId = PlacementId(85);

fn bash() -> TagId {
    TagId::of(verb::BASH)
}

fn open() -> TagId {
    TagId::of(verb::OPEN)
}

fn of_class(id: PlacementId, record: &str, class: PlacementClass) -> IndexedPlacement {
    let mut p = placement(id, record, DVec3::ZERO, Quat::IDENTITY);
    p.placement.class = class;
    p
}

fn container(id: PlacementId, record: &str) -> IndexedPlacement {
    of_class(id, record, mw_world::source::CONTAINER)
}

fn door(id: PlacementId, record: &str) -> IndexedPlacement {
    of_class(id, record, PlacementClass::Door)
}

/// The test app with `TRAVEL` a travel door's exit and `flora_kreshweed_01` organic.
fn bash_app() -> App {
    let mut app = app();
    let end = |door: Option<PlacementId>| LinkEnd {
        worldspace: ws(),
        frame: WorldTransform::from_pos(WorldPos::ORIGIN),
        arrival: WorldTransform::from_pos(WorldPos::ORIGIN),
        door,
        extent: Vec2::ZERO,
    };
    app.insert_resource(DoorLinks(vec![DoorLink { a: end(None), b: end(Some(TRAVEL)), two_way: true }]));
    let organic: HashSet<RecordId> = [RecordId::new("flora_kreshweed_01")].into_iter().collect();
    app.insert_resource(OrganicContainers(Arc::new(organic)));
    app
}

fn set_bash(app: &mut App, on: bool) {
    let id = app.world().resource::<BashSwitch>().0;
    app.world_mut().resource_mut::<Tunables>().write(id, on, SetBy::Console).expect("bash switch is a bool");
}

/// Enters R0 through the hook of its class.
fn enter(app: &mut App, p: &IndexedPlacement, on: bool) {
    if p.placement.class == PlacementClass::Door {
        let hook = DoorHook(Arc::new(Nothing));
        crate::tests_door::residency(app, &hook, p, on);
    } else {
        residency(app, p, on);
    }
    tick(app, 1);
}

fn changes(app: &App, id: PlacementId) -> Vec<IndexChange> {
    app.world().resource::<Seen>().index.iter().filter(|c| c.placement() == id).cloned().collect()
}

/// The indexed def's verbs of `id` (its one `Insert`).
fn indexed_verbs(app: &App, id: PlacementId) -> Option<Vec<TagId>> {
    changes(app, id).iter().find_map(|c| match c {
        IndexChange::Insert { def, .. } => Some(def.verbs.iter().map(|v| v.verb).collect()),
        _ => None,
    })
}

/// The player's focus verbs on `id`, best first, with `locked` set or not.
fn offered(app: &mut App, id: PlacementId, record: &str, locked: bool) -> Vec<TagId> {
    let mut tags = app.world_mut().resource_mut::<InteractionStateTags>();
    if locked {
        tags.insert(id, LOCKED);
    } else {
        tags.remove(id, LOCKED);
    }
    let placed = Placed { record: record.into(), worldspace: "test".into(), position: [0.0; 3], radius: 0.5 };
    app.world_mut().resource_mut::<ScriptPlacements>().loaded.insert(Handle(id.0), placed);
    crate::tests::aim(app, id);
    app.update();
    tick(app, 1);
    // The prompt (`Update`) reads the focus the fixed tick just set.
    app.update();
    let focus = app.world().resource::<PlayerFocus>().get(PLAYER_USER);
    focus.map(|f| f.verbs().iter().map(|c| c.verb).collect()).unwrap_or_default()
}

#[test]
fn a_travel_door_a_chest_and_a_swing_door_offer_bash_only_while_locked_and_last() {
    let mut app = bash_app();
    for (p, record) in [(door(TRAVEL, "ex_door_01"), "ex_door_01"), (container(CHEST, "com_chest_01"), "com_chest_01"), (door(SWING, "in_door_01"), "in_door_01")] {
        let id = p.placement.id;
        enter(&mut app, &p, true);
        let verbs = indexed_verbs(&app, id).unwrap_or_else(|| panic!("{record}: indexed"));
        assert_eq!(verbs.last(), Some(&bash()), "{record}: bash last in the def");
        let unlocked = offered(&mut app, id, record, false);
        assert!(!unlocked.contains(&bash()) && !unlocked.is_empty(), "{record} unlocked: {unlocked:?}");
        let locked = offered(&mut app, id, record, true);
        assert_eq!(locked.last(), Some(&bash()), "{record} locked: bash last on the list: {locked:?}");
        assert_eq!(locked.first(), Some(&open()), "{record} locked: open stays first: {locked:?}");
    }
    assert!(app.world().resource::<TravelDoors>().contains(TRAVEL));
}

#[test]
fn the_travel_door_prompt_stays_open_and_only_open_travels() {
    let mut app = bash_app();
    enter(&mut app, &door(TRAVEL, "ex_door_01"), true);
    offered(&mut app, TRAVEL, "ex_door_01", true);
    let prompt = app.world().resource::<Focus>().target.as_ref().and_then(|t| t.verb.as_deref().map(str::to_owned));
    assert_eq!(prompt.as_deref(), Some("Open"));
    assert!(runs_default(DefaultAction::TravelDoor, Some(open())), "an approved open travels");
    assert!(!runs_default(DefaultAction::TravelDoor, Some(bash())), "a bash does not");
}

#[test]
fn an_organic_container_and_the_switch_off_offer_no_bash() {
    let mut app = bash_app();
    enter(&mut app, &container(PLANT, "flora_kreshweed_01"), true);
    assert!(changes(&app, PLANT).is_empty(), "an organic container is not indexed");
    set_bash(&mut app, false);
    for p in [door(TRAVEL, "ex_door_01"), container(CHEST, "com_chest_01")] {
        enter(&mut app, &p, true);
        assert!(changes(&app, p.placement.id).is_empty(), "{:?}: switch off, nothing indexed", p.placement.base.id);
    }
    enter(&mut app, &door(SWING, "in_door_01"), true);
    let verbs = indexed_verbs(&app, SWING).expect("the swing door is still indexed");
    assert!(!verbs.contains(&bash()), "switch off: no bash on the swing door: {verbs:?}");
}

#[test]
fn each_placement_is_indexed_once_and_removed_on_deactivation() {
    let mut app = bash_app();
    for p in [door(TRAVEL, "ex_door_01"), container(CHEST, "com_chest_01"), container(CENSUS, "com_chest_seat")] {
        let id = p.placement.id;
        enter(&mut app, &p, true);
        let seen = changes(&app, id);
        assert!(matches!(seen.as_slice(), [IndexChange::Insert { .. }]), "{id:?}: one Insert: {seen:?}");
        enter(&mut app, &p, false);
        let seen = changes(&app, id);
        assert!(matches!(seen.as_slice(), [IndexChange::Insert { .. }, IndexChange::Remove { .. }]), "{id:?}: then removed: {seen:?}");
    }
    assert!(!app.world().resource::<TravelDoors>().contains(TRAVEL));
}

#[test]
fn a_census_container_keeps_its_furniture_and_gains_bash() {
    let mut app = bash_app();
    enter(&mut app, &container(CENSUS, "com_chest_seat"), true);
    let IndexChange::Insert { def, .. } = &changes(&app, CENSUS)[0] else { panic!("an Insert") };
    assert!(!def.slots.is_empty(), "the seat stays");
    assert_eq!(def.verbs.last().map(|v| v.verb), Some(bash()));
    // Sitting off: the seat goes, open and bash stay.
    crate::tests::set_sit(&mut app, false);
    app.update();
    tick(&mut app, 1);
    let last = changes(&app, CENSUS).last().cloned();
    let Some(IndexChange::Insert { def, .. }) = last else { panic!("re-inserted: {last:?}") };
    assert!(def.slots.is_empty());
    assert_eq!(def.verbs.iter().map(|v| v.verb).collect::<Vec<_>>(), [open(), bash()]);
}

#[test]
fn a_metal_chest_is_metal_and_a_wooden_one_has_no_material() {
    let mut app = bash_app();
    enter(&mut app, &container(DWEMER, "com_chest_dwrv_01"), true);
    enter(&mut app, &container(CHEST, "com_chest_01"), true);
    let material = |id| match &changes(&app, id)[0] {
        IndexChange::Insert { def, .. } => def.material,
        other => panic!("{other:?}"),
    };
    assert_eq!(material(DWEMER), Some(mw_interaction::material::METAL));
    assert_eq!(material(CHEST), None);
    assert_eq!(bash_def(&RecordId::new("com_chest_dwrv_01"), RecordClass::Container).material, Some(mw_interaction::material::METAL));
}
